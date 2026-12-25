//! On-demand primary monitor stream. No files, hooks, clipboard or background capture.
use anyhow::bail;
use anyhow::{Result, ensure};
use jpeg_encoder::{ColorType, Encoder};
use serde_json::Value;
use std::ptr::null_mut;
use std::time::Duration;
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
#[cfg(not(test))]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

fn dimensions(w: i32, h: i32, max_width: u32) -> Result<(i32, i32)> {
    ensure!(w > 0 && h > 0, "No monitor");
    let scale = (max_width.clamp(320, 3840) as f64 / w as f64)
        .min((max_width.clamp(320, 3840) as f64 * 9.0 / 16.0) / h as f64)
        .min(1.0);
    Ok((
        ((w as f64 * scale).round() as i32).max(1),
        ((h as f64 * scale).round() as i32).max(1),
    ))
}
#[cfg(not(test))]
unsafe fn paint_cursor(dc: HDC, w: i32, h: i32, sw: i32, sh: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let mut icon = ICONINFO::default();
        if GetCursorInfo(&mut ci) == 0
            || ci.flags & CURSOR_SHOWING == 0
            || GetIconInfo(ci.hCursor, &mut icon) == 0
        {
            return;
        }
        let mut bitmap = BITMAP::default();
        let color = !icon.hbmColor.is_null();
        if GetObjectW(
            if color { icon.hbmColor } else { icon.hbmMask },
            size_of::<BITMAP>() as i32,
            (&mut bitmap as *mut BITMAP).cast(),
        ) != 0
        {
            let x = (ci.ptScreenPos.x - icon.xHotspot as i32) * w / sw;
            let y = (ci.ptScreenPos.y - icon.yHotspot as i32) * h / sh;
            DrawIconEx(
                dc,
                x,
                y,
                ci.hCursor,
                (bitmap.bmWidth * w / sw).max(1),
                (bitmap.bmHeight * h / sh / if color { 1 } else { 2 }).max(1),
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
        if color {
            DeleteObject(icon.hbmColor);
        }
        if !icon.hbmMask.is_null() {
            DeleteObject(icon.hbmMask);
        }
    }
}
fn jpeg(data: &[u8], w: i32, h: i32) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(160_000);
    Encoder::new(&mut out, 74).encode(data, w as u16, h as u16, ColorType::Bgra)?;
    // Keep high-detail 4K frames within the Android transport limit.
    if out.len() > 4194304 {
        out.clear();
        Encoder::new(&mut out, 42).encode(data, w as u16, h as u16, ColorType::Bgra)?;
    }
    ensure!((4..=4194304).contains(&out.len()), "Frame too large");
    Ok(out)
}

#[cfg(not(test))]
fn capture(limit: u32) -> Result<RawFrame> {
    // GDI handles must stay on their creating thread. Copy the pixels before releasing them.
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let screen = GetDC(null_mut());
        ensure!(!screen.is_null(), "No screen DC");
        let result = copy_frame(screen, sw, sh, limit);
        ReleaseDC(null_mut(), screen);
        result
    }
}

