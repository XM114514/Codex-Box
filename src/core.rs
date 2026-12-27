use crate::{
    adapters::adapters,
    link::{PORT, Service, Status},
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::AtomicU32},
    thread,
    time::Duration,
};
use tokio::sync::{mpsc, watch};

pub struct Bus {
    pub tx: mpsc::UnboundedSender<String>,
    pub state: watch::Receiver<String>,
    pub show: Arc<AtomicU32>,
    pub thread: thread::JoinHandle<()>,
}

pub fn start() -> Bus {
    let (tx, rx) = mpsc::unbounded_channel();
    let (writer, state) = watch::channel(String::new());
    let thread = thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run(rx, writer));
    });
    Bus {
        tx,
        state,
        show: Arc::default(),
        thread,
    }
}

fn preference() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("CodexBox")
            .join("mode"),
    )
}
async fn run(mut rx: mpsc::UnboundedReceiver<String>, writer: watch::Sender<String>) {
    crate::host::warmup();
    crate::settings::startup("read");
    crate::boot::setup("read");
    let mut power = crate::settings::Power::load();
    crate::update::auto_check();
    let mut list = adapters();
    let mut selected = list.first().cloned();
    let mut light = preference()
        .and_then(|p| fs::read_to_string(p).ok())
        .as_deref()
        != Some("normal");
    let mut service: Option<Service> = None;
    let mut error = String::new();
    let mut now = tokio::time::interval(Duration::from_secs(1));
    let mut restart = true;
    let mut enabled = true;
    let mut ticks = 0;
    loop {
        if service.as_ref().is_some_and(Service::forgotten) {
            restart = true;
        }
        if restart {
            if let Some(old) = service.take() {
                old.shutdown().await
            }
            error.clear();
            if enabled && let Some(adapter) = selected.clone() {
                match Service::start(adapter, PORT).await {
                    Ok(new) => service = Some(new),
                    Err(e) => error = format!("{e:#}"),
                }
            }
            restart = false;
        }
        let mut link = service
            .as_ref()
            .map(Service::snapshot)
            .unwrap_or_else(|| Status {
                error: error.clone(),
                ..Default::default()
            });
        if list.is_empty() {
            link.error = "未找到局域网网卡，请接入以太网或 Wi-Fi 后刷新".into()
        }
        writer.send_replace(
            json!({"privacy":crate::privacy::current(),"settings":power.snapshot(),"adapters":list,"selected":selected,"link":link,"light":light,"update":crate::update::snapshot()}).to_string(),
        );
        let action = tokio::select! {
            r=rx.recv()=>match r{Some(a)=>a,None=>break},
            _=now.tick()=>{ticks+=1;if ticks%1800==0{crate::update::auto_check();} if ticks%15==0{"probe".to_string()}else{continue}}
        };
        match action.as_str() {
            "quit" => break,
            "check-update" | "install-update" => crate::update::start(action == "install-update"),
            "toggle" => {
                enabled = service.is_none();
                restart = true
            }
            "agent-on" | "agent-off" | "reading-on" | "reading-off" => {
                if let Some(s) = &service {
                    s.permission(&action);
                }
            }
            "restore-display" => {
                let _ = crate::privacy::action("normal", true);
            }
            "boot-on" | "boot-phone" | "boot-install" | "boot-off" => crate::boot::setup(&action),
            "auto-on" | "auto-off" => crate::settings::startup(&action),
            "sleep-on" | "sleep-off" => power.set(action == "sleep-on"),
            "wake-check" => {
                if let Some(n) = &selected {
                    crate::settings::wake(n.ip)
                }
            }
            "renew"
                if service
                    .as_ref()
                    .is_some_and(|s| s.snapshot().bound.is_none()) =>
            {
                restart = true
            }
            "unpair" if service.is_some() => {
                let _ = crate::privacy::action("normal", true);
                crate::settings::reading(false);
                if let Some(old) = service.take() {
                    old.shutdown().await
                }
                if crate::pairing::forget().is_ok() {
                    restart = true
                } else {
                    error = "无法移除本机配对，请检查权限".into()
                }
            }
            "clipboard-on" | "clipboard-off" => {
                if let Some(s) = &service {
                    s.set_clipboard(action == "clipboard-on");
                }
            }
            "desktop-off" => {
                if let Some(s) = &service {
                    s.set_desktop(None)
                }
            }
            _ if action.starts_with("desktop-on ") => {
                if let Some(s) = &service
                    && let Ok(id) = action[11..].parse()
                {
                    s.set_desktop(Some(id))
                }
            }
            "light-on" | "light-off" => {
                light = action == "light-on";
                if let Some(p) = preference() {
                    let _ = fs::create_dir_all(p.parent().unwrap());
                    let _ = fs::write(p, if light { "light" } else { "normal" });
                }
            }
            "refresh" | "probe" => {
                list = adapters();
                let prev = selected.take();
                selected = list
                    .iter()
                    .find(|n| Some(*n) == prev.as_ref())
                    .or_else(|| {
                        list.iter()
                            .find(|n| prev.as_ref().is_some_and(|last| last.mac == n.mac))
                    })
                    .cloned();
                if selected.is_none() && (action == "refresh" || prev.is_none()) {
                    selected = list.first().cloned()
                }
                if prev != selected || (enabled && service.is_none()) {
                    restart = true
                }
            }
            _ => {
                if let Some(ip) = action.strip_prefix("nic ")
                    && let Some(n) = list.iter().find(|n| n.ip.to_string() == ip)
                    && Some(n) != selected.as_ref()
                {
                    selected = Some(n.clone());
                    restart = true
                }
            }
        }
    }
    if let Some(s) = service {
        s.shutdown().await;
    }
}
