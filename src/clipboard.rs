//! Bidirectional text and inbound images. State belongs to a single authorized desktop stream. No history.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};

const LIMIT: usize = 8192;
// The tray thread pumps messages. Subscribe to notifications only while the
// paired device has an active clipboard session. Never put contents in the event.
use std::sync::atomic::{AtomicU32, Ordering};
static NOTIFICATIONS: AtomicU32 = AtomicU32::new(0);
pub fn notification() {
    NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
}
pub struct Listener(HWND);
impl Listener {
    pub fn new() -> Self {
        unsafe {
            let w = CreateWindowExW(
                0,
                windows_sys::w!("STATIC"),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            if !w.is_null() {
                AddClipboardFormatListener(w);
            }
            Self(w)
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                RemoveClipboardFormatListener(self.0);
                DestroyWindow(self.0);
            }
        }
    }
}
const TEXT: u32 = 13; // CF_UNICODETEXT
fn valid(text: &str) -> bool {
    !text.is_empty() && text.len() <= LIMIT && !text.contains('\0')
}
trait Board {
    fn revision(&self) -> u32;
    fn read(&self) -> Result<Option<String>, ()>;
    fn write(&self, value: &str) -> Result<u32, ()>;
    fn image(&self, dib: &[u8]) -> Result<u32, ()>;
}

struct System;
struct Open(HWND);
impl Open {
    fn acquire(write: bool) -> Result<Self, ()> {
        unsafe {
            // EmptyClipboard requires an owner. Use a message-only window on this thread.
            let owner = if write {
                let w = CreateWindowExW(
                    0,
                    windows_sys::w!("STATIC"),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    null_mut(),
                    null_mut(),
                    std::ptr::null(),
                );
                if w.is_null() {
                    return Err(());
                }
                w
            } else {
                null_mut()
            };
            if OpenClipboard(owner) == 0 {
                if !owner.is_null() {
                    DestroyWindow(owner);
                }
                return Err(());
            }
            Ok(Self(owner))
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
            if !self.0.is_null() {
                DestroyWindow(self.0);
            }
        }
    }
}
impl Board for System {
    fn revision(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }
    fn read(&self) -> Result<Option<String>, ()> {
        let _guard = Open::acquire(false)?;
        unsafe {
            // Password managers can opt out of clipboard history / cloud sync.
            for (index, name) in [
                windows_sys::w!("ExcludeClipboardContentFromMonitorProcessing"),
                windows_sys::w!("CanIncludeInClipboardHistory"),
                windows_sys::w!("CanUploadToCloudClipboard"),
            ]
            .into_iter()
            .enumerate()
            {
                let format = RegisterClipboardFormatW(name);
                if format != 0 && IsClipboardFormatAvailable(format) != 0 {
                    if index == 0 {
                        return Ok(None);
                    }
                    let handle = GetClipboardData(format);
                    if handle.is_null() || GlobalSize(handle) < 4 {
                        return Ok(None);
                    }
                    let flag = GlobalLock(handle) as *const u32;
                    if flag.is_null() {
                        return Ok(None);
                    }
                    let allowed = flag.read_unaligned() == 1;
                    GlobalUnlock(handle);
                    if !allowed {
                        return Ok(None);
                    }
                }
            }
            if IsClipboardFormatAvailable(TEXT) == 0 {
                return Ok(None);
            }
            let mem = GetClipboardData(TEXT);
            if mem.is_null() {
                return Err(());
            }
            let words = (GlobalSize(mem) / 2).min(LIMIT + 1);
            if words == 0 {
                return Ok(None);
            }
            let p = GlobalLock(mem) as *const u16;
            if p.is_null() {
                return Err(());
            }
            let buf = std::slice::from_raw_parts(p, words);
            let text = buf
                .iter()
                .position(|&c| c == 0)
                .and_then(|i| String::from_utf16(&buf[..i]).ok());
            GlobalUnlock(mem);
            Ok(text.filter(|s| valid(s)))
        }
    }
    fn write(&self, value: &str) -> Result<u32, ()> {
        let bytes: Vec<u8> = value
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        self.publish(TEXT, &bytes)
    }
    fn image(&self, dib: &[u8]) -> Result<u32, ()> {
        self.publish(8, dib)
    }
}
impl System {
    fn publish(&self, kind: u32, bytes: &[u8]) -> Result<u32, ()> {
        let _guard = Open::acquire(true)?;
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if mem.is_null() {
                return Err(());
            }
            let p = GlobalLock(mem) as *mut u8;
            if p.is_null() {
                GlobalFree(mem);
                return Err(());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(mem);
            if EmptyClipboard() == 0 || SetClipboardData(kind, mem).is_null() {
                GlobalFree(mem);
                return Err(());
            }
            Ok(self.revision())
        }
    }
}

