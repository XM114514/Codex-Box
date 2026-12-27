//! Authenticated, short-lived link to the installed, loopback-only console service.
//! The client cannot choose a destination. No Windows credentials are requested here.
use anyhow::{Result, ensure};
use ring::hmac;
use sha2::{Digest, Sha256};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::Semaphore,
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
};
use windows_sys::Win32::{NetworkManagement::IpHelper::*, System::Services::*};

fn reply(key: &hmac::Key, request: &[u8], pin: &[u8; 32]) -> Option<Vec<u8>> {
    if request.len() != 49 || request[0] != 3 {
        return None;
    }
    hmac::verify(key, &request[..17], &request[17..]).ok()?;
    let mut msg = request[..17].to_vec();
    msg[0] = 4;
    msg.extend(pin);
    msg.extend_from_slice(hmac::sign(key, &msg).as_ref());
    Some(msg)
}

// Require a live connection owned by the registered service, not merely an
// arbitrary process which has taken over a well-known port.
fn service_pid() -> Option<u32> {
    unsafe {
        let mgr = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if mgr.is_null() {
            return None;
        }
        let srv = OpenServiceW(
            mgr,
            windows_sys::core::w!("tvnserver"),
            SERVICE_QUERY_STATUS,
        );
        CloseServiceHandle(mgr);
        if srv.is_null() {
            return None;
        }
        let mut status = SERVICE_STATUS_PROCESS::default();
        let mut needed = 0;
        let ok = QueryServiceStatusEx(
            srv,
            SC_STATUS_PROCESS_INFO,
            (&raw mut status).cast(),
            std::mem::size_of_val(&status) as u32,
            &mut needed,
        );
        CloseServiceHandle(srv);
        (ok != 0 && status.dwCurrentState == SERVICE_RUNNING && status.dwProcessId != 0)
            .then_some(status.dwProcessId)
    }
}

// Stop even if the tray starts late, or another account signs in.
// A failed snapshot also denies an interactive connection.
fn shell_present() -> bool {
    use windows_sys::Win32::{Foundation::*, System::Diagnostics::ToolHelp::*};
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return true;
        }
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let found = loop {
            if ok == 0 {
                break GetLastError() != ERROR_NO_MORE_FILES;
            }
            let n = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..n]);
            if name.eq_ignore_ascii_case("explorer.exe")
                || name.eq_ignore_ascii_case("userinit.exe")
            {
                break true;
            }
            ok = Process32NextW(snapshot, &mut entry);
        };
        CloseHandle(snapshot);
        found
    }
}

fn owns_socket(pid: u32, port: u16) -> bool {
    let mut bytes = 0;
    unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut bytes,
            0,
            2,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if !(4..=16 * 1024 * 1024).contains(&bytes) {
            return false;
        }
        let mut buf = vec![0u32; bytes.div_ceil(4) as usize + 256];
        bytes = (buf.len() * 4) as u32;
        if GetExtendedTcpTable(
            buf.as_mut_ptr().cast(),
            &mut bytes,
            0,
            2,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        ) != 0
        {
            return false;
        }
        let n = buf[0] as usize;
        if n > (buf.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
            return false;
        }
        let rows = std::slice::from_raw_parts(buf[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), n);
        let local = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
        let vnc = 5900u16.to_be() as u32;
        !rows
            .iter()
            .any(|r| r.dwLocalPort == vnc && r.dwLocalAddr != local && r.dwState == 2)
            && rows.iter().any(|r| {
                r.dwLocalAddr == local
                    && r.dwRemoteAddr == local
                    && r.dwLocalPort == vnc
                    && r.dwRemotePort == port.to_be() as u32
                    && r.dwOwningPid == pid
                    && r.dwState == 5
            })
    }
}

// Negotiate the single supported security type; never downgrade to None.
// The VNC challenge and response pass between noVNC and the vendor service.
async fn negotiate<S: AsyncRead + AsyncWrite + Unpin, C: AsyncRead + AsyncWrite + Unpin>(
    server: &mut S,
    client: &mut C,
) -> Result<()> {
    let mut hello = [0; 12];
    server.read_exact(&mut hello).await?;
    ensure!(&hello == b"RFB 003.008\n");
    server.write_all(&hello).await?;
    let n = server.read_u8().await?;
    ensure!(n > 0 && n <= 32);
    let mut types = vec![0; n as usize];
    server.read_exact(&mut types).await?;
    ensure!(types.contains(&2) && !types.contains(&1));
    client.write_all(&hello).await?;
    client.flush().await?;
    let mut version = [0; 12];
    client.read_exact(&mut version).await?;
    ensure!(version == hello);
    client.write_all(&[1, 2]).await?;
    client.flush().await?;
    ensure!(client.read_u8().await? == 2);
    server.write_all(&[2]).await?;
    Ok(())
}

