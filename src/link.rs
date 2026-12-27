use crate::{
    adapters::{Adapter, display},
    desktop::{Frames, RemoteInput},
    protocol::{self, Phase},
};
use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use rcgen::generate_simple_self_signed;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::{
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{Semaphore, watch},
    task::JoinSet,
    time::{MissedTickBehavior, interval, timeout},
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
};
use tokio_tungstenite::{
    accept_hdr_async_with_config,
    tungstenite::{
        Message,
        handshake::server::{ErrorResponse, Request, Response},
        protocol::WebSocketConfig,
    },
};
pub const PORT: u16 = 48521;
const AGE: Duration = Duration::from_secs(300);
const HELLO: Duration = Duration::from_secs(12);
const IDLE: Duration = Duration::from_secs(42);
const HEARTBEAT: Duration = Duration::from_secs(12);
type Shared = Arc<Mutex<Session>>;
#[cfg(test)]
#[path = "link/tests.rs"]
mod transport_tests;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub discovering: bool,
    pub address: String,
    pub pin: String,
    pub fingerprint: String,
    pub connection_id: String,
    pub desktop_allowed: bool,
    pub clipboard: bool,
    pub streaming: bool,
    pub code: String,
    pub seconds: u64,
    pub bound: Option<Ipv4Addr>,
    pub online: bool,
    pub latency: Option<u64>,
    pub uptime: u64,
    pub note: String,
    pub checks: u64,
    pub error: String,
}
#[derive(Default, Clone, Copy)]
struct ExitPlan {
    mute: bool,
    lock: bool,
    viewed: bool,
    ending: bool,
}
impl ExitPlan {
    fn take(&mut self) -> (bool, bool) {
        let old = std::mem::take(self);
        (old.viewed && old.mute, old.viewed && old.lock)
    }
}
struct Session {
    forgotten: bool,
    record: Option<crate::pairing::Pair>,
    sound: Option<crate::audio::Sound>,
    uu_started: Option<Instant>,
    clipboard: crate::clipboard::Bridge,
    exit: ExitPlan,
    control: String,
    generation: u64,
    storage: Option<std::path::PathBuf>,
    start: Instant,
    secret: String,
    bound: Option<Ipv4Addr>,
    failed: u8,
    blocked: Option<Instant>,
    current: u64,
    ticket: String,
    allowed: bool,
    streaming: bool,
    revoke: watch::Sender<u64>,
    connected: Option<Instant>,
    latency: Option<u64>,
    checks: u64,
    note: String,
}
impl Session {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            forgotten: false,
            record: None,
            sound: None,
            uu_started: None,
            clipboard: Default::default(),
            exit: Default::default(),
            control: String::new(),
            generation: 0,
            storage: None,
            secret: format!("{:08}", rand::rng().random_range(0..100_000_000u32)),
            bound: None,
            failed: 0,
            blocked: None,
            current: rand::random(),
            ticket: String::new(),
            allowed: false,
            streaming: false,
            revoke: watch::channel(0).0,
            connected: None,
            latency: None,
            checks: 0,
            note: "连接服务已启动，等待手机搜索".into(),
        }
    }
    fn remaining(&self) -> u64 {
        AGE.saturating_sub(self.start.elapsed()).as_secs()
    }
    fn persist(&self) -> Result<()> {
        if let (Some(r), Some(file)) = (&self.record, &self.storage) {
            r.save(file)?
        }
        Ok(())
    }
    fn finish_control(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.clipboard = Default::default();
        self.control.clear();
        let (mute, lock) = self.exit.take();
        if mute && !crate::audio::mute() {
            self.note = "未能静音，请检查默认扬声器".into();
        }
        if lock && crate::host::action(&mut None, "lock", false).is_err() {
            self.note = "退出后锁屏失败".into();
        }
    }
    fn revoke_desktop(&mut self) {
        self.sound = None;
        self.allowed = false;
        self.streaming = false;
        self.finish_control();
        self.revoke.send_modify(|v| *v = v.wrapping_add(1));
    }
    fn accepts_desktop(&self, ip: Ipv4Addr, ticket: &[u8]) -> bool {
        self.connected.is_some()
            && self.bound == Some(ip)
            && self.allowed
            && !self.streaming
            && ticket.len() == 32
            && bool::from(self.ticket.as_bytes().ct_eq(ticket))
    }
    fn validate(&mut self, addr: Ipv4Addr, header: &[u8]) -> u16 {
        if self.forgotten {
            return 403;
        }
        if self.record.is_some() {
            return if bool::from(header.ct_eq(format!("Bearer {}", self.secret).as_bytes())) {
                101
            } else {
                403
            };
        }
        if self.bound.is_some_and(|ip| addr != ip) {
            return 403;
        }
        if self.bound.is_none() && self.remaining() == 0 {
            return 401;
        }
        if self.blocked.is_some_and(|t| Instant::now() < t) {
            return 429;
        }
        let expected = format!("Bearer {}", self.secret);
        if !bool::from(header.ct_eq(expected.as_bytes())) {
            self.failed += 1;
            self.note = "连接口令不匹配，请核对电脑上的 8 位数字".into();
            if self.failed >= 5 {
                self.failed = 0;
                self.blocked = Some(Instant::now() + Duration::from_secs(30));
                self.note = "口令连续错误，已暂停验证 30 秒".into();
            }
            return 401;
        }
        self.failed = 0;
        101
    }
}

