#![windows_subsystem = "windows"]
mod adapters;
mod agent;
mod audio;
mod boot;
mod clipboard;
mod codex;
mod core;
mod desktop;
mod host;
mod library;
mod link;
mod pairing;
mod panel;
mod privacy;
mod protocol;
mod settings;
mod tray;
mod update;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--boot-link") {
        std::process::exit(if boot::serve().is_ok() { 0 } else { 1 });
    }
    if std::env::args().nth(1).as_deref() == Some("--audio-guard") {
        std::process::exit(audio::guard())
    }
    if std::env::args().nth(1).as_deref() == Some("--display-guard") {
        std::process::exit(if privacy::guard() { 0 } else { 1 });
    }
    if std::env::args().nth(1).as_deref() == Some("--panel") {
        if let Err(e) = panel::run() {
            tray::alert(&format!("无法打开管理面板。请检查 WebView2。\n{e}"))
        }
    } else {
        unsafe {
            windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
        update::cleanup();
        if let Err(e) = tray::run() {
            tray::alert(&e.to_string())
        }
    }
}
