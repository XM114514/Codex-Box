use crate::core::Bus;
use anyhow::Result;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    ptr::null_mut,
    thread,
    time::Duration,
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};

const WAKE: u32 = WM_APP + 110;

pub fn alert(text: &str) {
    let title: Vec<_> = "Codex Box\0".encode_utf16().collect();
    let msg: Vec<_> = text.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(null_mut(), msg.as_ptr(), title.as_ptr(), MB_ICONWARNING);
    }
}

fn launch(bus: &Bus) -> Result<Child> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--panel")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let tx = bus.tx.clone();
    let states = bus.state.clone();
    let (closed, probe) = std::sync::mpsc::channel::<()>();
    let show = bus.show.clone();
    let initial = show.load(std::sync::atomic::Ordering::Relaxed);
    thread::spawn(move || {
        let mut shown = initial;
        let mut prev = String::new();
        loop {
            let new = show.load(std::sync::atomic::Ordering::Relaxed);
            if shown != new {
                if writeln!(input, "show").is_err() {
                    break;
                }
                shown = new;
            }
            let data = states.borrow().clone();
            if data != prev && !data.is_empty() {
                if writeln!(input, "{data}").is_err() {
                    break;
                }
                prev = data;
            }
            if states.has_changed().is_err() {
                break;
            }
            if !matches!(
                probe.recv_timeout(Duration::from_millis(250)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
    });
    thread::spawn(move || {
        let mut line = String::new();
        while let Ok(n) = output.read_line(&mut line) {
            if n == 0 || line.len() > 100 {
                break;
            }
            let action = line.trim();
            if action == "quit" {
                post(WAKE + 1)
            } else {
                let _ = tx.send(action.into());
            }
            line.clear();
        }
        let _ = closed.send(());
    });
    Ok(child)
}
static UI_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn post(msg: u32) {
    unsafe {
        PostThreadMessageW(
            UI_THREAD.load(std::sync::atomic::Ordering::Relaxed),
            msg,
            0,
            0,
        );
    }
}

fn tray_image(active: bool) -> Result<Icon> {
    let mut pixels = include_bytes!("../icons/tray.rgba").to_vec();
    if active {
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            let distance = (i as i32 % 32 - 24).pow(2) + (i as i32 / 32 - 8).pow(2);
            if distance <= 56 {
                pixel.copy_from_slice(if distance <= 30 {
                    &[227, 40, 61, 255]
                } else {
                    &[255; 4]
                });
            }
        }
    }
    Ok(Icon::from_rgba(pixels, 32, 32)?)
}

pub fn quit_for_update() {
    post(WAKE + 1);
}
pub fn run() -> Result<()> {
    // Event used only to activate the existing panel on a second launch.
    let name: Vec<_> = "Local\\Elaina.CodexBox.Show.v2\0".encode_utf16().collect();
    let event = unsafe { CreateEventW(null_mut(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        anyhow::bail!("无法创建实例事件")
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            SetEvent(event);
            CloseHandle(event);
        }
        return Ok(());
    }
    let tid = unsafe { GetCurrentThreadId() };
    UI_THREAD.store(tid, std::sync::atomic::Ordering::Relaxed);
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
    }
    let bus = crate::core::start();
    let menu = Menu::new();
    let info = MenuItem::new("Codex Box  ·  0.10.0", false, None);
    let revoke = MenuItem::new("停止共享并撤销控制", false, None);
    let open = MenuItem::new("打开管理面板", true, None);
    let toggle = MenuItem::new("暂停连接", true, None);
    let renew = MenuItem::new("刷新配对口令", true, None);
    let light = CheckMenuItem::new("轻量模式", true, true, None);
    let quit = MenuItem::new("退出 Codex Box", true, None);
    menu.append_items(&[
        &info,
        &open,
        &revoke,
        &PredefinedMenuItem::separator(),
        &toggle,
        &renew,
        &light,
        &PredefinedMenuItem::separator(),
        &quit,
    ])?;
    let normal_icon = tray_image(false)?;
    let sharing_icon = tray_image(true)?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Codex Box")
        .with_menu_on_left_click(false)
        .with_icon(normal_icon.clone())
        .build()?;
    TrayIconEvent::set_event_handler(Some(|ev| {
        if matches!(
            ev,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            post(WAKE)
        }
    }));
    let ids = [
        open.id(),
        quit.id(),
        renew.id(),
        light.id(),
        toggle.id(),
        revoke.id(),
    ]
    .map(Clone::clone);
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(i) = ids.iter().position(|id| id == &event.id) {
            post(WAKE + i as u32)
        }
    }));
    let mut child = None;
    let mut shown = String::new();
    let mut clip = None;
    let tick = unsafe { SetTimer(null_mut(), 0, 800, None) };
    if !std::env::args().any(|v| v == "--tray") {
        post(WAKE);
    }
    loop {
        let got = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if got <= 0 {
            break;
        }
        if msg.message == WM_CLIPBOARDUPDATE {
            crate::clipboard::notification();
        }
        if msg.hwnd.is_null() && msg.message == WM_TIMER && msg.wParam == tick {
            if unsafe { WaitForSingleObject(event, 0) } == WAIT_OBJECT_0 {
                post(WAKE)
            }
            let data = bus.state.borrow().clone();
            if let Ok(s) = serde_json::from_str::<serde_json::Value>(&data) {
                let running = s["link"]["running"] == true;
                if s["link"]["streaming"] == true && s["link"]["clipboard"] == true {
                    clip.get_or_insert_with(crate::clipboard::Listener::new);
                } else {
                    clip = None;
                }
                let state = if !running {
                    "连接已暂停"
                } else if s["link"]["streaming"] == true {
                    "正在共享屏幕和键鼠"
                } else if s["link"]["desktopAllowed"] == true {
                    "已允许远程控制"
                } else if s["link"]["online"] == true {
                    "手机已连接"
                } else {
                    "等待连接"
                };
                let check = s["light"] == true;
                let key = format!("{state}{check}{}", s["link"]["bound"]);
                if shown != key {
                    info.set_text(format!("Codex Box  ·  {state}"));
                    let _ = tray.set_icon(Some(if s["link"]["streaming"] == true {
                        sharing_icon.clone()
                    } else {
                        normal_icon.clone()
                    }));
                    let _ = tray.set_tooltip(Some(format!("Codex Box · {state}")));
                    revoke.set_enabled(s["link"]["desktopAllowed"] == true);
                    toggle.set_text(if running {
                        "暂停连接"
                    } else {
                        "开启连接"
                    });
                    light.set_checked(check);
                    renew.set_enabled(running && s["link"]["bound"].is_null());
                    shown = key;
                }
            }
            continue;
        }
        if msg.hwnd.is_null() && (WAKE..=WAKE + 5).contains(&msg.message) {
            match msg.message - WAKE {
                0 => {
                    crate::update::auto_check();
                    if child
                        .as_mut()
                        .is_some_and(|c: &mut Child| c.try_wait().is_ok_and(|x| x.is_none()))
                    {
                        bus.show.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        match launch(&bus) {
                            Ok(c) => child = Some(c),
                            Err(e) => alert(&e.to_string()),
                        }
                    }
                }
                1 => break,
                3 => {
                    let _ = bus.tx.send(
                        if light.is_checked() {
                            "light-on"
                        } else {
                            "light-off"
                        }
                        .into(),
                    );
                }
                i => {
                    let _ = bus
                        .tx
                        .send(["", "", "renew", "", "toggle", "desktop-off"][i as usize].into());
                }
            }
        } else {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    unsafe {
        KillTimer(null_mut(), tick);
        CloseHandle(event);
    }
    let _ = bus.tx.send("quit".into());
    bus.thread.join().ok();
    if crate::update::RESTART.load(std::sync::atomic::Ordering::SeqCst) {
        crate::update::restart()?;
    }
    if let Some(mut c) = child {
        for _ in 0..20 {
            if matches!(c.try_wait(), Ok(Some(_))) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = c.kill();
    }
    Ok(())
}
