use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    os::windows::process::CommandExt,
    process::Command,
    ptr::{null, null_mut},
    sync::{OnceLock, mpsc},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static INFO: OnceLock<Value> = OnceLock::new();
pub fn inventory() -> Value {
    INFO.get_or_init(||{
        let output=Command::new("powershell.exe").creation_flags(0x08000000)
          .args(["-NoProfile","-NonInteractive","-Command",r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
$o=Get-CimInstance Win32_OperatingSystem
$c=Get-CimInstance Win32_ComputerSystem
@{os="$($o.Caption) $($o.Version)"; model="$($c.Manufacturer) $($c.Model)"; cpu=(Get-CimInstance Win32_Processor|Select-Object -First 1).Name; gpu=((Get-CimInstance Win32_VideoController).Name -join ' / ');ram=([math]::Round($c.TotalPhysicalMemory/1GB,1).ToString()+' GB')}|ConvertTo-Json -Compress"#]).output();
        output.ok().and_then(|o|serde_json::from_slice(&o.stdout).ok()).unwrap_or_else(||json!({"os":"Windows"}))
    }).clone()
}
pub fn warmup() {
    thread::spawn(|| {
        inventory();
    });
}
pub fn info() -> Value {
    INFO.get()
        .cloned()
        .unwrap_or_else(|| json!({"os":"Windows"}))
}

// Non-activating, click-through black surface on the primary screen.
// A local escape key and a short watchdog keep the user in control.
pub struct Shield(mpsc::Sender<()>);
impl Drop for Shield {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}
impl Shield {
    pub fn open() -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        thread::spawn(move || unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class.as_ptr(),
                null(),
                WS_POPUP | 4,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if hwnd.is_null() {
                return;
            }
            let hk = RegisterHotKey(
                hwnd,
                77,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_F11 as u32,
            ) != 0;
            if hk
                && SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) != 0
                && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0
            {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
                let _ = ready.send(());
                let mut msg = MSG::default();
                'run: while let Err(mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(Duration::from_millis(30))
                {
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_HOTKEY || msg.message == WM_QUIT {
                            break 'run;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if IsWindow(hwnd) == 0 {
                        break;
                    }
                }
            }
            if hk {
                UnregisterHotKey(hwnd, 77);
            }
            DestroyWindow(hwnd);
        });
        wait.recv_timeout(Duration::from_secs(2))?;
        Ok(Self(tx))
    }
}
pub fn action(shield: &mut Option<Shield>, name: &str) -> Result<Value> {
    match name {
        "privacyScreen" => {
            *shield = None;
            *shield = Some(Shield::open()?);
        }
        "normal" => *shield = None,
        "lock" => {
            *shield = None;
            ensure!(
                unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } != 0,
                "锁定失败"
            );
        }
        "shutdown" => {
            *shield = None;
            let bin = std::path::PathBuf::from(
                std::env::var_os("SystemRoot").ok_or(anyhow::anyhow!("Windows"))?,
            )
            .join("System32/shutdown.exe");
            ensure!(
                Command::new(bin)
                    .args(["/s", "/t", "0"])
                    .creation_flags(0x08000000)
                    .status()?
                    .success(),
                "关机失败"
            );
        }
        _ => bail!("操作不可用"),
    }
    Ok(json!({"accepted":true,"displayMode":name}))
}

pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "Windows PC".into())
}

// Only expose the presence of Codex, never process paths, PID, or arguments.
pub fn codex_running() -> Option<bool> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, Option<bool>)>> =
        std::sync::Mutex::new(None);
    let mut cache = CACHE.lock().ok()?;
    if let Some((t, v)) = *cache
        && t.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let value = unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        let found = loop {
            if ok == 0 {
                break (GetLastError() == ERROR_NO_MORE_FILES).then_some(false);
            }
            let end = entry
                .szExeFile
                .iter()
                .position(|&v| v == 0)
                .unwrap_or(entry.szExeFile.len());
            if end == 9
                && String::from_utf16_lossy(&entry.szExeFile[..end])
                    .eq_ignore_ascii_case("codex.exe")
            {
                break Some(true);
            }
            ok = Process32NextW(snap, &mut entry);
        };
        CloseHandle(snap);
        found
    };
    *cache = Some((std::time::Instant::now(), value));
    value
}