pub struct Service {
    #[cfg(test)]
    der: tokio_rustls::rustls::pki_types::CertificateDer<'static>,
    info: Status,
    session: Shared,
    stop: watch::Sender<bool>,
    worker: tokio::task::JoinHandle<()>,
}
impl Service {
    pub async fn start(net: Adapter, port: u16) -> Result<Self> {
        Self::start_with(net, port, crate::pairing::path()).await
    }
    async fn start_with(
        net: Adapter,
        port: u16,
        storage: Option<std::path::PathBuf>,
    ) -> Result<Self> {
        let bind = |p| -> std::io::Result<TcpListener> {
            let socket = tokio::net::TcpSocket::new_v4()?;
            socket.bind((net.ip, p).into())?;
            socket.listen(32)
        };
        let listener = bind(port)
            .or_else(|e| {
                if port == PORT
                    && matches!(
                        e.kind(),
                        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                    )
                {
                    bind(PORT + 1)
                } else {
                    Err(e)
                }
            })
            .context("TCP 监听失败，请检查所选网卡和端口")?;
        let port = listener.local_addr()?.port();
        let identity = generate_simple_self_signed(vec![net.ip.to_string()])?;
        let mut initial = Session::new();
        let mut record = storage
            .as_ref()
            .filter(|p| p.exists())
            .and_then(|p| crate::pairing::Pair::load(p).ok());
        let mut der = identity.cert.der().clone();
        let mut private = identity.signing_key.serialize_der();
        if let Some(p) = record.as_mut() {
            private = p.key.clone();
            if p.host != net.ip {
                let signing = rcgen::KeyPair::try_from(private.as_slice())?;
                der = rcgen::CertificateParams::new(vec![net.ip.to_string()])?
                    .self_signed(&signing)?
                    .der()
                    .clone();
                p.cert = der.to_vec();
                p.host = net.ip;
            } else {
                der = p.cert.clone().into();
            }
            initial.bound = Some(p.phone);
            initial.secret = p.token.clone();
            initial.note = "已记住手机，等待安全重连".into();
        }
        if storage.is_some() {
            let read = record.as_ref().is_some_and(|r| r.control && r.reading);
            crate::settings::reading(read);
            crate::settings::agent(record.as_ref().is_some_and(|r| r.agent));
        }
        initial.storage = storage;
        initial.record = record;
        let credentials = Arc::new((der.to_vec(), private.clone()));
        let digest = Sha256::digest(der.as_ref());
        let pin = digest[..8]
            .chunks(2)
            .map(|b| format!("{:02X}{:02X}", b[0], b[1]))
            .collect::<Vec<_>>()
            .join(" ");
        let key = PrivatePkcs8KeyDer::from(private);
        let cfg = ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::ring::default_provider().into(),
        )
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![der.clone()], key.into())?;
        let acceptor = TlsAcceptor::from(Arc::new(cfg));
        let session = Arc::new(Mutex::new(initial));
        // Broadcast delivery on Windows requires INADDR_ANY. Only reply to the chosen subnet,
        // using the chosen interface as the reply source. No service secrets in discovery.
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).await.ok();
        let info = Status {
            running: true,
            discovering: udp.is_some(),
            address: format!("wss://{}:{port}", net.ip),
            fingerprint: format!("{digest:X}"),
            pin,
            ..Default::default()
        };
        let (stop, mut close) = watch::channel(false);
        let state = session.clone();
        let nic = net.clone();
        let worker = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            if let Some(s) = udp {
                tasks.spawn(discovery(s, nic.clone(), state.clone()));
            }
            let (active, _) = watch::channel(0u64);
            let slots = Arc::new(Semaphore::new(10));
            loop {
                tokio::select! {
                    _=close.changed()=>break,
                    Some(_)=tasks.join_next(),if !tasks.is_empty()=>{},
                    result=listener.accept()=>{
                        let Ok((stream,SocketAddr::V4(addr)))=result else {tokio::time::sleep(Duration::from_millis(100)).await; continue};
                        let ip=*addr.ip();
                        if !nic.contains(ip) {continue}
                        let Ok(permit)=slots.clone().try_acquire_owned() else {continue};
                        let (tls,shared,adapter,tx)=(acceptor.clone(),state.clone(),nic.clone(),active.clone());
                        let credentials=credentials.clone();
                        tasks.spawn(async move{
                            let _permit=permit;
                            let _=serve(stream,ip,tls,shared,adapter,tx,credentials).await;
                        });
                    }
                }
            }
            tasks.shutdown().await;
        });
        Ok(Self {
            #[cfg(test)]
            der,
            session,
            info,
            worker,
            stop,
        })
    }
    pub async fn shutdown(self) {
        self.session.lock().unwrap().revoke_desktop();
        let _ = self.stop.send(true);
        let _ = self.worker.await;
    }
    pub fn permission(&self, action: &str) {
        let mut s = self.session.lock().unwrap();
        let Some(pair) = s.record.as_mut() else {
            return;
        };
        match action {
            "reading-on" if pair.control => pair.reading = true,
            "reading-off" => {
                pair.reading = false;
                pair.agent = false;
            }
            "agent-on" if pair.control && pair.reading => pair.agent = true,
            "agent-off" => pair.agent = false,
            _ => return,
        }
        let (read, send) = (pair.reading, pair.agent);
        if s.persist().is_ok() {
            crate::settings::reading(read);
            crate::settings::agent(send);
        } else {
            crate::settings::reading(false);
            if let Some(r) = s.record.as_mut() {
                r.reading = false;
                r.agent = false;
            }
            s.note = "权限保存失败，请检查本机存储并重新授权".into();
            let _ = crate::pairing::forget();
        }
    }
    pub fn set_clipboard(&self, enable: bool) {
        let mut s = self.session.lock().unwrap();
        if let Some(record) = s.record.as_mut() {
            record.clipboard = enable;
            s.clipboard = Default::default();
            if enable && s.streaming {
                s.clipboard.begin();
            }
            if s.persist().is_err() {
                if let Some(record) = s.record.as_mut() {
                    record.clipboard = false;
                }
                s.note = "剪贴板设置无法保存，已停止同步".into();
            }
        }
    }
    pub fn set_desktop(&self, consent: Option<u64>) {
        let mut s = self.session.lock().unwrap();
        if let Some(id) = consent {
            if s.current == id && s.connected.is_some() {
                s.allowed = true;
                s.note = "已授权此手机，重连后仍可控制".into();
                if let Some(r) = s.record.as_mut() {
                    r.control = true
                }
                if s.persist().is_err() {
                    s.note = "保存失败，本次授权未持久化".into()
                }
            }
        } else {
            s.revoke_desktop();
            crate::boot::forget();
            let _ = crate::privacy::action("normal", true);
            crate::settings::reading(false);
            s.note = "已撤销此手机的控制权限".into();
            if let Some(r) = s.record.as_mut() {
                r.clipboard = false;
                r.reading = false;
                r.agent = false;
                r.control = false
            }
            if s.persist().is_err() {
                let _ = crate::pairing::forget();
                s.note = "授权记录写入失败，请解除配对".into()
            }
        }
    }
    pub fn forgotten(&self) -> bool {
        self.session.lock().unwrap().forgotten
    }
    pub fn snapshot(&self) -> Status {
        let s = self.session.lock().unwrap();
        let mut out = self.info.clone();
        out.seconds = s.remaining();
        if s.bound.is_none() && out.seconds > 0 {
            out.code = s.secret.clone()
        }
        out.bound = s.bound;
        out.online = s.connected.is_some();
        if out.online {
            out.connection_id = s.current.to_string();
        }
        out.desktop_allowed = s.allowed || s.record.as_ref().is_some_and(|r| r.control);
        out.streaming = s.streaming;
        out.clipboard = s.record.as_ref().is_some_and(|r| r.clipboard);
        out.latency = s.latency;
        out.uptime = s.connected.map_or(0, |t| t.elapsed().as_secs());
        out.note = s.note.clone();
        out.checks = s.checks;
        out
    }
}

