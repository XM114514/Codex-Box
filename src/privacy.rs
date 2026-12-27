//! A guard process owns the local cover and the physical monitor handle.
//! It can still wake the monitor after the tray exits or the sender stalls.
use anyhow::{Context, Result, bail};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Power::*},
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

// Owned by the PC, independent of the stream, network interface and phone lifetime.
// The guard still restores on pipe failure, PC exit, hotkey or watchdog expiry.
static DISPLAY: std::sync::Mutex<Option<Shield>> = std::sync::Mutex::new(None);
pub fn current() -> &'static str {
    let mut display = DISPLAY.lock().unwrap();
    if let Some(s) = display.as_mut()
        && s.running()
        && s.renew()
    {
        return s.mode;
    }
    *display = None;
    "normal"
}
pub fn action(name: &str, allowed: bool) -> Result<serde_json::Value> {
    crate::host::action(&mut DISPLAY.lock().unwrap(), name, allowed)
}
const RENEW: Duration = Duration::from_millis(750);
const EXPIRY: Duration = Duration::from_secs(6);
const ON: u32 = 1;
const SLEEP: u32 = 4;
const MODE: u8 = 0xd6;
pub struct Shield {
    proc: Child,
    input: Option<ChildStdin>,
    last: Instant,
    pub mode: &'static str,
}
impl Shield {
    pub fn open(off: bool) -> Result<Self> {
        let mut proc = Command::new(std::env::current_exe()?)
            .arg("--display-guard")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = proc.stdin.take().context("无法创建防窥管道")?;
        let mut output = proc.stdout.take().context("无法接收防窥状态")?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut status = [0];
            if output.read_exact(&mut status).is_ok() {
                let _ = tx.send(status[0]);
            }
        });
        input.write_all(if off { b"D" } else { b"M" })?;
        match rx.recv_timeout(Duration::from_secs(4)) {
            Ok(b'Y') => {}
            Ok(b'P') => bail!("显示器未响应电源控制。请检查 DDC/CI 或改用隐私屏保"),
            Ok(b'N') => bail!("防窥模式仅支持单屏，请先断开其他显示器"),
            Ok(b'K') => bail!("恢复快捷键 Ctrl + Alt + F11 被占用"),
            _ => bail!("无法确认防窥状态，已请求恢复显示"),
        }
        Ok(Self {
            proc,
            input: Some(input),
            last: Instant::now(),
            mode: if off { "displayOff" } else { "privacyScreen" },
        })
    }
    pub fn renew(&mut self) -> bool {
        if self.last.elapsed() < RENEW {
            return true;
        }
        self.last = Instant::now();
        self.input
            .as_mut()
            .is_some_and(|pipe| pipe.write_all(b".").is_ok())
    }
    pub fn running(&mut self) -> bool {
        matches!(self.proc.try_wait(), Ok(None))
    }
    pub fn restore(&mut self) -> bool {
        self.input.take();
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            match self.proc.try_wait() {
                Ok(Some(code)) => return code.success(),
                Err(_) => return false,
                _ => thread::sleep(Duration::from_millis(25)),
            }
        }
        false
    }
}
impl Drop for Shield {
    fn drop(&mut self) {
        // Closing the last writer also works during cancellation or shutdown.
        self.input.take();
    }
}

struct Monitor(HANDLE);
impl Monitor {
    fn primary() -> Option<Self> {
        unsafe {
            if GetSystemMetrics(SM_CMONITORS) != 1 {
                return None;
            }
            let screen = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut count = 0;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) == 0 || count != 1 {
                return None;
            }
            let mut physical = PHYSICAL_MONITOR::default();
            if GetPhysicalMonitorsFromHMONITOR(screen, 1, &mut physical) == 0 {
                return None;
            }
            Some(Self(physical.hPhysicalMonitor))
        }
    }
    fn power(&self) -> Option<u32> {
        let (mut state, mut maximum) = (0, 0);
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(self.0, MODE, null_mut(), &mut state, &mut maximum)
        };
        (ok != 0).then_some(state)
    }
    fn set(&self, value: u32) -> bool {
        unsafe { SetVCPFeature(self.0, MODE, value) != 0 }
    }
    fn wake(&self) -> bool {
        let mut sent = false;
        for attempt in 0..6 {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(450));
            }
            sent |= self.set(ON);
            thread::sleep(Duration::from_millis(160));
            if self.power() == Some(ON) {
                return true;
            }
        }
        sent && self.power() == Some(ON)
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            DestroyPhysicalMonitor(self.0);
        }
    }
}

