//! Direct WinHTTP transfer. Bearer credentials are only sent to the API origin.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs,
    ptr::{null, null_mut},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
const REPO: &str = "repos/XM114514/Codex-Box/releases";
#[derive(Clone)]
struct Release {
    version: String,
    id: u64,
    digest: String,
    size: u64,
}
#[derive(Default)]
struct State {
    busy: bool,
    progress: Option<u64>,
    label: String,
    asset: Option<Release>,
}
static STATUS: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
pub static RESTART: AtomicBool = AtomicBool::new(false);
pub fn snapshot() -> Value {
    let s = STATUS.lock().unwrap();
    json!({"busy":s.busy,"progress":s.progress,"configured":token_file().is_some_and(|p|p.exists()),"label":s.label,"available":s.asset.is_some()})
}
fn version(s: &str) -> Option<[u32; 3]> {
    s.split('.')
        .map(|v| v.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}
fn parse(m: &Value) -> Result<Option<Release>> {
    let v = m["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .context("版本格式无效")?;
    ensure!(
        m["draft"] == false && m["prerelease"] == false,
        "仅支持正式版"
    );
    if version(v).context("版本无效")? <= version(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(None);
    }
    let a = m["assets"]
        .as_array()
        .and_then(|arr| arr.iter().find(|a| a["name"] == "CodexBox.exe"))
        .context("缺少 Windows 安装包")?;
    let hash = a["digest"]
        .as_str()
        .and_then(|v| v.strip_prefix("sha256:"))
        .context("缺少摘要")?;
    let size = a["size"].as_u64().context("缺少大小")?;
    ensure!(
        hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && size > 0
            && size < 128 * 1024 * 1024,
        "更新元数据无效"
    );
    Ok(Some(Release {
        version: v.into(),
        digest: hash.into(),
        size,
        id: a["id"].as_u64().context("无法获取更新文件")?,
    }))
}
use windows_sys::Win32::Networking::WinHttp::*;
fn token_file() -> Option<std::path::PathBuf> {
    Some(crate::pairing::path()?.with_file_name("github.dat"))
}
pub fn save_token(value: &str) -> Result<()> {
    ensure!(
        value.len() <= 256
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    );
    let file = token_file().context("本机存储不可用")?;
    if value.is_empty() {
        if file.exists() {
            fs::remove_file(file)?;
        }
        return Ok(());
    }
    let data = crate::pairing::protect(value.as_bytes(), true)?;
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(file, data)?;
    Ok(())
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(h: *mut c_void) -> Result<Handle> {
    ensure!(!h.is_null(), "网络连接不可用");
    Ok(Handle(h))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const WEB: &str = "https://github.com/XM114514/Codex-Box/releases/";
fn latest_public() -> Result<Release> {
    let mut tag = String::new();
    let raw = transfer(
        &format!("{WEB}latest/download/SHA256SUMS.txt"),
        None,
        &mut tag,
    )?;
    version(&tag).context("未找到版本")?;
    let hash = std::str::from_utf8(&raw)?
        .lines()
        .find_map(|s| s.strip_suffix("  CodexBox.exe"))
        .context("缺少摘要")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|x| x.is_ascii_hexdigit()),
        "摘要无效"
    );
    Ok(Release {
        version: tag,
        id: 0,
        digest: hash.to_string(),
        size: 0,
    })
}
fn latest() -> Result<Option<Release>> {
    if token_file().is_some_and(|p| p.is_file()) {
        let meta = transfer(
            &format!("https://api.github.com/{REPO}/latest"),
            None,
            &mut String::new(),
        )?;
        return parse(&serde_json::from_slice(&meta)?);
    }
    let r = latest_public()?;
    Ok((version(&r.version) > version(env!("CARGO_PKG_VERSION"))).then_some(r))
}
fn transfer(path: &str, mut size: Option<u64>, tag: &mut String) -> Result<Vec<u8>> {
    let secret = token_file()
        .and_then(|f| fs::read(f).ok())
        .and_then(|v| crate::pairing::protect(&v, false).ok())
        .and_then(|v| String::from_utf8(v).ok());
    let mut url = tauri::Url::parse(path)?;
    unsafe {
        let agent = handle(WinHttpOpen(
            wide("CodexBox-Windows").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(agent.0, 6000, 7000, 12000, 22000);
        for _ in 0..5 {
            let host = url.host_str().context("地址无效")?;
            ensure!(
                url.scheme() == "https"
                    && url.port().is_none()
                    && (host == "api.github.com"
                        || host == "github.com"
                        || host.ends_with(".githubusercontent.com")),
                "下载地址无效"
            );
            let conn = handle(WinHttpConnect(agent.0, wide(host).as_ptr(), 443, 0))?;
            let path = url
                .as_str()
                .strip_prefix(&format!("https://{host}"))
                .context("下载地址无效")?;
            let req = handle(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let disable = WINHTTP_DISABLE_REDIRECTS;
            ensure!(
                WinHttpSetOption(
                    req.0,
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    (&disable as *const u32).cast(),
                    4
                ) != 0,
                "重定向设置失败"
            );
            let mut headers = if host != "api.github.com" {
                "Accept: */*\r\n"
            } else if size.is_some() {
                "Accept: application/octet-stream\r\n"
            } else {
                "Accept: application/vnd.github+json\r\n"
            }
            .to_owned();
            if host == "api.github.com"
                && let Some(key) = &secret
            {
                headers.push_str(&format!("Authorization: Bearer {key}\r\n"));
            }
            ensure!(
                WinHttpSendRequest(req.0, wide(&headers).as_ptr(), u32::MAX, null(), 0, 0, 0) != 0
                    && WinHttpReceiveResponse(req.0, null_mut()) != 0,
                "无法连接 GitHub"
            );
            let mut code = 0u32;
            ensure!(
                WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&mut code as *mut u32).cast(),
                    &mut 4,
                    null_mut()
                ) != 0,
                "未收到更新信息"
            );
            if matches!(code, 301 | 302 | 303 | 307 | 308) {
                let mut buf = [0u16; 8192];
                let mut len = 16384;
                ensure!(
                    WinHttpQueryHeaders(
                        req.0,
                        WINHTTP_QUERY_LOCATION,
                        null(),
                        buf.as_mut_ptr().cast(),
                        &mut len,
                        null_mut()
                    ) != 0,
                    "无法获取下载地址"
                );
                url = url.join(&String::from_utf16_lossy(&buf[..len as usize / 2]))?;
                if let Some(v) = url
                    .as_str()
                    .strip_prefix(WEB)
                    .and_then(|s| s.strip_prefix("download/v"))
                    .and_then(|s| s.strip_suffix("/SHA256SUMS.txt"))
                {
                    *tag = v.to_string();
                }
                continue;
            }
            ensure!(code == 200, "GitHub 请求失败（{code}），请检查网络或令牌");
            if size == Some(0) {
                let mut length = 0u32;
                ensure!(
                    WinHttpQueryHeaders(
                        req.0,
                        WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                        null(),
                        (&mut length as *mut u32).cast(),
                        &mut 4,
                        null_mut()
                    ) != 0
                        && (1..128 * 1024 * 1024).contains(&length),
                    "下载大小无效"
                );
                size = Some(length as u64);
            }
            let mut data = Vec::with_capacity(size.unwrap_or(8192) as usize);
            let mut block = [0u8; 65536];
            loop {
                let mut n = 0;
                ensure!(
                    WinHttpReadData(req.0, block.as_mut_ptr().cast(), 65536, &mut n) != 0,
                    "下载已中断"
                );
                if n == 0 {
                    break;
                }
                ensure!(
                    data.len() + n as usize <= size.unwrap_or(2097152) as usize,
                    "更新文件过大"
                );
                data.extend_from_slice(&block[..n as usize]);
                if let Some(size) = size {
                    let mut s = STATUS.lock().unwrap();
                    let percent = data.len() as u64 * 100 / size;
                    if s.progress != Some(percent) {
                        s.progress = Some(percent);
                        s.label = format!("下载中 · {percent}%");
                    }
                }
            }
            ensure!(size.is_none_or(|x| x == data.len() as u64), "下载不完整");
            return Ok(data);
        }
    }
    anyhow::bail!("重定向次数过多")
}
static RETIRED: Mutex<Option<u64>> = Mutex::new(None);
pub fn restart() -> Result<()> {
    if let Some(id) = *RETIRED.lock().unwrap() {
        std::process::Command::new(std::env::current_exe()?)
            .arg("--updated")
            .arg(id.to_string())
            .spawn()?;
    }
    Ok(())
}
pub fn cleanup() {
    if std::env::args().nth(1).as_deref() != Some("--updated") {
        return;
    }
    if let (Some(id), Ok(exe)) = (
        std::env::args().nth(2).and_then(|v| v.parse::<u64>().ok()),
        std::env::current_exe(),
    ) {
        thread::spawn(move || {
            let path = exe.with_extension(format!("{id}.retired.tmp"));
            for _ in 0..100 {
                if !path.exists() || fs::remove_file(&path).is_ok() {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(150));
            }
        });
    }
}
fn download(r: &Release) -> Result<Vec<u8>> {
    let path = if r.id == 0 {
        format!("{WEB}download/v{}/CodexBox.exe", r.version)
    } else {
        format!("https://api.github.com/{REPO}/assets/{}", r.id)
    };
    let data = transfer(&path, Some(r.size), &mut String::new())?;
    ensure!(
        (r.size == 0 || data.len() as u64 == r.size)
            && data.starts_with(b"MZ")
            && format!("{:x}", Sha256::digest(&data)) == r.digest,
        "更新校验失败"
    );
    Ok(data)
}
fn install(r: &Release) -> Result<()> {
    let data = download(r)?;
    let old = std::env::current_exe()?;
    let id = rand::random::<u64>();
    let next = old.with_extension(format!("{id}.new"));
    let retired = old.with_extension(format!("{id}.retired.tmp"));
    use std::io::Write;
    let mut f = fs::File::create_new(&next)?;
    f.write_all(&data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&old, &retired).context("无法替换，请检查目录写权限")?;
    if let Err(e) = fs::rename(next, &old) {
        fs::rename(&retired, &old)?;
        return Err(e.into());
    }
    *RETIRED.lock().unwrap() = Some(id);
    RESTART.store(true, Ordering::SeqCst);
    crate::tray::quit_for_update();
    Ok(())
}
pub fn auto_check() {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if last.is_some_and(|t| t.elapsed().as_secs() < 60) {
        return;
    }
    *last = Some(std::time::Instant::now());
    start(false);
}
pub fn start(install_now: bool) {
    let mut s = STATUS.lock().unwrap();
    if s.busy {
        return;
    }
    let target = if install_now { s.asset.clone() } else { None };
    s.progress = target.as_ref().map(|_| 0);
    s.busy = true;
    s.label = if target.is_some() {
        "下载并校验中…"
    } else {
        "检查更新中…"
    }
    .into();
    thread::spawn(move || {
        let result = if let Some(r) = target {
            install(&r).map(|_| None)
        } else {
            latest()
        };
        let mut s = STATUS.lock().unwrap();
        s.progress = None;
        s.busy = false;
        match result {
            Ok(r) => {
                s.label = r
                    .as_ref()
                    .map(|v| format!("更新到 {}", v.version))
                    .unwrap_or_else(|| "已是最新版本".into());
                s.asset = r;
            }
            Err(e) => {
                s.label = format!("{e}");
                s.asset = None;
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore]
    fn public_download() {
        let r = latest_public().unwrap();
        download(&r).unwrap();
    }
    #[test]
    fn release_only() {
        let mut m = json!({"draft":false,"prerelease":false,"tag_name":"v99.10.0","assets":[{"name":"CodexBox.exe","id":42,"size":5,"digest":format!("sha256:{}","a".repeat(64))}]});
        assert_eq!(parse(&m).unwrap().unwrap().id, 42);
        m["assets"][0]["digest"] = Value::Null;
        assert!(parse(&m).is_err());
        m["tag_name"] = "v0.1.0".into();
        assert!(parse(&m).unwrap().is_none());
        assert!(version("1.10.0") > version("1.9.0"));
        m["draft"] = true.into();
        assert!(parse(&m).is_err());
    }
}
