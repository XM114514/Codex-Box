//! Text only. State belongs to a single authorized desktop stream. No history.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};

const LIMIT: usize = 8192;
const TEXT: u32 = 13; // CF_UNICODETEXT
fn valid(text: &str) -> bool {
    !text.is_empty() && text.len() <= LIMIT && !text.contains('\0')
}
trait Board {
    fn revision(&self) -> u32;
    fn read(&self) -> Result<Option<String>, ()>;
    fn write(&self, value: &str) -> Result<u32, ()>;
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
            for name in [
                windows_sys::w!("ExcludeClipboardContentFromMonitorProcessing"),
                windows_sys::w!("CanIncludeInClipboardHistory"),
                windows_sys::w!("CanUploadToCloudClipboard"),
            ] {
                let format = RegisterClipboardFormatW(name);
                if format != 0 && IsClipboardFormatAvailable(format) != 0 {
                    return Ok(None);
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
        let _guard = Open::acquire(true)?;
        let utf: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, utf.len() * 2);
            if mem.is_null() {
                return Err(());
            }
            let p = GlobalLock(mem) as *mut u16;
            if p.is_null() {
                GlobalFree(mem);
                return Err(());
            }
            std::ptr::copy_nonoverlapping(utf.as_ptr(), p, utf.len());
            GlobalUnlock(mem);
            if EmptyClipboard() == 0 || SetClipboardData(TEXT, mem).is_null() {
                GlobalFree(mem);
                return Err(());
            }
            Ok(self.revision())
        }
    }
}

#[derive(Default)]
pub struct Bridge {
    id: String,
    seen: u32,
}
impl Bridge {
    pub fn exchange(&mut self, params: &Value) -> Value {
        self.process(params, &System)
    }
    fn process(&mut self, params: &Value, board: &impl Board) -> Value {
        if self.id.is_empty() || params["session"].as_str() != Some(&self.id) {
            self.id = format!("{:016x}", rand::random::<u64>());
            self.seen = board.revision();
            return json!({"session":self.id});
        }
        if let Some(payload) = params["put"].as_str() {
            let text = (payload.len() <= LIMIT.div_ceil(3) * 4)
                .then(|| STANDARD.decode(payload).ok())
                .flatten()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .filter(|s| valid(s));
            let Some(text) = text else {
                return json!({"session":self.id,"invalid":true});
            };
            match board.write(&text) {
                Ok(revision) => self.seen = revision,
                Err(()) => return json!({"session":self.id,"busy":true}),
            }
        }
        let now = board.revision();
        if now != 0
            && now != self.seen
            && let Ok(value) = board.read()
        {
            self.seen = now;
            if let Some(text) = value {
                return json!({"session":self.id,"text":STANDARD.encode(text)});
            }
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
