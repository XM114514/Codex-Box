//! Routing hints are independent of account identity. Never send endpoints or provider IDs.
use super::{image, read_small};
use serde_json::Value;
use std::{
    ffi::{CString, c_char, c_int, c_void},
    net::IpAddr,
    path::Path,
    ptr,
};
use windows_sys::Win32::NetworkManagement::IpHelper::*;

#[derive(Default, Clone, Copy)]
struct Switch {
    official: Option<bool>,
    proxy: Option<u16>,
}

// Windows 10+ supplies SQLite. Open read-only, never read provider secrets or request logs.
#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        n: c_int,
        out: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        value: *const c_char,
        len: c_int,
        free: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, col: c_int) -> c_int;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
}
fn cc_switch(dir: &Path) -> Option<Switch> {
    let settings: Value = serde_json::from_str(&read_small(dir.join("settings.json"))?).ok()?;
    let selected = CString::new(settings["currentProviderCodex"].as_str()?).ok()?;
    let path = dir.join("cc-switch.db");
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let file = CString::new(path.to_str()?).ok()?;
    let sql =
        c"SELECT CASE WHEN p.category='official' THEN 1 WHEN p.category IS NULL THEN -1 ELSE 0 END,
        CASE WHEN c.enabled=1 OR c.live_takeover_active=1 THEN c.listen_port ELSE 0 END
        FROM providers p LEFT JOIN proxy_config c ON c.app_type=p.app_type
        WHERE p.app_type='codex' AND p.id=?1 AND p.is_current=1 LIMIT 1";
    let mut db = ptr::null_mut();
    let mut stmt = ptr::null_mut();
    let mut result = None;
    // selected is alive through finalize (SQLITE_STATIC). Errors, locks and older schemas fail closed.
    unsafe {
        if sqlite3_open_v2(file.as_ptr(), &mut db, 1, ptr::null()) == 0
            && sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, ptr::null_mut()) == 0
            && sqlite3_bind_text(stmt, 1, selected.as_ptr(), -1, None) == 0
            && sqlite3_step(stmt) == 100
        {
            let official = match sqlite3_column_int(stmt, 0) {
                1 => Some(true),
                0 => Some(false),
                _ => None,
            };
            let proxy = u16::try_from(sqlite3_column_int(stmt, 1))
                .ok()
                .filter(|p| *p > 0);
            result = Some(Switch { official, proxy });
        }
        if !stmt.is_null() {
            sqlite3_finalize(stmt);
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
    }
    result
}

#[derive(PartialEq, Debug)]
enum Listener {
    Cc,
    Magpie,
    Other,
    Missing,
    Unknown,
}
fn owner(pid: u32) -> Listener {
    let path = image(pid).unwrap_or_default().to_ascii_lowercase();
    match path.rsplit('\\').next() {
        Some("cc-switch.exe" | "ccswitch.exe") => Listener::Cc,
        Some("magpie.exe" | "magpie-gateway.exe") => Listener::Magpie,
        _ => Listener::Other,
    }
}
// Only inspect the exact configured loopback endpoint in the OS listener table.
// Never connect to a gateway, send a prompt, probe a port, or read request content.
fn listener(host: &str, port: u16) -> Listener {
    let mut failed = false;
    for family in [2u32, 23u32] {
        if host != "localhost" && (family == 2) == host.contains(':') {
            continue;
        }
        let mut buf = vec![0u32; 16384];
        let mut bytes = (buf.len() * 4) as u32;
        unsafe {
            if GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut bytes,
                0,
                family,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            ) != 0
            {
                failed = true;
                continue;
            }
            let count = buf[0] as usize;
            let data = &buf[1..];
            if family == 2 && count <= size_of_val(data) / size_of::<MIB_TCPROW_OWNER_PID>() {
                let rows =
                    std::slice::from_raw_parts(data.as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), count);
                for row in rows {
                    let ip = std::net::Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
                    if u16::from_be(row.dwLocalPort as u16) == port
                        && (ip.is_unspecified()
                            || (host == "localhost" && ip.is_loopback())
                            || ip.to_string() == host)
                    {
                        return owner(row.dwOwningPid);
                    }
                }
            } else if family == 23
                && count <= size_of_val(data) / size_of::<MIB_TCP6ROW_OWNER_PID>()
            {
                let rows = std::slice::from_raw_parts(
                    data.as_ptr().cast::<MIB_TCP6ROW_OWNER_PID>(),
                    count,
                );
                for row in rows {
                    let ip = std::net::Ipv6Addr::from(row.ucLocalAddr);
                    if u16::from_be(row.dwLocalPort as u16) == port
                        && (ip.is_unspecified() || ip.is_loopback())
                    {
                        return owner(row.dwOwningPid);
                    }
                }
            }
        }
    }
    if failed {
        Listener::Unknown
    } else {
        Listener::Missing
    }
}