async fn authenticate<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    key: &hmac::Key,
    pin: &[u8; 32],
) -> Result<()> {
    let nonce = rand::random::<[u8; 32]>();
    stream.write_all(&nonce).await?;
    stream.flush().await?;
    let mut proof = [0; 32];
    stream.read_exact(&mut proof).await?;
    let mut message = b"CodexBox/console/v2".to_vec();
    message.extend(pin);
    message.extend(nonce);
    ensure!(hmac::verify(key, &message, &proof).is_ok());
    Ok(())
}

pub(super) async fn serve(path: PathBuf) -> Result<()> {
    let stamp = || {
        fs::metadata(&path)
            .ok()
            .filter(|m| m.len() == 32)?
            .modified()
            .ok()
    };
    let initial = stamp();
    ensure!(initial.is_some());
    let key = hmac::Key::new(hmac::HMAC_SHA256, &fs::read(&path)?);
    let id = rcgen::generate_simple_self_signed(vec!["console.invalid".into()])?;
    let pin: [u8; 32] = Sha256::digest(id.cert.der()).into();
    let cfg = ServerConfig::builder_with_provider(
        tokio_rustls::rustls::crypto::ring::default_provider().into(),
    )
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(
        vec![id.cert.der().clone()],
        PrivatePkcs8KeyDer::from(id.signing_key.serialize_der()).into(),
    )?;
    let acceptor = TlsAcceptor::from(Arc::new(cfg));
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 48523)).await?;
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 48524)).await?;
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let mut nets = crate::adapters::adapters();
    let pending = Arc::new(Semaphore::new(4));
    let active = Arc::new(Semaphore::new(1));
    let mut buf = [0; 96];
    let mut requests = 0;
    let mut clients = Vec::new();
    let mut refresh = Instant::now();
    loop {
        tokio::select! {
            _=tick.tick()=>{
                // Dropping this single-purpose runtime closes every accepted stream.
                if stamp()!=initial || (active.available_permits()==0 && shell_present()){return Ok(())}
                requests=0;
                if refresh.elapsed()>Duration::from_secs(4){
                    nets=crate::adapters::adapters();
                    refresh=Instant::now();
                }
                clients.retain(|(_,time):&(_,Instant)|time.elapsed()<Duration::from_secs(14));
            }
            Ok((n,SocketAddr::V4(peer)))=udp.recv_from(&mut buf)=>{
                if requests>=16||!nets.iter().any(|net|net.contains(*peer.ip())){continue}
                requests+=1;
                if let Some(msg)=reply(&key,&buf[..n],&pin){
                    clients.retain(|(ip,_)|ip!=peer.ip());
                    if clients.len()>=8{clients.remove(0);}
                    clients.push((*peer.ip(),Instant::now()));
                    let _=udp.send_to(&msg,peer).await;
                }
            }
            Ok((socket,SocketAddr::V4(peer)))=tcp.accept()=>{
                if !clients.iter().any(|(ip,_)|ip==peer.ip()){continue}
                let Ok(slot)=pending.clone().try_acquire_owned() else{continue};
                let (tls,key,active)=(acceptor.clone(),key.clone(),active.clone());
                tokio::spawn(async move{
                    let _slot=slot;
                    let handshake=async{
                        socket.set_nodelay(true)?;
                        let mut stream=tls.accept(socket).await?;
                        authenticate(&mut stream,&key,&pin).await?;
                        let _permit=active.try_acquire_owned()?;
                        ensure!(!shell_present());
                        let pid=service_pid().ok_or_else(||anyhow::anyhow!("no service"))?;
                        let mut server=TcpStream::connect((Ipv4Addr::LOCALHOST,5900)).await?;
                        server.set_nodelay(true)?;
                        ensure!(owns_socket(pid,server.local_addr()?.port()));
                        negotiate(&mut server,&mut stream).await?;
                        Ok::<_,anyhow::Error>((stream,server,_permit))
                    };
                    if let Ok(Ok((mut stream,mut server,_permit)))=timeout(Duration::from_secs(12),handshake).await{
                        let _=timeout(Duration::from_secs(300),tokio::io::copy_bidirectional(&mut stream,&mut server)).await;
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_only_v2_requests() {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &[1; 32]);
        let mut packet = vec![3; 17];
        packet.extend_from_slice(hmac::sign(&key, &packet).as_ref());
        let result = reply(&key, &packet, &[5; 32]).unwrap();
        assert_eq!(&result[17..49], &[5; 32]);
        hmac::verify(&key, &result[..49], &result[49..]).unwrap();
        assert!(reply(&key, &result, &[5; 32]).is_none());
        packet[4] ^= 1;
        assert!(reply(&key, &packet, &[5; 32]).is_none());
    }
    #[tokio::test]
    async fn vnc_requires_authentication() -> Result<()> {
        for security in [1u8, 2] {
            let (mut host, mut back) = tokio::io::duplex(64);
            let (mut phone, mut front) = tokio::io::duplex(64);
            host.write_all(b"RFB 003.008\n").await?;
            host.write_all(&[1, security]).await?;
            phone.write_all(b"RFB 003.008\n\x02").await?;
            let ok = negotiate(&mut back, &mut front).await.is_ok();
            assert_eq!(ok, security == 2);
            if ok {
                let mut got = [0; 14];
                phone.read_exact(&mut got).await?;
                assert_eq!(&got, b"RFB 003.008\n\x01\x02");
            }
        }
        Ok(())
    }
    #[tokio::test]
    async fn proof_bound_to_challenge_and_cert() {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &[1; 32]);
        for right in [true, false] {
            let (mut peer, mut socket) = tokio::io::duplex(64);
            let client = async {
                let mut nonce = [0u8; 32];
                peer.read_exact(&mut nonce).await.unwrap();
                let mut msg = b"CodexBox/console/v2".to_vec();
                msg.extend([if right { 1 } else { 2 }; 32]);
                msg.extend(nonce);
                peer.write_all(hmac::sign(&key, &msg).as_ref())
                    .await
                    .unwrap();
            };
            let (result, ()) = tokio::join!(authenticate(&mut socket, &key, &[1; 32]), client);
            assert_eq!(result.is_ok(), right);
        }
    }

    // Run explicitly only. Bind before connecting so an installed service is never contacted.
    #[test]
    #[ignore = "Needs exclusive use of the loopback fixture port"]
    fn verify_local_port_owner() -> Result<()> {
        let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 5900))?;
        let client = std::net::TcpStream::connect(socket.local_addr()?)?;
        let (peer, _) = socket.accept()?;
        let port = client.local_addr()?.port();
        assert!(owns_socket(std::process::id(), port));
        assert!(!owns_socket(0, port));
        assert!(!owns_socket(std::process::id(), 0));
        drop(peer);
        Ok(())
    }

    // No service registration, desktop access or real pairing. Only runs on explicit request.
    #[tokio::test]
    #[ignore = "Requires the Android build and tools/CheckConsole.java on the test classpath"]
    async fn android_console_interop() -> Result<()> {
        let cp = std::env::var("CODEX_BOX_CONSOLE_TEST_CP")?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let key = hmac::Key::new(hmac::HMAC_SHA256, &super::super::derive(&"a".repeat(64)));
        let id = rcgen::generate_simple_self_signed(vec!["console.invalid".into()])?;
        let pin: [u8; 32] = Sha256::digest(id.cert.der()).into();
        let cfg = ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::ring::default_provider().into(),
        )
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![id.cert.der().clone()],
            PrivatePkcs8KeyDer::from(id.signing_key.serialize_der()).into(),
        )?;
        let acceptor = TlsAcceptor::from(Arc::new(cfg));

        let fingerprint = pin.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let phone = tokio::task::spawn_blocking(move || {
            std::process::Command::new("java")
                .args([
                    "-ea",
                    "-cp",
                    &cp,
                    "box.mobile.CheckConsole",
                    &port.to_string(),
                    &fingerprint,
                ])
                .status()
        });
        timeout(Duration::from_secs(60), async {
            let (tcp, _) = listener.accept().await?;
            let mut tls = acceptor.accept(tcp).await?;
            authenticate(&mut tls, &key, &pin).await?;
            let (mut mock, mut server) = tokio::io::duplex(64);
            mock.write_all(b"RFB 003.008\n\x02\x02\x10").await?;
            negotiate(&mut server, &mut tls).await?;
            let mut received = [0; 13];
            mock.read_exact(&mut received).await?;
            ensure!(&received == b"RFB 003.008\n\x02");
            tls.write_all(&[0; 16]).await?;
            tls.flush().await?;
            ensure!(tls.read_u8().await? == 42);
            ensure!(phone.await??.success());
            Ok::<_, anyhow::Error>(())
        })
        .await?
    }
}
