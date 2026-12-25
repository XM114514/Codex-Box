//! Private repository updates. GitHub CLI owns authentication; credentials never enter IPC.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::process::CommandExt,
    process::Command,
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
    label: String,
    asset: Option<Release>,
}
static STATUS: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
pub static RESTART: AtomicBool = AtomicBool::new(false);
pub fn snapshot() -> Value {
    let s = STATUS.lock().unwrap();
    json!({"busy":s.busy,"label":s.label,"available":s.asset.is_some()})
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
fn gh(path: &str, binary: bool) -> Result<Vec<u8>> {
    let mut cmd = Command::new("gh.exe");
    cmd.creation_flags(0x08000000)
        .env("GH_PROMPT_DISABLED", "1")
        .args(["api", "--hostname", "github.com", path]);
    if binary {
        cmd.args(["-H", "Accept: application/octet-stream"]);
    }
    let out = cmd.output().context("请安装 GitHub CLI 并登录")?;
    ensure!(out.status.success(), "更新检查失败，请检查网络和 gh 登录");
    Ok(out.stdout)
}
fn install(r: &Release) -> Result<()> {
    let data = gh(&format!("{REPO}/assets/{}", r.id), true)?;
    ensure!(
        data.len() as u64 == r.size
            && data.starts_with(b"MZ")
            && format!("{:x}", Sha256::digest(&data)) == r.digest,
        "更新校验失败"
    );
    let old = std::env::current_exe()?;
    let id = rand::random::<u64>();
    let next = old.with_extension(format!("{id}.new"));
    let backup = old.with_extension(format!("{id}.bak"));
    use std::io::Write;
    let mut f = fs::File::create_new(&next)?;
    f.write_all(&data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&old, &backup).context("无法替换，请检查目录写权限")?;
    if let Err(e) = fs::rename(next, &old) {
        fs::rename(&backup, &old)?;
        return Err(e.into());
    }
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
            gh(&format!("{REPO}/latest"), false)
                .and_then(|bytes| parse(&serde_json::from_slice(&bytes)?))
        };
        let mut s = STATUS.lock().unwrap();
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