fn reply(input: &[u8]) -> Option<String> {
    let (version, nonce) = std::str::from_utf8(input).ok()?.split_once(" FIND ")?;
    if !matches!(version, "CODEXBOX/1" | "CODEXBOX/2") {
        return None;
    }
    if nonce.len() != 16 || !nonce.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("{version} HERE {nonce}"))
}
async fn discovery(sock: UdpSocket, net: Adapter, state: Shared) {
    let mut buf = [0; 128];
    let mut last = Instant::now();
    let mut count = 0;
    while let Ok((len, SocketAddr::V4(addr))) = sock.recv_from(&mut buf).await {
        if !net.contains(*addr.ip()) {
            continue;
        }
        if last.elapsed() > Duration::from_secs(1) {
            count = 0;
            last = Instant::now()
        }
        if count >= 20 {
            continue;
        }
        if let Some(answer) = reply(&buf[..len]) {
            {
                let mut s = state.lock().unwrap();
                if s.record.is_none() && s.bound.is_some_and(|ip| ip != *addr.ip()) {
                    continue;
                }
                if s.bound.is_none() {
                    if s.remaining() == 0 {
                        continue;
                    }
                    s.note = format!("已回复 {} 的搜索，等待证书核对", addr.ip());
                }
            }
            count += 1;
            let _ = sock.send_to(answer.as_bytes(), addr).await;
        }
    }
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_rustls::server::TlsStream<TcpStream>>;

// This connection is useful only while the authenticated root connection and
// the local grant both live. Revocation drops the capture future and input guard.
async fn stream_desktop(
    mut ws: Socket,
    state: Shared,
    id: u64,
    mut revoked: watch::Receiver<u64>,
    control: String,
    prefs: u8,
) -> Result<()> {
    let start = tokio::select! {
        _=revoked.changed()=>return Ok(()),
        result=timeout(HELLO,ws.next())=>result?.context("Missing desktop start")??,
    };
    let config: serde_json::Value = serde_json::from_str(start.to_text()?)?;
    anyhow::ensure!(
        config["type"] == "start"
            && config["codec"] == "jpeg"
            && matches!(config["cursor"].as_str(), Some("client" | "server")),
        "Bad desktop start"
    );
    let width = config["maxWidth"]
        .as_u64()
        .context("Width")?
        .clamp(320, 3840) as u32;
    let fps = config["maxFps"].as_u64().context("FPS")?.clamp(1, 120);
    let frames = Frames::start(width)?;
    {
        let mut s = state.lock().unwrap();
        anyhow::ensure!(
            s.current == id && s.allowed && !s.streaming && !revoked.has_changed()?,
            "Permission expired"
        );
        if control.is_empty() || control != s.control || s.exit.ending {
            s.finish_control();
            s.control = control;
        }
        s.exit.mute = prefs & 1 != 0;
        s.exit.lock = prefs & 2 != 0;
        s.generation = s.generation.wrapping_add(1);
        s.streaming = true;
        if s.record.as_ref().is_some_and(|r| r.clipboard) {
            s.clipboard.begin();
        }
        s.note = "手机正在查看主屏幕，可操作键盘和鼠标".into();
    }
    let (mut sink, mut source) = ws.split();
    let permitted = || {
        let s = state.lock().unwrap();
        s.current == id && s.allowed && s.streaming
    };
    let send = async {
        let mut pace = interval(Duration::from_micros(1_000_000 / fps));
        pace.set_missed_tick_behavior(MissedTickBehavior::Skip);
        // Serialize acquisition, overlap encoding with the next capture and socket write.
        // Keep order and backpressure, and avoid multiple 32 MiB raw frames at 4K.
        let depth = if width <= 1920 && fps >= 50 { 2 } else { 1 };
        let ticks = futures_util::stream::unfold(pace, |mut clock| async move {
            clock.tick().await;
            Some(((), clock))
        });
        let pending = ticks.map(|_| frames.next()).buffered(depth);
        futures_util::pin_mut!(pending);
        while permitted() {
            let Some(jpeg) = pending.next().await.context("Capture stopped")?? else {
                continue;
            };
            if !permitted() {
                break;
            }
            let started = Instant::now();
            timeout(Duration::from_secs(3), sink.send(Message::binary(jpeg))).await??;
            frames.feedback(started.elapsed(), Duration::from_micros(1_000_000 / fps));
            let mut s = state.lock().unwrap();
            if s.current == id && s.allowed && s.streaming {
                s.exit.viewed = true;
            }
        }
        Ok::<(), anyhow::Error>(())
    };
    let receive = async {
        let mut input = RemoteInput::default();
        while let Some(message) = timeout(Duration::from_secs(20), source.next()).await? {
            match message? {
                Message::Text(text) => {
                    if !permitted() {
                        break;
                    }
                    input.apply(&serde_json::from_str(&text)?)?;
                }
                // Tungstenite queues pong automatically and flushes on next read/write.
                Message::Ping(_) | Message::Pong(_) => {}
                _ => break,
            }
        }
        Ok::<(), anyhow::Error>(())
    };
    let result = tokio::select! {
        biased;
        _=revoked.changed()=>None,
        r=send=>Some(r),
        r=receive=>Some(r),
    };
    let Some(result) = result else {
        let _ = timeout(
            Duration::from_millis(250),
            sink.send(Message::text(r#"{"type":"denied"}"#)),
        )
        .await;
        return Ok(());
    };
    if !revoked.has_changed().unwrap_or(true) {
        let mut s = state.lock().unwrap();
        if s.current == id && s.allowed {
            s.sound = None;
            s.streaming = false;
            if s.exit.ending || s.control.is_empty() {
                s.finish_control();
            } else {
                // Android stops video on app switches and quality changes. Only retain
                // progress for the same pane on this authenticated connection.
                let generation = s.generation;
                let state = state.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(22)).await;
                    let mut s = state.lock().unwrap();
                    if s.current == id && !s.streaming && s.generation == generation {
                        s.finish_control();
                    }
                });
            }
            s.note = if result.is_ok() {
                "已停止传输，本次连接仍允许远控"
            } else {
                "画面中断，请检查电脑是否锁屏后重试"
            }
            .into();
        }
    }
    result
}