pub(super) fn detect(config: &str, standard: bool) -> &'static str {
    let cc = if standard {
        std::env::var_os("USERPROFILE")
            .and_then(|p| cc_switch(&Path::new(&p).join(".cc-switch")))
            .unwrap_or_default()
    } else {
        Switch::default()
    };
    classify(config, cc, listener)
}
fn classify(config: &str, cc: Switch, probe: impl Fn(&str, u16) -> Listener) -> &'static str {
    let Ok(c) = toml::from_str::<toml::Table>(config) else {
        return "unknown";
    };
    let profile = c
        .get("profile")
        .and_then(|v| v.as_str())
        .and_then(|k| c.get("profiles")?.get(k));
    let setting = |key: &str| {
        profile
            .and_then(|p| p.get(key))
            .or_else(|| c.get(key))
            .and_then(|v| v.as_str())
    };
    let name = setting("model_provider").unwrap_or("openai");
    let provider = c.get("model_providers").and_then(|p| p.get(name));
    let endpoint = provider
        .and_then(|p| p.get("base_url"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| setting("openai_base_url"));
    let Some(endpoint) = endpoint else {
        if let Some(port) = cc.proxy
            && probe("localhost", port) == Listener::Cc
        {
            return "ccUnconfirmed";
        }
        if name.eq_ignore_ascii_case("openai") {
            return "official";
        }
        if name.eq_ignore_ascii_case("custom") && cc.official == Some(true) && cc.proxy.is_none() {
            return "ccOfficial";
        }
        return "unknown";
    };
    let Ok(url) = tauri::Url::parse(endpoint.trim()) else {
        return "unknown";
    };
    let Some(host) = url.host_str() else {
        return "unknown";
    };
    let host = host.trim_matches(['[', ']']);
    if !matches!(url.scheme(), "http" | "https") {
        return "unknown";
    }
    if matches!(host, "api.openai.com" | "chatgpt.com" | "chat.openai.com")
        && url.scheme() == "https"
    {
        return "official";
    }
    if host != "localhost" && !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return "thirdParty";
    }
    let Some(port) = url.port_or_known_default() else {
        return "unknown";
    };
    match probe(host, port) {
        Listener::Cc if cc.proxy == Some(port) => match cc.official {
            Some(true) => "ccProxyOfficial",
            Some(false) => "ccProxyCustom",
            None => "ccProxy",
        },
        Listener::Cc => "ccProxy",
        Listener::Magpie => "magpie",
        Listener::Other => "local",
        Listener::Missing => "offline",
        Listener::Unknown => "unknown",
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_provider_and_login() {
        let direct = Switch {
            official: Some(true),
            proxy: None,
        };
        let custom = "model_provider='custom'\n[model_providers.custom]\n";
        let skip = |_: &str, _| panic!("no listener needed");
        assert_eq!(classify("", Switch::default(), skip), "official");
        assert_eq!(classify(custom, Switch::default(), skip), "unknown");
        assert_eq!(classify(custom, direct, skip), "ccOfficial");
        assert_eq!(
            classify(
                &format!("{custom}base_url='https://relay.example/v1'"),
                direct,
                skip
            ),
            "thirdParty"
        );
        assert_eq!(
            classify("openai_base_url='https://api.openai.com/v1'", direct, skip),
            "official"
        );
    }
    #[test]
    fn local_gateway() {
        let config = "profile='work'\n[profiles.work]\nmodel_provider='magpie'\n[model_providers.magpie]\nbase_url='http://127.0.0.1:17777/v1'";
        let relay = Switch {
            official: Some(false),
            proxy: Some(17777),
        };
        assert_eq!(classify(config, relay, |_, _| Listener::Magpie), "magpie");
        assert_eq!(
            classify(config, relay, |_, _| Listener::Cc),
            "ccProxyCustom"
        );
        assert_eq!(
            classify(
                config,
                Switch {
                    official: Some(true),
                    ..relay
                },
                |_, _| Listener::Cc
            ),
            "ccProxyOfficial"
        );
        assert_eq!(classify(config, relay, |_, _| Listener::Missing), "offline");
        assert_eq!(classify(config, relay, |_, _| Listener::Other), "local");
    }

    #[test]
    fn observe_local_listener() {
        let local = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = local.local_addr().unwrap().port();
        let cfg = format!("openai_base_url='http://127.0.0.1:{port}/v1'");
        assert_eq!(detect(&cfg, false), "local");
        drop(local);
        assert_eq!(detect(&cfg, false), "offline");
    }
}