// Keep the caller's source DC alive throughout the copy. Neither the test nor
// production code stores screen data after the corresponding JPEG is delivered.
type RawFrame = (Vec<u8>, i32, i32);
fn copy_frame(screen: HDC, sw: i32, sh: i32, limit: u32) -> Result<RawFrame> {
    unsafe {
        let (w, h) = dimensions(sw, sh, limit)?;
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
        let mem = CreateCompatibleDC(screen);
        let mut pixels = null_mut();
        let bmp = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        let rgb = if !mem.is_null() && !bmp.is_null() && !pixels.is_null() {
            let old = SelectObject(mem, bmp);
            let ok = !old.is_null()
                && (if w == sw && h == sh {
                    BitBlt(mem, 0, 0, w, h, screen, 0, 0, SRCCOPY | CAPTUREBLT)
                } else {
                    SetStretchBltMode(mem, COLORONCOLOR);
                    StretchBlt(mem, 0, 0, w, h, screen, 0, 0, sw, sh, SRCCOPY | CAPTUREBLT)
                }) != 0
                && GdiFlush() != 0;
            #[cfg(not(test))]
            if ok {
                paint_cursor(mem, w, h, sw, sh);
                GdiFlush();
            }
            let bytes = ok.then(|| {
                std::slice::from_raw_parts(pixels.cast::<u8>(), (w * h * 4) as usize).to_vec()
            });
            if !old.is_null() {
                SelectObject(mem, old);
            }
            bytes
        } else {
            None
        };
        if !mem.is_null() {
            DeleteDC(mem);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        let Some(data) = rgb else {
            bail!("Screen unavailable")
        };
        Ok((data, w, h))
    }
}
#[cfg(test)]
fn capture(limit: u32) -> Result<RawFrame> {
    // Tests always render to private memory, even for the 1080p throughput test.
    unsafe {
        let (w, h) = if limit >= 1920 {
            (1920, 1080)
        } else {
            (640, 360)
        };
        let dc = CreateCompatibleDC(null_mut());
        ensure!(!dc.is_null(), "Could not create test DC");
        let surface = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(dc, surface);
        let painted = !surface.is_null()
            && !old.is_null()
            && PatBlt(dc, 0, 0, w, h, WHITENESS) != 0
            && PatBlt(dc, 0, 0, w / 2, h, BLACKNESS) != 0;
        let result = if painted {
            copy_frame(dc, w, h, limit).map(|(mut pixels, width, height)| {
                if width == 1920 {
                    // One repeatable color pattern, initialized once outside the timed loop.
                    static CARD: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
                    let card = CARD.get_or_init(|| {
                        let mut data = vec![0u8; 1920 * 1080 * 4];
                        for (i, p) in data.chunks_exact_mut(4).enumerate() {
                            let x = i % 1920;
                            let y = i / 1920;
                            p.copy_from_slice(&[
                                (x / 3) as u8,
                                (y / 4) as u8,
                                ((x ^ y) / 5) as u8,
                                255,
                            ]);
                        }
                        data
                    });
                    pixels.copy_from_slice(card);
                }
                (pixels, width, height)
            })
        } else {
            Err(anyhow::anyhow!("Test card failed"))
        };
        if !old.is_null() {
            SelectObject(dc, old);
        }
        if !surface.is_null() {
            DeleteObject(surface);
        }
        DeleteDC(dc);
        result
    }
}

// GDI stays on one thread. Only the owned pixels cross to the bounded encoder pipeline.
pub struct Frames {
    request: mpsc::Sender<oneshot::Sender<Result<RawFrame>>>,
}
impl Frames {
    pub fn start(limit: u32) -> Result<Self> {
        let (request, mut rx) = mpsc::channel::<oneshot::Sender<Result<RawFrame>>>(1);
        std::thread::Builder::new()
            .name("Box capture".into())
            .spawn(move || {
                while let Some(reply) = rx.blocking_recv() {
                    if !reply.is_closed() {
                        let _ = reply.send(capture(limit));
                    }
                }
            })?;
        Ok(Self { request })
    }
    pub async fn next(&self) -> Result<Vec<u8>> {
        let (tx, rx) = oneshot::channel();
        self.request
            .send(tx)
            .await
            .map_err(|_| anyhow::anyhow!("No capture worker"))?;
        let (data, w, h) = timeout(Duration::from_secs(4), rx).await???;
        tokio::task::spawn_blocking(move || jpeg(&data, w, h)).await?
    }
}

fn mouse(flags: u32, x: i32, y: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                dwFlags: flags,
                mouseData: data as u32,
                ..Default::default()
            },
        },
    }
}
fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn position(m: &Value) -> Option<INPUT> {
    fn axis(f: f64) -> Option<i32> {
        (0.0..=1.0)
            .contains(&f)
            .then(|| (65535.0 * f).round() as i32)
    }
    Some(mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
        axis(m["x"].as_f64()?)?,
        axis(m["y"].as_f64()?)?,
        0,
    ))
}
fn vk(name: &str) -> Option<u16> {
    Some(match name {
        "Ctrl" => VK_CONTROL,
        "Shift" => VK_SHIFT,
        "Alt" => VK_MENU,
        "Win" => VK_LWIN,
        "Esc" => VK_ESCAPE,
        "Tab" => VK_TAB,
        "Space" => VK_SPACE,
        "Enter" => VK_RETURN,
        "Backspace" => VK_BACK,
        "Del" | "Delete" => VK_DELETE,
        "Left" => VK_LEFT,
        "Up" => VK_UP,
        "Right" => VK_RIGHT,
        "Down" => VK_DOWN,
        "Home" => VK_HOME,
        "End" => VK_END,
        "PageUp" => VK_PRIOR,
        "PageDown" => VK_NEXT,
        "A" | "C" | "D" | "E" | "F" | "R" | "S" | "V" | "Z" => name.as_bytes()[0] as u16,
        _ if name.starts_with('F') => {
            let n = name[1..].parse::<u16>().ok()?;
            if !(1..=12).contains(&n) {
                return None;
            }
            VK_F1 + n - 1
        }
        _ => return None,
    })
}
fn chord(m: &Value) -> Option<Vec<INPUT>> {
    let parts = m["keys"]
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()?;
    if !matches!(
        parts.as_slice(),
        ["Win", "D" | "E" | "Tab"]
            | ["Alt", "Tab"]
            | ["Ctrl", "C" | "V" | "S" | "F" | "Z" | "A" | "R"]
            | ["Ctrl", "Shift", "Esc"]
            | [_]
    ) {
        return None;
    }
    let keys = parts.iter().map(|n| vk(n)).collect::<Option<Vec<_>>>()?;
    let mut out = Vec::new();
    for &k in &keys {
        out.push(key(
            k,
            0,
            if (VK_PRIOR..=VK_DELETE).contains(&k) {
                KEYEVENTF_EXTENDEDKEY
            } else {
                0
            },
        ))
    }
    for &k in keys.iter().rev() {
        out.push(key(
            k,
            0,
            KEYEVENTF_KEYUP
                | if (VK_PRIOR..=VK_DELETE).contains(&k) {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    0
                },
        ))
    }
    Some(out)
}