// BGRA is converted by GDI. COLORREF below is 0x00BBGGRR.
const NAVY: u32 = 0x180e08;
unsafe fn draw(dc: HDC, mut rect: RECT) {
    unsafe {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let brush = CreateSolidBrush(NAVY);
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
        let edge = (height.min(width) / 11).clamp(52, 176);
        let gap = edge / 4;
        let line = edge / 2;
        let top = (height - edge - gap - line) / 2;
        let png = include_bytes!("../icons/icon.png");
        let icon = CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as u32,
            1,
            0x30000,
            edge,
            edge,
            LR_DEFAULTCOLOR,
        );
        if !icon.is_null() {
            DrawIconEx(
                dc,
                (width - edge) / 2,
                top,
                icon,
                edge,
                edge,
                0,
                null_mut(),
                DI_NORMAL,
            );
            DestroyIcon(icon);
        }
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let font = CreateFontW(
            -(edge * 36 / 100),
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0xf9e6db);
        let label: Vec<u16> = "CodexBox".encode_utf16().collect();
        rect.top = top + edge + gap;
        rect.bottom = rect.top + line;
        DrawTextW(
            dc,
            label.as_ptr(),
            label.len() as i32,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                draw(dc, rect);
                EndPaint(hwnd, &paint);
                0
            }
            WM_ERASEBKGND => 1,
            WM_NCHITTEST => HTTRANSPARENT as isize,
            WM_DISPLAYCHANGE if GetSystemMetrics(SM_CMONITORS) == 1 => {
                pin(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_DISPLAYCHANGE | WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
struct Cover(HWND);
impl Cover {
    unsafe fn create() -> Option<Self> {
        unsafe {
            let name: Vec<u16> = "CodexBoxPrivacy\0".encode_utf16().collect();
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(window),
                lpszClassName: name.as_ptr(),
                hInstance: module,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return None;
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                name.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let cover = Self(hwnd);
            if SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0
                || SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0
            {
                return None;
            }
            let mut affinity = 0;
            if GetWindowDisplayAffinity(hwnd, &mut affinity) == 0
                || affinity != WDA_EXCLUDEFROMCAPTURE
            {
                return None;
            }
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            pin(hwnd);
            UpdateWindow(hwnd);
            Some(cover)
        }
    }
}
impl Drop for Cover {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

fn report(byte: u8) -> bool {
    let mut out = std::io::stdout().lock();
    out.write_all(&[byte]).and_then(|_| out.flush()).is_ok()
}
// Reassert topmost without taking focus from the remotely controlled app.
unsafe fn pin(hwnd: HWND) {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        );
    }
}
// Out-of-context events wake the guard's message queue as soon as a competing
// window appears. Do not inspect window text, inject code or take input focus.
struct ZOrderEvents(Vec<HWINEVENTHOOK>);
impl ZOrderEvents {
    unsafe extern "system" fn wake(
        _: HWINEVENTHOOK,
        _: u32,
        _: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
    }
    fn subscribe() -> Self {
        Self(
            [
                EVENT_SYSTEM_FOREGROUND,
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_REORDER,
                EVENT_SYSTEM_MENUPOPUPSTART,
                EVENT_SYSTEM_MINIMIZEEND,
            ]
            .into_iter()
            .filter_map(|event| unsafe {
                let hook = SetWinEventHook(
                    event,
                    event,
                    null_mut(),
                    Some(Self::wake),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                (!hook.is_null()).then_some(hook)
            })
            .collect(),
        )
    }
}
impl Drop for ZOrderEvents {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            unsafe {
                UnhookWinEvent(h);
            }
        }
    }
}
fn listen(rx: &mpsc::Receiver<u8>, cover: &Cover) {
    let _events = ZOrderEvents::subscribe();
    let mut msg = MSG::default();
    let mut last = Instant::now();
    loop {
        unsafe {
            // Bound each pass even if the desktop continuously emits events.
            for _ in 0..64 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_HOTKEY || msg.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if IsWindow(cover.0) == 0 {
                return;
            }
            if GetWindow(cover.0, GW_HWNDPREV) != null_mut()
                || GetTopWindow(null_mut()) != cover.0
                || IsWindowVisible(cover.0) == 0
                || IsIconic(cover.0) != 0
            {
                if IsIconic(cover.0) != 0 {
                    ShowWindow(cover.0, SW_SHOWNOACTIVATE);
                }
                pin(cover.0);
                SetWindowPos(
                    cover.0,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
        if last.elapsed() >= EXPIRY {
            return;
        }
        match rx.try_recv() {
            Ok(b'.') => last = Instant::now(),
            Err(mpsc::TryRecvError::Empty) => unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            },
            _ => return,
        }
    }
}
pub fn guard() -> bool {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut b = [0];
        while input.read_exact(&mut b).is_ok() {
            if tx.send(b[0]).is_err() {
                break;
            }
        }
    });
    let off = match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(b'D') => true,
        Ok(b'M') => false,
        _ => return false,
    };
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        if GetSystemMetrics(SM_CMONITORS) != 1 {
            report(b'N');
            return false;
        }
        if RegisterHotKey(
            null_mut(),
            77,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_F11 as u32,
        ) == 0
        {
            report(b'K');
            return false;
        }
        if SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) == 0 {
            return false;
        }
    }
    let monitor = if off {
        let Some(panel) = Monitor::primary().filter(|m| m.power() == Some(ON)) else {
            report(b'P');
            return false;
        };
        Some(panel)
    } else {
        None
    };
    let Some(cover) = (unsafe { Cover::create() }) else {
        report(b'E');
        return false;
    };
    if let Some(panel) = &monitor
        && !panel.set(SLEEP)
    {
        panel.wake();
        report(b'P');
        return false;
    }
    if report(b'Y') {
        listen(&rx, &cover);
    }
    let restored = monitor.as_ref().is_none_or(Monitor::wake);
    drop(cover);
    unsafe {
        UnregisterHotKey(null_mut(), 77);
        SetThreadExecutionState(ES_CONTINUOUS);
    }
    restored
}