// Phone sends deflated, bottom-up 24-bit BGR rows with DWORD alignment.
// Build the header here, never accept a client-provided clipboard structure.
const PIXELS: u64 = 4_194_304;
const PACKED: usize = 14 * 1024 * 1024;
#[derive(Default)]
struct Photo {
    tag: u64,
    part: u64,
    data: Vec<u8>,
    done: bool,
}
impl Photo {
    fn dib(&self, w: u64, h: u64) -> Option<Vec<u8>> {
        use std::io::Read;
        if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > PIXELS {
            return None;
        }
        let len = ((w * 3 + 3) & !3) * h;
        let mut out = vec![0; 40 + len as usize];
        for (i, v) in [40, w as u32, h as u32, (24 << 16) | 1, 0, len as u32]
            .into_iter()
            .enumerate()
        {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut z = flate2::read::ZlibDecoder::new(self.data.as_slice());
        z.read_exact(&mut out[40..]).ok()?;
        (z.read(&mut [0]).ok()? == 0).then_some(out)
    }
    fn chunk(&mut self, p: &Value, board: &impl Board) -> Option<Result<Option<u32>, ()>> {
        let tag = p["image"].as_u64()?;
        let part = p["part"].as_u64()?;
        if tag == 0 {
            return None;
        }
        if tag != self.tag && part == 0 {
            *self = Self {
                tag,
                ..Default::default()
            };
        }
        if self.tag != tag || part > self.part {
            return None;
        }
        if part < self.part {
            return Some(Ok(None));
        }
        if self.done {
            return None;
        }
        let raw = p["bytes"].as_str()?;
        if raw.is_empty() || raw.len() > 13000 {
            return None;
        }
        let data = STANDARD.decode(raw).ok()?;
        let prior = self.data.len();
        if prior + data.len() > PACKED {
            return None;
        }
        self.data.extend(data);
        if p["last"] != true {
            self.part += 1;
            return Some(Ok(None));
        }
        let dib = self.dib(p["w"].as_u64()?, p["h"].as_u64()?)?;
        match board.image(&dib) {
            Ok(v) => {
                self.data = vec![];
                self.done = true;
                self.part += 1;
                Some(Ok(Some(v)))
            }
            Err(()) => {
                self.data.truncate(prior);
                Some(Err(()))
            }
        }
    }
}
#[derive(Default)]
pub struct Bridge {
    id: String,
    seen: u32,
    events: u32,
    delivered: u32,
    pending: Option<(u32, String)>,
    active: bool,
    photo: Photo,
}
impl Bridge {
    pub fn begin(&mut self) {
        if !self.active {
            self.events = NOTIFICATIONS.load(Ordering::Relaxed);
            self.seen = System.revision();
            self.active = true;
        }
    }
    pub fn exchange(&mut self, params: &Value) -> Value {
        self.process(params, &System)
    }
    fn process(&mut self, params: &Value, board: &impl Board) -> Value {
        if self.id.is_empty() || params["session"].as_str() != Some(&self.id) {
            self.photo = Photo::default();
            self.id = format!("{:016x}", rand::random::<u64>());
            if !self.active {
                self.events = NOTIFICATIONS.load(Ordering::Relaxed);
                self.seen = board.revision();
                self.active = true;
            }
            return json!({"session":self.id});
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|(delivery, _)| params["received"] == *delivery)
        {
            self.pending = None;
        }
        if params.get("image").is_some() {
            self.pending = None;
            match self.photo.chunk(params, board) {
                Some(Ok(seq)) => {
                    if let Some(v) = seq {
                        self.seen = v;
                    }
                    return json!({"session":self.id,"ack":self.photo.part});
                }
                Some(Err(())) => return json!({"session":self.id,"busy":true}),
                None => {
                    self.photo = Photo::default();
                    return json!({"session":self.id,"invalid":true});
                }
            }
        }
        if let Some(payload) = params["put"].as_str() {
            self.photo = Photo::default();
            let text = (payload.len() <= LIMIT.div_ceil(3) * 4)
                .then(|| STANDARD.decode(payload).ok())
                .flatten()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .filter(|s| valid(s));
            let Some(text) = text else {
                return json!({"session":self.id,"invalid":true});
            };
            match board.write(&text) {
                Ok(revision) => {
                    self.pending = None;
                    self.seen = revision;
                    self.events = NOTIFICATIONS.load(Ordering::Relaxed);
                }
                Err(()) => return json!({"session":self.id,"busy":true}),
            }
        }
        let now = board.revision();
        let events = NOTIFICATIONS.load(Ordering::Relaxed);
        if (now != 0 && now != self.seen) || events != self.events || params["pull"] == true {
            let Ok(value) = board.read() else {
                return json!({"session":self.id,"busy":true});
            };
            self.events = events;
            // Delayed rendering can increment the sequence while GetClipboardData runs.
            let after = board.revision();
            if now != self.seen || now != after || params["pull"] == true || now == 0 {
                self.seen = now;
                self.pending = None;
                if let Some(text) = value {
                    let encoded = STANDARD.encode(text);
                    if params["confirm"] != true {
                        return json!({"session":self.id,"text":encoded});
                    }
                    self.delivered = self.delivered.wrapping_add(1).max(1);
                    self.pending = Some((self.delivered, encoded));
                }
            }
        }
        if let Some((delivery, text)) = &self.pending {
            return json!({"session":self.id,"text":text,"delivery":delivery});
        }
        json!({"session":self.id})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    #[derive(Default)]
    struct Fake {
        seq: Cell<u32>,
        text: RefCell<String>,
        busy: Cell<bool>,
    }
    impl Board for Fake {
        fn revision(&self) -> u32 {
            self.seq.get()
        }
        fn read(&self) -> Result<Option<String>, ()> {
            Ok(Some(self.text.borrow().clone()))
        }
        fn image(&self, dib: &[u8]) -> Result<u32, ()> {
            assert_eq!(&dib[..4], &40u32.to_le_bytes());
            assert_eq!(&dib[40..], &[0, 0, 255, 0]);
            self.write("red")
        }
        fn write(&self, value: &str) -> Result<u32, ()> {
            if self.busy.get() {
                return Err(());
            }
            self.text.replace(value.into());
            self.seq.set(self.revision() + 1);
            Ok(self.revision())
        }
    }
    #[test]
    fn image_chunk_retry_and_limits() {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(&[0, 0, 255, 0]).unwrap();
        let raw = z.finish().unwrap();
        let b = Fake::default();
        let mut c = Bridge::default();
        let mut p = c.process(&json!({}), &b);
        p["image"] = 1.into();
        p["part"] = 0.into();
        p["bytes"] = STANDARD.encode(&raw[..3]).into();
        for _ in 0..2 {
            assert_eq!(c.process(&p, &b)["ack"], 1);
        }
        p["bytes"] = STANDARD.encode(&raw[3..]).into();
        p["part"] = 1.into();
        p["last"] = true.into();
        p["w"] = 1.into();
        p["h"] = 1.into();
        b.busy.set(true);
        assert_eq!(c.process(&p, &b)["busy"], true);
        b.busy.set(false);
        for _ in 0..2 {
            assert_eq!(c.process(&p, &b)["ack"], 2);
        }
        assert_eq!(b.revision(), 1);
        p["image"] = 2.into();
        p["part"] = 0.into();
        p["w"] = 9000.into();
        assert_eq!(c.process(&p, &b)["invalid"], true);
        assert_eq!(b.revision(), 1);
    }
    #[test]
    fn baseline_bidirectional_no_echo_or_replay() {
        let b = Fake::default();
        let mut c = Bridge::default();
        b.write("before").unwrap();
        let token = c.process(&json!({}), &b);
        assert!(token.get("text").is_none());
        assert_eq!(c.process(&token, &b), token);
        b.write("复制🫧").unwrap();
        assert_eq!(c.process(&token, &b)["text"], STANDARD.encode("复制🫧"));
        assert_eq!(c.process(&token, &b), token);
        let mut push = token.clone();
        push["put"] = STANDARD.encode("from phone").into();
        b.busy.set(true);
        assert_eq!(c.process(&push, &b)["busy"], true);
        b.busy.set(false);
        assert_eq!(c.process(&push, &b), token);
        assert_eq!(b.text.borrow().as_str(), "from phone");
        assert_eq!(c.process(&token, &b), token);
        b.write("after reconnect").unwrap();
        assert_ne!(Bridge::default().process(&push, &b), token);
        assert_eq!(b.text.borrow().as_str(), "after reconnect");
    }
    #[test]
    fn resend_until_applied_and_replace_stale() {
        let b = Fake::default();
        let mut c = Bridge::default();
        let mut p = c.process(&json!({}), &b);
        p["confirm"] = true.into();
        b.write("A").unwrap();
        let a = c.process(&p, &b);
        assert_eq!(a["text"], "QQ==");
        assert_eq!(c.process(&p, &b), a);
        b.write("B").unwrap();
        p["received"] = a["delivery"].clone();
        let newer = c.process(&p, &b);
        assert_eq!(newer["text"], "Qg==");
        p["received"] = newer["delivery"].clone();
        assert!(c.process(&p, &b)["text"].is_null());
    }
    #[test]
    fn rejects_non_text_and_oversize_before_write() {
        let b = Fake::default();
        let mut c = Bridge::default();
        let mut request = c.process(&json!({}), &b);
        for bytes in [vec![], vec![1, 0, 2], vec![255], vec![65; LIMIT + 1]] {
            request["put"] = STANDARD.encode(bytes).into();
            assert_eq!(c.process(&request, &b)["invalid"], true);
        }
        assert_eq!(b.revision(), 0);
    }
}
