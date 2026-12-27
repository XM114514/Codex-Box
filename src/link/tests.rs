use super::*;
use tokio_rustls::{
    TlsConnector,
    rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use tokio_tungstenite::{
    WebSocketStream, client_async,
    tungstenite::{Error, client::IntoClientRequest},
};
type Client = WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>;

async fn connect(server: &Service, secret: &str) -> Result<Client> {
    request(server, secret, None).await
}
async fn request(server: &Service, secret: &str, ticket: Option<&str>) -> Result<Client> {
    let mut trust = RootCertStore::empty();
    trust.add(server.der.clone())?;
    let cfg = ClientConfig::builder_with_provider(
        tokio_rustls::rustls::crypto::ring::default_provider().into(),
    )
    .with_safe_default_protocol_versions()?
    .with_root_certificates(trust)
    .with_no_client_auth();
    let addr = server
        .info
        .address
        .trim_start_matches("wss://")
        .parse::<SocketAddr>()?;
    let tcp = TcpStream::connect(addr).await?;
    let socket = TlsConnector::from(Arc::new(cfg))
        .connect(ServerName::from(addr.ip()), tcp)
        .await?;
    let mut req = format!(
        "{}{}",
        server.info.address,
        if ticket.is_some() {
            "/box/v1/desktop"
        } else {
            ""
        }
    )
    .into_client_request()?;
    if let Some(t) = ticket {
        req.headers_mut().insert("X-Box-Desktop", t.parse()?);
    }
    req.headers_mut()
        .insert("Authorization", format!("Bearer {secret}").parse()?);
    Ok(client_async(req, socket).await?.0)
}
async fn init(client: &mut Client) -> Result<String> {
    init_with_display(client, "normal").await
}
async fn init_with_display(client: &mut Client, expected: &str) -> Result<String> {
    client.send(Message::text(r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex_box","title":"Codex Box","version":"1.6.4"},"capabilities":{"experimentalApi":true}}}"#)).await?;
    let resp: serde_json::Value = serde_json::from_str(client.next().await.unwrap()?.to_text()?)?;
    assert_eq!(resp["result"]["codexBox"]["os"], "Windows");
    client
        .send(Message::text(r#"{"method":"initialized"}"#))
        .await?;
    assert!(client.next().await.unwrap()?.is_ping());
    client.flush().await?;
    client.send(Message::Ping(b"abc".to_vec().into())).await?;
    assert_eq!(
        client.next().await.unwrap()?,
        Message::Pong(b"abc".to_vec().into())
    );
    let box_info = &resp["result"]["codexBox"];
    assert_eq!(box_info["desktop"], "jpeg-v1");
    assert_eq!(box_info["displayMode"], expected);
    assert_eq!(box_info["retained"], true);
    assert_eq!(box_info["restoreOnDisconnect"], false);
    assert_eq!(box_info["controls"][0], "keys");
    let ticket = box_info["desktopTicket"].as_str().unwrap();
    assert_eq!(ticket.len(), 32);
    Ok(ticket.to_string())
}

#[tokio::test]
async fn tls_discovery_reconnect_and_revoke() {
    timeout(Duration::from_secs(12), async {
        let mut n = crate::adapters::sample();
        n.ip = Ipv4Addr::LOCALHOST;
        let server = Service::start(n.clone(), 0).await?;
        let original = server.snapshot();
        let addr = original
            .address
            .trim_start_matches("wss://")
            .parse::<SocketAddr>()?;
        let udp = UdpSocket::bind((n.ip, 0)).await?;
        udp.send_to(b"CODEXBOX/1 FIND 0123456789abcdef", addr)
            .await?;
        let mut buf = [0; 80];
        let used = udp.recv(&mut buf).await?;
        assert_eq!(&buf[..used], b"CODEXBOX/1 HERE 0123456789abcdef");
        let e = connect(&server, "bad").await.unwrap_err();
        assert!(matches!(e.downcast_ref::<Error>(),Some(Error::Http(r)) if r.status()==401));
        let mut c = connect(&server, &original.code).await?;
        assert!(!server.snapshot().online);
        init(&mut c).await?;
        assert!(server.snapshot().online);
        assert_eq!(server.snapshot().checks, 1);
        assert_eq!(server.snapshot().code, "");
        drop(c);
        while server.snapshot().online {
            tokio::task::yield_now().await;
        }
        let mut c = connect(&server, &original.code).await?;
        init(&mut c).await?;
        assert_eq!(server.snapshot().checks, 2);
        server.shutdown().await;
        assert!(!matches!(c.next().await, Some(Ok(Message::Text(_)))));
        let replacement = Service::start(n, addr.port()).await?;
        assert_ne!(replacement.info.pin, original.pin);
        if replacement.snapshot().code != original.code {
            assert!(connect(&replacement, &original.code).await.is_err());
        }
        replacement.shutdown().await;
        Ok::<(), anyhow::Error>(())
    })
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn desktop_requires_live_grant_and_new_ticket() {
    timeout(Duration::from_secs(10), async {
        let mut n = crate::adapters::sample();
        n.ip = Ipv4Addr::LOCALHOST;
        let server = Service::start(n, 0).await?;
        let code = server.snapshot().code;
        let mut c = connect(&server, &code).await?;
        let ticket = init(&mut c).await?;
        assert!(!serde_json::to_string(&server.snapshot())?.contains(&ticket));
        let id: u64 = server.snapshot().connection_id.parse()?;
        server.set_desktop(Some(id.wrapping_add(1)));
        assert!(!server.snapshot().desktop_allowed);
        let e = request(&server, &code, Some(&ticket)).await.unwrap_err();
        assert!(matches!(e.downcast_ref::<Error>(),Some(Error::Http(r)) if r.status()==403));
        server.set_desktop(Some(id));
        assert!(request(&server, &code, Some("wrong")).await.is_err());
        assert!(request(&server, "bad", Some(&ticket)).await.is_err());
        let mut d = request(&server, &code, Some(&ticket)).await?;
        assert!(!server.snapshot().streaming);
        let start = Message::text(
            r#"{"type":"start","codec":"jpeg","maxWidth":1920,"maxFps":60,"cursor":"server"}"#,
        );
        d.send(start.clone()).await?;
        let frame = d.next().await.unwrap()?.into_data();
        assert!(frame.starts_with(&[0xff, 0xd8]) && frame.ends_with(&[0xff, 0xd9]));
        assert!(server.snapshot().streaming);
        assert!(request(&server, &code, Some(&ticket)).await.is_err());
        d.send(Message::text(
            r#"{"type":"move","x":0.25,"y":0.75,"seq":1}"#,
        ))
        .await?;
        d.send(Message::Ping(b"test".to_vec().into())).await?;
        while !d.next().await.unwrap()?.is_pong() {}
        server.set_desktop(None);
        while let Some(Ok(msg)) = d.next().await {
            if msg.is_text() {
                assert!(msg.to_text()?.contains("denied"));
                break;
            }
        }
        assert!(!server.snapshot().streaming && !server.snapshot().desktop_allowed);
        assert!(request(&server, &code, Some(&ticket)).await.is_err());
        server.set_desktop(Some(id));
        let mut d = request(&server, &code, Some(&ticket)).await?;
        d.send(start).await?;
        assert!(d.next().await.unwrap()?.is_binary());
        drop(c);
        while server.snapshot().online {
            tokio::task::yield_now().await;
        }
        assert!(!server.snapshot().desktop_allowed && !server.snapshot().streaming);
        let mut c2 = connect(&server, &code).await?;
        assert_ne!(init(&mut c2).await?, ticket);
        server.set_desktop(Some(id));
        assert!(!server.snapshot().desktop_allowed);
        server.set_desktop(Some(server.snapshot().connection_id.parse()?));
        assert!(request(&server, &code, Some(&ticket)).await.is_err());
        server.shutdown().await;
        Ok::<(), anyhow::Error>(())
    })
    .await
    .unwrap()
    .unwrap()
}

#[test]
fn inspect_real_adapter() {
    let adapters = crate::adapters::adapters();
    println!("Local candidates {adapters:?}");
    for a in adapters {
        assert!(a.contains(a.ip));
        assert_eq!(a.mac.len(), 17);
    }
}

#[tokio::test]
async fn persisted_credential_survives_restarts_and_honors_revocation() {
    timeout(Duration::from_secs(20),async{
        let mut net=crate::adapters::sample();
        net.ip=Ipv4Addr::LOCALHOST;
        let file=std::env::temp_dir().join(format!("codexbox-test-{}.dat",rand::random::<u64>()));
        let server=Service::start_with(net.clone(),0,Some(file.clone())).await?;
        let first=server.snapshot();
        let mut c=connect(&server,&first.code).await?;
        c.send(Message::text(r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex_box","version":"1.8.0"}}}"#)).await?;
        let resp:serde_json::Value=serde_json::from_str(c.next().await.unwrap()?.to_text()?)?;
        let info=&resp["result"]["codexBox"];
        let token=info["resumeToken"].as_str().unwrap();
        assert_eq!(token.len(),64);
        assert_eq!(info["restoreOnDisconnect"],false);
        assert_eq!(info["retained"],true);
        assert_eq!(info["displayMode"],crate::privacy::current());
        c.send(Message::text(r#"{"method":"initialized"}"#)).await?;
        assert!(c.next().await.unwrap()?.is_ping());
        c.send(Message::text(r#"{"method":"box/control","params":{"action":"normal"},"id":5}"#)).await?;
        assert!(c.next().await.unwrap()?.to_text()?.contains("-32003"));
        assert!(!serde_json::to_string(&server.snapshot())?.contains(token));
        assert!(connect(&server,&first.code).await.is_err());
        assert!(!server.snapshot().clipboard);
        server.set_clipboard(true);
        assert!(server.snapshot().clipboard);
        c.send(Message::text(r#"{"method":"box/clipboard","params":{"put":"c2FtcGxl"},"id":38}"#)).await?;
        assert!(c.next().await.unwrap()?.to_text()?.contains("\"enabled\":false"));
        server.set_desktop(Some(server.snapshot().connection_id.parse()?));
        server.permission("reading-on");server.permission("agent-on");
        drop(c);
        server.shutdown().await;
        let stored=crate::pairing::Pair::load(&file)?;
        assert!(stored.reading && stored.agent);
        let server=Service::start_with(net.clone(),0,Some(file.clone())).await?;
        assert_eq!(first.fingerprint,server.snapshot().fingerprint);
        assert!(server.snapshot().code.is_empty());
        let mut c=connect(&server,token).await?;
        let ticket=init(&mut c).await?;
        assert!(server.snapshot().desktop_allowed && server.snapshot().clipboard);
        server.permission("reading-off");
        let stored=crate::pairing::Pair::load(&file)?;
        assert!(!stored.reading&&!stored.agent);
        c.send(Message::text(r#"{"method":"box/clipboard","params":{},"id":39}"#)).await?;
        assert!(c.next().await.unwrap()?.to_text()?.contains("\"enabled\":false"));
        c.send(Message::text(r#"{"method":"box/display","id":41}"#)).await?;
        let status:serde_json::Value=serde_json::from_str(c.next().await.unwrap()?.to_text()?)?;
        assert_eq!(status["result"]["displayMode"],"normal");
        assert_eq!(status["result"]["streaming"],false);
        assert_eq!(status["result"]["standalone"],true);
        assert_eq!(status["result"]["retained"],true);
        assert_eq!(status["result"]["displayMode"],info["displayMode"]);
        c.send(Message::text(r#"{"method":"box/exit","id":51,"params":{"control":"other","end":true}}"#)).await?;
        let inactive:serde_json::Value=serde_json::from_str(c.next().await.unwrap()?.to_text()?)?;
        assert_eq!(inactive["result"]["accepted"],false);
        c.send(Message::text(r#"{"method":"box/control","params":{"action":"displayOff"},"id":42}"#)).await?;
        let rejected:serde_json::Value=serde_json::from_str(c.next().await.unwrap()?.to_text()?)?;
        assert_eq!(rejected["error"]["code"],-32003);
        assert!(rejected["error"]["message"].as_str().unwrap().contains("先进入电脑控制"));
        let desktop=request(&server,token,Some(&ticket)).await?;
        drop(desktop);
        c.send(Message::text(r#"{"method":"box/control","params":{"action":"normal"},"id":6}"#)).await?;
        assert!(c.next().await.unwrap()?.to_text()?.contains("accepted"));
        server.set_desktop(None);
        assert!(!server.snapshot().clipboard);
        server.shutdown().await;
        let server=Service::start_with(net,0,Some(file.clone())).await?;
        assert!(!server.snapshot().clipboard);
        let mut c=connect(&server,token).await?;
        let ticket=init(&mut c).await?;
        assert!(request(&server,token,Some(&ticket)).await.is_err());
        assert!(file.exists());
        c.send(Message::text(r#"{"method":"box/unpair","id":7}"#)).await?;
        assert!(c.next().await.unwrap()?.to_text()?.contains("removed"));
        assert!(server.forgotten() && !file.exists());
        assert!(connect(&server,token).await.is_err());
        server.shutdown().await;
        Ok::<(),anyhow::Error>(())
    }).await.unwrap().unwrap();
}

#[tokio::test]
#[ignore = "manual throughput measurement with a synthetic card"]
async fn loopback_1080p() -> Result<()> {
    let mut n = crate::adapters::sample();
    n.ip = Ipv4Addr::LOCALHOST;
    let server = Service::start_with(n, 0, None).await?;
    let code = server.snapshot().code;
    let mut c = connect(&server, &code).await?;
    let ticket = init(&mut c).await?;
    server.set_desktop(Some(server.snapshot().connection_id.parse()?));
    let mut d = request(&server, &code, Some(&ticket)).await?;
    d.send(Message::text(
        r#"{"type":"start","codec":"jpeg","maxWidth":1920,"maxFps":60,"cursor":"server"}"#,
    ))
    .await?;
    let mut begin = Instant::now();
    let mut bytes = 0;
    for n in 0..125 {
        let msg = timeout(Duration::from_secs(5), d.next())
            .await?
            .context("No frame")??;
        assert!(msg.is_binary());
        let data = msg.into_data();
        if n == 4 {
            let sof = data
                .windows(2)
                .position(|b| b == [0xff, 0xc0])
                .context("JPEG header")?;
            assert_eq!(&data[sof + 5..sof + 9], &[4, 56, 7, 128]);
            begin = Instant::now();
        }
        if n >= 5 {
            bytes += data.len();
        }
    }
    let elapsed = begin.elapsed().as_secs_f64();
    println!(
        "1920x1080 synthetic WSS: {:.1} FPS, {:.1} Mbit/s",
        120.0 / elapsed,
        bytes as f64 * 8e-6 / elapsed
    );
    drop((c, d));
    server.shutdown().await;
    Ok(())
}

/// A real loopback TLS session. Only prints classifications, never account contents.
#[tokio::test]
#[ignore = "Requires Codex to be running and an explicitly selected local or fixture profile"]
async fn live_route_wss() -> Result<()> {
    let mut net = crate::adapters::sample();
    net.ip = Ipv4Addr::LOCALHOST;
    let server = Service::start(net, 0).await?;
    let mut phone = connect(&server, &server.snapshot().code).await?;
    init(&mut phone).await?;
    for request_details in [false, true] {
        let req =
            serde_json::json!({"id":9,"method":"box/status","params":{"identity":request_details}});
        phone.send(Message::text(req.to_string())).await?;
        let reply = timeout(Duration::from_secs(5), phone.next())
            .await?
            .unwrap()?;
        let parsed: serde_json::Value = serde_json::from_str(reply.to_text()?)?;
        let result = &parsed["result"];
        assert!(result["codexRunning"] == true);
        if !request_details {
            assert!(result.as_object().unwrap().len() == 1);
            continue;
        }
        assert!(
            result
                .as_object()
                .unwrap()
                .keys()
                .all(|k| matches!(k.as_str(), "codexRunning" | "login" | "email" | "route"))
        );
        assert!(result["route"].is_string() && result["login"].is_string());
        if let Ok(expected) = std::env::var("BOX_EXPECT_ROUTE") {
            assert!(
                result["route"] == expected
                    && result["login"] == "chatgpt"
                    && result["email"].is_string()
            );
        }
        println!(
            "WSS login {} · route {} · email available {}",
            result["login"],
            result["route"],
            result["email"].is_string()
        );
    }
    Ok(())
}

#[test]
fn exit_actions_require_real_control_and_run_once() {
    let mut p = ExitPlan {
        mute: true,
        lock: true,
        ..Default::default()
    };
    assert_eq!(p.take(), (false, false));
    for (mute, lock) in [(true, false), (false, true), (true, true)] {
        let mut p = ExitPlan {
            mute,
            lock,
            viewed: true,
            ending: true,
        };
        assert_eq!(p.take(), (mute, lock));
        assert_eq!(p.take(), (false, false));
    }
}

#[tokio::test]
#[ignore = "Run alone because the guard is PC-wide. A pipe fixture replaces physical output."]
async fn privacy_across_reconnect() -> Result<()> {
    let mut net = crate::adapters::sample();
    net.ip = Ipv4Addr::LOCALHOST;
    let server = Service::start_with(net, 0, None).await?;
    let code = server.snapshot().code;
    let mut phone = connect(&server, &code).await?;
    init(&mut phone).await?;
    for mode in ["privacyScreen", "displayOff"] {
        crate::privacy::mock_cover(mode)?;
        phone.close(None).await?;
        drop(phone);
        timeout(Duration::from_secs(4), async {
            while server.snapshot().online {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        assert_eq!(crate::privacy::current(), mode);
        phone = connect(&server, &code).await?;
        init_with_display(&mut phone, mode).await?;
        phone
            .send(Message::text(r#"{"method":"box/display","id":41}"#))
            .await?;
        let status: serde_json::Value =
            serde_json::from_str(phone.next().await.unwrap()?.to_text()?)?;
        assert_eq!(status["result"]["displayMode"], mode);
        assert_eq!(status["result"]["streaming"], false);
        // Local restore must be reflected immediately without requiring another stream.
        crate::privacy::action("normal", true)?;
        phone
            .send(Message::text(r#"{"method":"box/display","id":42}"#))
            .await?;
        let status: serde_json::Value =
            serde_json::from_str(phone.next().await.unwrap()?.to_text()?)?;
        assert_eq!(status["result"]["displayMode"], "normal");
    }
    drop(phone);
    server.shutdown().await;
    Ok(())
}