// Only the isolated transport test uses this pipe. Never create a window or touch a monitor.
#[cfg(test)]
pub(crate) fn mock_cover(mode: &'static str) -> Result<()> {
    let mut proc = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "privacy::tests::pipe_sink",
            "--ignored",
            "--nocapture",
        ])
        .env("CODEXBOX_MOCK_DISPLAY_PIPE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .spawn()?;
    let input = proc.stdin.take();
    *DISPLAY.lock().unwrap() = Some(Shield {
        proc,
        input,
        last: Instant::now() - RENEW,
        mode,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "Subprocess only for privacy_across_reconnect"]
    fn pipe_sink() {
        if std::env::var_os("CODEXBOX_MOCK_DISPLAY_PIPE").is_some() {
            std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink()).unwrap();
        }
    }
    use super::*;
    #[test]
    fn display_requires_stream_or_explicit_independent_grant() {
        let mut guard = None;
        for name in ["displayOff", "privacyScreen", "unsupported"] {
            assert!(crate::host::action(&mut guard, name, false).is_err());
            assert!(guard.is_none());
        }
        assert_eq!(
            crate::host::action(&mut guard, "normal", false).unwrap()["displayMode"],
            "normal"
        );
    }
    #[test]
    #[ignore = "Renders to a memory bitmap only"]
    fn preview_cover() {
        unsafe {
            let (w, h) = (1280, 720);
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let mem = CreateCompatibleDC(null_mut());
            let mut data = null_mut();
            let bitmap = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            assert!(!bitmap.is_null() && !data.is_null());
            let old = SelectObject(mem, bitmap);
            draw(
                mem,
                RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
            );
            GdiFlush();
            let pixels = std::slice::from_raw_parts(data.cast::<u8>(), (w * h * 4) as usize);
            assert_eq!(&pixels[..3], &[24, 14, 8]);
            let filename = std::path::Path::new("output/privacy-preview.jpg");
            std::fs::create_dir_all(filename.parent().unwrap()).unwrap();
            jpeg_encoder::Encoder::new_file(filename, 96)
                .unwrap()
                .encode(pixels, w as u16, h as u16, jpeg_encoder::ColorType::Bgra)
                .unwrap();
            SelectObject(mem, old);
            DeleteObject(bitmap);
            DeleteDC(mem);
        }
    }
}
