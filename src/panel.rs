use serde_json::Value;
use std::{
    io::{self, BufRead, Write},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use tauri::Manager;

#[derive(Default)]
struct Model {
    latest: Mutex<String>,
    light: AtomicBool,
}
#[tauri::command]
fn status(state: tauri::State<'_, Model>) -> String {
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
fn control(action: String, app: tauri::AppHandle) -> Result<(), String> {
    if action == "collapse" {
        app.exit(0);
        return Ok(());
    }
    if !matches!(
        action.as_str(),
        "toggle"
            | "renew"
            | "unpair"
            | "boot-on"
            | "boot-phone"
            | "boot-install"
            | "boot-off"
            | "auto-on"
            | "agent-on"
            | "agent-off"
            | "restore-display"
            | "reading-on"
            | "reading-off"
            | "clipboard-on"
            | "clipboard-off"
            | "auto-off"
            | "sleep-on"
            | "sleep-off"
            | "wake-check"
            | "light-on"
            | "light-off"
            | "desktop-off"
            | "check-update"
            | "install-update"
            | "refresh"
            | "quit"
    ) && !action
        .strip_prefix("desktop-on ")
        .is_some_and(|v| v.parse::<u64>().is_ok())
        && !action
            .strip_prefix("nic ")
            .is_some_and(|v| v.parse::<std::net::Ipv4Addr>().is_ok())
    {
        return Err("操作不可用".into());
    }
    let mut stream = io::stdout().lock();
    writeln!(stream, "{action}")
        .and_then(|_| stream.flush())
        .map_err(|_| "后台连接已断开".into())
}

#[tauri::command]
async fn launch_uu() -> bool {
    tauri::async_runtime::spawn_blocking(crate::host::launch_uu)
        .await
        .unwrap_or(false)
}
#[tauri::command]
fn github_token(value: String) -> Result<(), String> {
    crate::update::save_token(value.trim()).map_err(|_| "无法保存令牌，请检查格式".to_owned())
}
/// The panel receives snapshots through inherited pipes only. No management HTTP port.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .manage(Model::default())
        .invoke_handler(tauri::generate_handler![
            status,
            control,
            github_token,
            launch_uu
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let win = app.get_webview_window("main").unwrap();
            let first = win.clone();
            thread::spawn(move || {
                for line in io::stdin().lock().lines().map_while(Result::ok) {
                    if line == "show" {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    } else if line == "quit" {
                        break;
                    } else if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        let m = handle.state::<Model>();
                        let light = v["light"].as_bool().unwrap_or(true);
                        let changed = !m.light.swap(light, Ordering::Relaxed) && light;
                        let mut latest = m.latest.lock().unwrap();
                        if changed && !latest.is_empty() {
                            break;
                        }
                        *latest = line;
                    }
                }
                handle.exit(0);
            });
            first.show()?;
            Ok(())
        })
        .on_window_event(|win, event| {
            if matches!(event, tauri::WindowEvent::Resized(_))
                && win.state::<Model>().light.load(Ordering::Relaxed)
                && win.is_minimized().unwrap_or(false)
            {
                win.app_handle().exit(0);
            } else if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if win.state::<Model>().light.load(Ordering::Relaxed) {
                    win.app_handle().exit(0);
                } else {
                    let _ = win.hide();
                }
            }
        })
        .run(tauri::generate_context!())
}