async fn serve(
    stream: TcpStream,
    ip: Ipv4Addr,
    tls: TlsAcceptor,
    state: Shared,
    net: Adapter,
    active: watch::Sender<u64>,
    credentials: Arc<(Vec<u8>, Vec<u8>)>,
) -> Result<()> {
    stream.set_nodelay(true)?;
    let stream = match timeout(Duration::from_secs(50), tls.accept(stream)).await {
        Ok(Ok(stream)) => stream,
        _ => {
            let mut s = state.lock().unwrap();
            if s.bound.is_none() {
                s.note = "TLS 握手未完成，请在手机核对证书指纹".into()
            }
            bail!("TLS failed")
        }
    };
    let mut authenticated = String::new();
    let mut desktop = None;
    let verify = |req: &Request, res: Response| -> std::result::Result<Response, ErrorResponse> {
        let status = if (req.uri() != "/" && req.uri() != "/box/v1/desktop")
            || req.headers().contains_key("origin")
        {
            403
        } else {
            let h = req
                .headers()
                .get("authorization")
                .map(|v| v.as_bytes())
                .unwrap_or_default();
            let mut s = state.lock().unwrap();
            authenticated = s.secret.clone();
            if req.uri() == "/box/v1/desktop" {
                let key = req
                    .headers()
                    .get("x-box-desktop")
                    .map(|v| v.as_bytes())
                    .unwrap_or_default();
                if s.accepts_desktop(ip, key) {
                    let header = |k: &str| {
                        req.headers()
                            .get(k)
                            .and_then(|h| h.to_str().ok())
                            .unwrap_or("")
                    };
                    let control = header("x-box-control");
                    let valid =
                        control.len() == 32 && control.bytes().all(|v| v.is_ascii_hexdigit());
                    let prefs = if valid {
                        header("x-box-exit").parse::<u8>().unwrap_or(0)
                    } else {
                        0
                    };
                    desktop = Some((
                        s.current,
                        s.revoke.subscribe(),
                        if valid {
                            control.to_owned()
                        } else {
                            String::new()
                        },
                        prefs,
                    ));
                    s.validate(ip, h)
                } else {
                    403
                }
            } else {
                s.validate(ip, h)
            }
        };
        if status == 101 {
            Ok(res)
        } else {
            Err(Response::builder()
                .status(status)
                .header("Content-Length", "0")
                .header("Connection", "close")
                .body(None)
                .unwrap())
        }
    };
    let cfg = WebSocketConfig::default()
        .max_frame_size(Some(16384))
        .max_message_size(Some(32768));
    let mut ws = timeout(
        HELLO,
        accept_hdr_async_with_config(stream, verify, Some(cfg)),
    )
    .await??;
    if let Some((id, revoked, control, prefs)) = desktop {
        return stream_desktop(ws, state, id, revoked, control, prefs).await;
    }
    let ticket = format!("{:032x}", rand::random::<u128>());
    let mut new_token = None;
    let mut phase = Phase::New;
    // Let the initial connection see the single hardware inventory without blocking other sessions.
    if !cfg!(test) {
        let _ = timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(crate::host::inventory),
        )
        .await;
    }
    let display = display();
    timeout(HELLO, async {
        while phase != Phase::Online {
            match ws.next().await.transpose()? {
                Some(Message::Text(data)) => {
                    if let Some(mut ans) = protocol::dispatch(&mut phase, &data, &net, &display) {
                        if let Some(info) = ans.pointer_mut("/result/codexBox") {
                            info["canUnpair"] = true.into();
                            info["desktopTicket"] = ticket.clone().into();
                            let req: serde_json::Value = serde_json::from_str(&data)?;
                            if req
                                .pointer("/params/clientInfo/version")
                                .and_then(|v| v.as_str())
                                .is_some_and(|v| v != "1.6.4" && v != "1.7.0")
                                && authenticated.len() == 8
                            {
                                let token = format!(
                                    "{:032x}{:032x}",
                                    rand::random::<u128>(),
                                    rand::random::<u128>()
                                );
                                info["resumeToken"] = token.clone().into();
                                new_token = Some(token);
                            }
                        }
                        ws.send(Message::text(ans.to_string())).await?;
                    }
                }
                Some(Message::Ping(_)) => ws.flush().await?,
                _ => bail!("Connection closed before initialization"),
            }
        }
        Ok::<(), anyhow::Error>(())
    })
    .await??;
    let id = {
        let mut s = state.lock().unwrap();
        if s.secret != authenticated
            || (s.record.is_none() && s.bound.is_some_and(|x| x != ip))
            || (s.bound.is_none() && s.remaining() == 0)
        {
            bail!("Expired")
        }
        if let Some(token) = new_token {
            s.record = Some(crate::pairing::Pair {
                phone: ip,
                host: net.ip,
                cert: credentials.0.clone(),
                key: credentials.1.clone(),
                token: token.clone(),
                control: false,
                clipboard: false,
                reading: false,
                agent: false,
            });
            if let Err(err) = s.persist() {
                s.record = None;
                s.note = "不能保存配对，请检查用户目录权限".into();
                return Err(err);
            }
            s.secret = token;
        }
        s.bound = Some(ip);
        s.revoke_desktop();
        if let Some(r) = s.record.as_mut() {
            r.phone = ip;
            s.allowed = r.control;
        }
        s.ticket = ticket;
        s.current = s.current.wrapping_add(1);
        s.connected = Some(Instant::now());
        s.latency = None;
        s.note = format!("已验证 {ip}，连接已加密");
        active.send_replace(s.current);
        (s.current, active.subscribe())
    };
    let (id, mut cancel) = id;
    let library = Arc::new(Mutex::new(crate::library::Reader::default()));
    let mut agent = crate::agent::Remote::default();
    let mut beats = interval(HEARTBEAT);
    beats.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut sent = None;
    let mut pong = Instant::now();
    let mut seq = 0u64;
    let result:Result<()>=async{
        loop{
            let out=tokio::select!{
                _=cancel.changed()=>break,
                _=beats.tick()=>{
                    if !crate::settings::can_send() || !state.lock().unwrap().allowed {agent.clear();}
                    if pong.elapsed()>=IDLE {break}
                    seq+=1;
                    sent=Some(Instant::now());
                    Message::Ping(seq.to_be_bytes().to_vec().into())
                }
                message=ws.next()=>match message.transpose()?{
                    Some(Message::Pong(p))=>{
                        if p.as_ref()==seq.to_be_bytes() && let Some(time)=sent.take(){
                            pong=Instant::now();
                            let mut s=state.lock().unwrap();
                            if s.current==id {s.latency=Some(time.elapsed().as_millis() as u64);s.checks+=1;}
                        }
                        continue
                    }
                    Some(Message::Ping(_))=>{timeout(HELLO,ws.flush()).await??;continue}
                    Some(Message::Close(_))=>{let _=timeout(HELLO,ws.flush()).await;break}
                    Some(Message::Text(data))=>{
                        let request=serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default();
                        let value=if request["method"]=="box/agent" && !request["id"].is_null(){
                            let s=state.lock().unwrap();
                            let permitted=s.current==id && s.record.is_some() && s.allowed && crate::settings::can_send();
                            let result=if permitted {agent.request(&request["params"])}else{
                                agent.clear();
                                serde_json::json!({"denied":true,"error":"请在电脑设置中开启允许控制、允许读取对话和允许操作 Codex 会话"})
                            };
                            serde_json::json!({"id":request["id"],"result":result})
                        }else if request["method"]=="box/library" && !request["id"].is_null(){
                            let permit=||{let s=state.lock().unwrap();s.current==id && s.record.is_some() && s.allowed && crate::settings::can_read()};
                            let mut result=serde_json::json!({"error":"请在电脑设置中开启「允许控制」和「允许读取对话」"});
                            if permit(){
                                let args=request["params"].clone();
                                let reader=library.clone();
                                let fetched=tokio::task::spawn_blocking(move||reader.lock().unwrap().request(&args)).await?;
                                if permit(){result=fetched;}
                            }
                            serde_json::json!({"id":request["id"],"result":result})
                        }else if request["method"]=="box/exit" && !request["id"].is_null(){
                            let mut s=state.lock().unwrap();
                            let args=&request["params"];
                            let ok=s.current==id && s.allowed && s.record.is_some() && !s.control.is_empty() && args["control"]==s.control;
                            if ok {
                                if args["end"]==true {
                                    if s.streaming {s.exit.ending=true;}else{s.finish_control();}
                                }else if s.streaming {
                                    s.exit.mute=args["mute"]==true;
                                    s.exit.lock=args["lock"]==true;
                                }
                            }
                            serde_json::json!({"id":request["id"],"result":{"accepted":ok}})
                        }else if request["method"]=="box/clipboard" && !request["id"].is_null(){
                            let mut s=state.lock().unwrap();
                            let result=if s.current==id && s.allowed && s.streaming && s.record.as_ref().is_some_and(|r|r.clipboard){
                                s.clipboard.exchange(&request["params"])
                            }else if s.current==id && s.allowed && !s.control.is_empty() && s.record.as_ref().is_some_and(|r|r.clipboard){
                                // Refocus may precede the new video socket. Preserve both cursors
                                // without reading or writing either board during that transition.
                                serde_json::json!({"paused":true})
                            }else{serde_json::json!({"enabled":false})};
                            serde_json::json!({"id":request["id"],"result":result})
                        }else if request["method"]=="box/sound" && !request["id"].is_null(){
                            let mut s=state.lock().unwrap();
                            let op=request["params"]["op"].as_str().unwrap_or("");
                            let result=if s.current!=id || !s.allowed || s.record.is_none()||!s.streaming{
                                serde_json::json!({"error":"请先进入电脑控制并允许控制"})
                            }else if op=="stop"{s.sound=None;serde_json::json!({"stopped":true})}
                            else {
                                if op=="start" && s.sound.is_none(){s.sound=crate::audio::Sound::start().ok();}
                                match s.sound.as_mut().and_then(|a|a.pull().ok()){
                                    Some(data)=>serde_json::json!({"pcm":data}),
                                    None=>{s.sound=None;serde_json::json!({"error":"电脑音频未就绪，请检查默认扬声器和系统版本"})}
                                }
                            };
                            serde_json::json!({"id":request["id"],"result":result})
                        }else if request["method"]=="box/unpair" && !request["id"].is_null(){
                            let mut s=state.lock().unwrap();
                            if s.current==id && s.record.is_some() && s.storage.as_ref().is_some_and(|p|std::fs::remove_file(p).is_ok()){
                                s.revoke_desktop();
                                s.record=None;let _=crate::privacy::action("normal",true);
                                s.secret.clear();
                                crate::settings::reading(false);s.forgotten=true;
                                serde_json::json!({"id":request["id"],"result":{"removed":true}})
                            }else{serde_json::json!({"id":request["id"],"error":{"code":-32003,"message":"解除失败"}})}
                        }else if request["method"]=="box/display" && !request["id"].is_null(){
                            let s=state.lock().unwrap();
                            let mode=crate::privacy::current();
                            serde_json::json!({"id":request["id"],"result":{"displayMode":mode,"streaming":s.streaming,"standalone":true,"retained":true}})
                        }else if request["method"]=="box/launchUU" && !request["id"].is_null(){
                            let allowed={
                                let mut s=state.lock().unwrap();
                                let ok=s.current==id && s.allowed && s.record.is_some() && s.uu_started.is_none_or(|t| t.elapsed().as_secs()>=8);
                                if ok {s.uu_started=Some(Instant::now())}
                                ok
                            };
                            let ok=allowed && tokio::task::spawn_blocking(crate::host::launch_uu).await.unwrap_or(false);
                            serde_json::json!({"id":request["id"],"result":{"accepted":ok,"allowed":allowed}})
                        }else if request["method"]=="box/control" && !request["id"].is_null(){
                            let s=state.lock().unwrap();
                            let name=request["params"]["action"].as_str().unwrap_or_default();
                            let result=if s.allowed && s.current==id && s.record.is_some(){
                                let display_allowed=s.streaming || request["params"]["standalone"]==true;
                                crate::privacy::action(name,display_allowed)
                            }else{Err(anyhow::anyhow!("请在电脑上允许此手机控制"))};
                            match result{
                                Ok(v)=>serde_json::json!({"id":request["id"],"result":v}),
                                Err(e)=>serde_json::json!({"id":request["id"],"error":{"code":-32003,"message":e.to_string()}})
                            }
                        }else{
                            let Some(v)=protocol::dispatch(&mut phase,&data,&net,&display) else {continue};v
                        };
                        Message::text(value.to_string())
                    }
                    _=>break
                }
            };
            timeout(HELLO,ws.send(out)).await??;
        }
        Ok(())
    }.await;
    let mut s = state.lock().unwrap();
    if s.current == id {
        s.revoke_desktop();
        s.ticket.clear();
        s.connected = None;
        s.latency = None;
        s.note = "手机已离线，等待原设备重连".into()
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn challenge() {
        assert_eq!(
            reply(b"CODEXBOX/1 FIND 0123456789abcdef").unwrap(),
            "CODEXBOX/1 HERE 0123456789abcdef"
        );
        assert!(reply(b"CODEXBOX/1 FIND 0000").is_none());
        assert!(reply(b"CODEXBOX/1 FIND ;!!!456789abcdef").is_none());
    }
    #[test]
    fn scope() {
        let n = crate::adapters::sample();
        assert!(n.contains("192.168.1.9".parse().unwrap()));
        assert!(!n.contains("192.168.2.9".parse().unwrap()));
        assert!(!n.contains("8.8.8.8".parse().unwrap()));
    }
    #[test]
    fn expiry_and_throttle() {
        let ip = crate::adapters::sample().ip;
        let mut s = Session::new();
        let key = format!("Bearer {}", s.secret);
        assert_eq!(s.validate(ip, key.as_bytes()), 101);
        for _ in 0..5 {
            assert_eq!(s.validate(ip, b"bad"), 401)
        }
        assert_eq!(s.validate(ip, key.as_bytes()), 429);
        s.blocked = None;
        s.start -= AGE;
        assert_eq!(s.validate(ip, key.as_bytes()), 401);
        s.bound = Some(ip);
        assert_eq!(s.validate(ip, key.as_bytes()), 101);
        assert_eq!(s.validate(Ipv4Addr::LOCALHOST, key.as_bytes()), 403);
    }
}
