//! Local status only. The session-management capability is independent of this probe.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

fn packaged_app(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let Some((_, end)) = lower.rsplit_once("\\windowsapps\\openai.codex_") else {
        return false;
    };
    end.split_once('\\')
        .is_some_and(|(_, name)| name == "app\\chatgpt.exe")
}
fn image(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}
fn probe() -> Option<bool> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        let mut incomplete = false;
        let result = loop {
            if ok == 0 {
                break (GetLastError() == ERROR_NO_MORE_FILES && !incomplete).then_some(false);
            }
            let end = entry
                .szExeFile
                .iter()
                .position(|&v| v == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if name.eq_ignore_ascii_case("codex.exe") {
                break Some(true);
            }
            if name.eq_ignore_ascii_case("chatgpt.exe") {
                match image(entry.th32ProcessID) {
                    Some(path) if packaged_app(&path) => break Some(true),
                    None => incomplete = true,
                    _ => {}
                }
            }
            ok = Process32NextW(snap, &mut entry);
        };
        CloseHandle(snap);
        result
    }
}

fn read_small(path: PathBuf) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

mod route;
fn email(id: &str) -> Option<String> {
    // Display hint from the local account, never used for authorization.
    let payload = URL_SAFE_NO_PAD.decode(id.split('.').nth(1)?).ok()?;
    let value: Value = serde_json::from_slice(&payload).ok()?;
    let address = value["email"].as_str().or_else(|| {
        value
            .get("https://api.openai.com/profile")?
            .get("email")?
            .as_str()
    })?;
    (address.contains('@') && address.len() <= 254 && !address.chars().any(char::is_control))
        .then(|| address.to_owned())
}
pub fn library_account(home: &Path) -> Value {
    let Some(auth) = read_small(home.join("auth.json"))
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
    else {
        return Value::Null;
    };
    let (login, email) = identity(&auth);
    let Some(email) = email.filter(|_| login == "chatgpt") else {
        return Value::Null;
    };
    json!({"email":email,"id":auth.pointer("/tokens/account_id").and_then(Value::as_str).unwrap_or("")})
}
fn identity(auth: &Value) -> (&'static str, Option<String>) {
    let mode = auth["auth_mode"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    let id = auth
        .pointer("/tokens/id_token")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty());
    let api = matches!(mode.as_str(), "apikey" | "api_key")
        || (mode.is_empty()
            && auth["OPENAI_API_KEY"]
                .as_str()
                .is_some_and(|v| !v.trim().is_empty()));
    if matches!(
        mode.as_str(),
        "chatgpt" | "chatgptauthtokens" | "chatgpt_auth_tokens"
    ) || (mode.is_empty() && id.is_some())
    {
        let address = id.and_then(email).or_else(|| {
            auth.pointer("/tokens/access_token")?
                .as_str()
                .and_then(email)
        });
        return ("chatgpt", address);
    }
    if api {
        return ("api", None);
    }
    ("unknown", None)
}
fn local(home: &Path) -> (&'static str, Option<String>, &'static str) {
    let path = home.join("config.toml");
    let standard =
        std::env::var_os("USERPROFILE").is_some_and(|p| PathBuf::from(p).join(".codex") == home);
    let channel = match read_small(path.clone()) {
        Some(config) => route::detect(config.trim_start_matches('\u{feff}'), standard),
        None if !path.exists() => "official",
        None => "unknown",
    };
    let auth = read_small(home.join("auth.json"))
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(Value::Null);
    let (login, mail) = identity(&auth);
    // Older phones only understand the single login field.
    let kind = match (login, channel) {
        ("api", "official" | "ccOfficial" | "ccProxyOfficial") => "openai",
        ("api", "thirdParty" | "ccProxyCustom") => "custom",
        _ => login,
    };
    (kind, mail, channel)
}
pub fn running() -> Option<bool> {
    static CACHE: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().ok()?;
    if let Some((t, v)) = *cache
        && t.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let v = probe();
    *cache = Some((Instant::now(), v));
    v
}
pub fn status(detail: bool) -> Value {
    let active = running();
    let mut data = json!({"codexRunning":active});
    if detail && active == Some(true) {
        static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
        let Ok(mut cache) = CACHE.lock() else {
            return data;
        };
        if let Some((t, v)) = &*cache
            && t.elapsed() < Duration::from_secs(3)
        {
            return v.clone();
        }
        let home = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(|v| PathBuf::from(v).join(".codex")));
        let (mode, address, channel) = home
            .filter(|p| p.is_absolute())
            .map(|p| local(&p))
            .unwrap_or(("unknown", None, "unknown"));
        data["route"] = channel.into();
        data["login"] = mode.into();
        if let Some(address) = address {
            data["email"] = address.into()
        }
        *cache = Some((Instant::now(), data.clone()));
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_install() {
        assert!(packaged_app(
            r"C:\Program Files\WindowsApps\OpenAI.Codex_1_x64__test\app\ChatGPT.exe"
        ));
        assert!(!packaged_app(
            r"C:\Program Files\WindowsApps\OpenAI.ChatGPT_1\app\ChatGPT.exe"
        ));
        assert!(!packaged_app(r"C:\ChatGPT.exe"));
    }
    #[test]
    fn modes() {
        let payload = URL_SAFE_NO_PAD.encode(br#"{"email":"user@example.org"}"#);
        let mut auth = json!({"auth_mode":"chatgpt","OPENAI_API_KEY":"fixture","tokens":{"id_token":format!("h.{payload}.s")}});
        assert_eq!(
            identity(&auth),
            ("chatgpt", Some("user@example.org".into()))
        );
        auth["auth_mode"] = "apikey".into();
        assert_eq!(identity(&auth), ("api", None));
        assert_eq!(identity(&Value::Null), ("unknown", None));
        assert_eq!(
            identity(&json!({"tokens":{"id_token":"invalid"}})),
            ("chatgpt", None)
        );
    }
    #[test]
    fn login_precedes_route() {
        let profile = URL_SAFE_NO_PAD
            .encode(br#"{"https://api.openai.com/profile":{"email":"demo@example.org"}}"#);
        let login =
            json!({"auth_mode":"chatgpt","tokens":{"access_token":format!("h.{profile}.s")}});
        assert_eq!(
            identity(&login),
            ("chatgpt", Some("demo@example.org".into()))
        );
        assert_eq!(
            route::detect("openai_base_url='https://example.org/v1'", false),
            "thirdParty"
        );
    }
    #[test]
    #[ignore = "Explicit local smoke test. Never print the account."]
    fn live_login() {
        let result = status(true);
        assert!(result["codexRunning"] == true);
        assert!(
            result
                .as_object()
                .unwrap()
                .keys()
                .all(|k| matches!(k.as_str(), "email" | "login" | "codexRunning" | "route"))
        );
        println!(
            "Active login classification {} · route {} · email present {}",
            result["login"],
            result["route"],
            result["email"].is_string()
        );
    }
}