#[derive(Default)]
pub struct RemoteInput {
    seq: u64,
    held: bool,
}
impl RemoteInput {
    fn parse(&mut self, m: &Value) -> Option<Vec<INPUT>> {
        let seq = m["seq"].as_u64()?;
        if seq <= self.seq {
            return None;
        }
        let mut v = vec![];
        match m["type"].as_str()? {
            "move" => v.push(position(m)?),
            "button" => {
                v.push(position(m)?);
                let (down, up) = match m["button"].as_str()? {
                    "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
                    "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                    _ => return None,
                };
                match m["action"].as_str()? {
                    "click" if !self.held => {
                        v.push(mouse(down, 0, 0, 0));
                        v.push(mouse(up, 0, 0, 0));
                    }
                    "down" if !self.held && down == MOUSEEVENTF_LEFTDOWN => {
                        self.held = true;
                        v.push(mouse(down, 0, 0, 0));
                    }
                    "up" if self.held && up == MOUSEEVENTF_LEFTUP => {
                        self.held = false;
                        v.push(mouse(up, 0, 0, 0));
                    }
                    _ => return None,
                }
            }
            "releaseAll" => {
                if self.held {
                    self.held = false;
                    v.push(mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0));
                }
            }
            "wheel" => v.push(mouse(
                MOUSEEVENTF_WHEEL,
                0,
                0,
                m["steps"].as_i64()?.clamp(-12, 12) as i32 * 120,
            )),
            "chord" => v = chord(m)?,
            "text" => {
                let text = m["text"].as_str()?;
                if text.encode_utf16().count() > 4096 {
                    return None;
                }
                for c in text.encode_utf16().filter(|c| *c != 0) {
                    v.push(key(0, c, KEYEVENTF_UNICODE));
                    v.push(key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
            }
            _ => return None,
        }
        self.seq = seq;
        Some(v)
    }
    pub fn apply(&mut self, m: &Value) -> Result<()> {
        if let Some(events) = self.parse(m)
            && !events.is_empty()
        {
            #[cfg(not(test))]
            unsafe {
                ensure!(
                    SendInput(
                        events.len() as u32,
                        events.as_ptr(),
                        size_of::<INPUT>() as i32
                    ) == events.len() as u32,
                    "Input refused"
                );
            }
        }
        Ok(())
    }
}
impl Drop for RemoteInput {
    fn drop(&mut self) {
        #[cfg(not(test))]
        if self.held {
            unsafe {
                SendInput(
                    1,
                    &mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0),
                    size_of::<INPUT>() as i32,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn decode_input_without_injecting() {
        let mut input = RemoteInput::default();
        let mv = json!({"type":"move","seq":1,"x":0.25,"y":1});
        let e = input.parse(&mv).unwrap();
        assert_eq!(unsafe { e[0].Anonymous.mi.dx }, 16384);
        assert!(input.parse(&mv).is_none());
        assert!(
            input
                .parse(&json!({"type":"move","seq":2,"x":2.0,"y":0}))
                .is_none()
        );
        for (i, action) in ["click", "down", "up"].iter().enumerate() {
            let events = input
                .parse(
                    &json!({"seq":3+i,"type":"button","button":"left","action":action,"x":0,"y":1}),
                )
                .unwrap();
            assert_eq!(events.len(), if i == 0 { 3 } else { 2 });
        }
        assert_eq!(
            input
                .parse(&json!({"seq":6,"type":"wheel","steps":-1}))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            input
                .parse(&json!({"seq":7,"type":"text","text":"你😀"}))
                .unwrap()
                .len(),
            6
        );
        assert_eq!(
            input
                .parse(&json!({"seq":8,"type":"chord","keys":["Win","D"]}))
                .unwrap()
                .len(),
            4
        );
        assert!(
            input
                .parse(&json!({"seq":9,"type":"chord","keys":["Win","R"]}))
                .is_none()
        );
        assert!(input.parse(&json!({"seq":10,"type":"exec"})).is_none());
    }
    #[test]
    fn offscreen_gdi_to_jpeg() {
        let (pixels, w, h) = capture(320).unwrap();
        let data = jpeg(&pixels, w, h).unwrap();
        assert_eq!(&data[..2], &[0xff, 0xd8]);
        let at = data.windows(2).position(|b| b == [0xff, 0xc0]).unwrap();
        assert_eq!(&data[at + 5..at + 9], &[0, 180, 1, 64]);
    }
    #[test]
    fn keeps_aspect_ratio() {
        assert_eq!(dimensions(3840, 2160, 1920).unwrap(), (1920, 1080));
        assert_eq!(dimensions(1080, 1920, 1920).unwrap(), (608, 1080));
        assert!(dimensions(0, 500, 1920).is_err());
    }
}
