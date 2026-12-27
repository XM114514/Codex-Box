//! Before interactive sign-in only an authenticated availability exchange is allowed.
//! The LocalService task has a separate scoped key. Never load the interactive Pair there.
use anyhow::{Context, Result, ensure};
use ring::hmac;
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, UdpSocket},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

static STATUS: LazyLock<Mutex<Value>> = LazyLock::new(|| Mutex::new(json!({})));
pub fn status() -> Value {
    STATUS.lock().unwrap().clone()
}
fn file() -> Option<PathBuf> {
    Some(crate::pairing::path()?.with_file_name("boot-v1.key"))
}
pub fn forget() {
    if let Some(f) = file() {
        let _ = fs::remove_file(f);
    }
    if installed() {
        *STATUS.lock().unwrap() =
            json!({"enabled":true,"error":"配对已变更。请关闭开机连接以移除旧任务，再按需开启"});
    }
}
fn installed() -> bool {
    !cfg!(test)
        && std::env::var_os("ProgramFiles").is_some_and(|p| {
            PathBuf::from(p)
                .join("CodexBox Boot/CodexBox.exe")
                .is_file()
        })
}
fn derive(token: &str) -> [u8; 32] {
    let root = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    hmac::sign(&root, b"CodexBox/boot/v1")
        .as_ref()
        .try_into()
        .unwrap()
}
fn answer(key: &hmac::Key, request: &[u8]) -> Option<Vec<u8>> {
    if request.len() != 49 || request[0] != 1 {
        return None;
    }
    hmac::verify(key, &request[..17], &request[17..]).ok()?;
    let mut reply = request[..17].to_vec();
    reply[0] = 2;
    reply.extend_from_slice(hmac::sign(key, &reply).as_ref());
    Some(reply)
}
pub fn serve() -> Result<()> {
    let path = PathBuf::from(std::env::args_os().nth(2).context("missing key")?);
    ensure!(path.is_absolute() && path.file_name() == Some(std::ffi::OsStr::new("boot-v1.key")));
    let load = || -> Result<_> {
        let m = fs::metadata(&path)?;
        ensure!(m.len() == 32);
        Ok(m.modified()?)
    };
    let initial = load()?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, &fs::read(&path)?);
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 48523))?;
    socket.set_read_timeout(Some(Duration::from_millis(900)))?;
    let mut buf = [0; 64];
    let mut nets = crate::adapters::adapters();
    let mut last = Instant::now();
    let mut count = 0;
    loop {
        if last.elapsed() >= Duration::from_secs(1) {
            if load().ok() != Some(initial) {
                return Ok(());
            }
            if nets.is_empty() || count == 0 {
                nets = crate::adapters::adapters();
            }
            count = 0;
            last = Instant::now();
        }
        if let Ok((n, std::net::SocketAddr::V4(addr))) = socket.recv_from(&mut buf) {
            if count >= 24 || !nets.iter().any(|nic| nic.contains(*addr.ip())) {
                continue;
            }
            count += 1;
            if let Some(reply) = answer(&key, &buf[..n]) {
                let _ = socket.send_to(&reply, addr);
            }
        }
    }
}
fn run(script: &str) -> Result<bool> {
    let ps = PathBuf::from(std::env::var_os("SystemRoot").context("Windows")?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let output = Command::new(ps)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("BOX_PROGRAM", std::env::current_exe()?)
        .env("BOX_FILE", file().context("account")?)
        .output()?;
    Ok(output.status.success())
}
// Both the executable and the inbound private-network rule are installed in the same
// explicit UAC transaction. The user path is only used as data, never as script text.
const MANAGE: &str = r#"
$ErrorActionPreference='Stop'
$install='ACTION' -eq 'on'
$cmd={
  $ErrorActionPreference='Stop'
  try{
    $name='CodexBox-PreLogin'
    $dir=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'CodexBox Boot'
    $dst=Join-Path $dir 'CodexBox.exe'
    if(Test-Path -LiteralPath $dir){
      if((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint){exit 3}
    }
    if(Get-ScheduledTask -TaskName $name -TaskPath '\' -ErrorAction SilentlyContinue){
      Stop-ScheduledTask -TaskName $name -TaskPath '\'
      Unregister-ScheduledTask -TaskName $name -TaskPath '\' -Confirm:$false
    }
    Get-NetFirewallRule -Name $name -EA SilentlyContinue | Remove-NetFirewallRule
    if($install){
      if(!(Test-Path -LiteralPath $dir)){New-Item -ItemType Directory -Path $dir | Out-Null}
      if(Test-Path -LiteralPath $dst){Remove-Item -LiteralPath $dst -Force}
      [IO.File]::Copy($src,$dst,$false)
      $act=New-ScheduledTaskAction -Execute $dst -Argument ('--boot-link '+[char]34+$file+[char]34)
      $who=New-ScheduledTaskPrincipal -UserId 'S-1-5-19' -LogonType ServiceAccount -RunLevel Limited
      $settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
      Register-ScheduledTask -TaskName $name -TaskPath '\' -Action $act -Principal $who -Trigger (New-ScheduledTaskTrigger -AtStartup) -Settings $settings | Out-Null
      New-NetFirewallRule -Name $name -DisplayName 'Codex Box pre-login status' -Program $dst -Direction Inbound -Protocol UDP -LocalPort 48523 -Action Allow -RemoteAddress LocalSubnet -Profile Private,Domain | Out-Null
    }elseif(Test-Path -LiteralPath $dst){Remove-Item -LiteralPath $dst -Force}
    exit 0
  }catch{exit 1}
}
function QuoteBoxPath([string]$value){
  if($value -match '[\r\n"]'){throw 'Invalid path'}
  return ("'"+$value.Replace("'","''")+"'")
}
$prefix='$src='+(QuoteBoxPath $env:BOX_PROGRAM)+';$file='+(QuoteBoxPath $env:BOX_FILE)+';$install=$'+$install+';'
$job=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList ('-NoProfile -NonInteractive -Command "'+$prefix+$cmd.ToString()+'"') -Verb RunAs -WindowStyle Hidden -Wait -PassThru
exit $job.ExitCode
"#;
fn configure(action: &str) -> Result<bool> {
    let path = file().context("no path")?;
    if action == "boot-off" {
        ensure!(run(&MANAGE.replace("ACTION", "off"))?);
        forget();
        return Ok(false);
    }
    if action == "read" && !path.is_file() {
        ensure!(!installed(), "reconfigure");
        return Ok(false);
    }
    let pair = crate::pairing::Pair::load(&crate::pairing::path().context("no profile")?)?;
    let key = derive(&pair.token);
    if action == "read" {
        // Writing the timestamp hands off to the desktop, even before WebView starts.
        ensure!(installed() && fs::read(&path)? == key);
        fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_modified(std::time::SystemTime::now())?;
        return Ok(true);
    }
    fs::write(&path, key)?;
    let ok = run(
        r#"& (Join-Path $env:SystemRoot 'System32\icacls.exe') $env:BOX_FILE /grant '*S-1-5-19:(R)' | Out-Null;exit $LASTEXITCODE"#,
    )? && run(&MANAGE.replace("ACTION", "on"))?;
    if !ok {
        let _ = fs::remove_file(path);
        anyhow::bail!("registration");
    }
    crate::settings::startup("auto-on");
    Ok(true)
}
pub fn setup(action: &str) {
    let mut s = STATUS.lock().unwrap();
    if s["busy"] == true {
        return;
    }
    s["busy"] = true.into();
    let op = action.to_string();
    std::thread::spawn(move || {
        let result = configure(&op);
        let mut s = STATUS.lock().unwrap();
        *s = match result {
            Ok(on) => json!({"enabled":on}),
            Err(_) => {
                json!({"enabled":op=="boot-off"||installed()||file().is_some_and(|f|f.exists()),"error":"请先配对手机并确认管理员提示，或重新配置开机连接"})
            }
        };
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_only() {
        let k = hmac::Key::new(hmac::HMAC_SHA256, &derive("fixture"));
        let mut packet = vec![1; 17];
        packet.extend_from_slice(hmac::sign(&k, &packet).as_ref());
        let reply = answer(&k, &packet).unwrap();
        assert_eq!(reply[0], 2);
        assert!(answer(&k, &reply).is_none());
        hmac::verify(&k, &reply[..17], &reply[17..]).unwrap();
        packet[3] ^= 1;
        assert!(answer(&k, &packet).is_none());
        assert!(answer(&k, b"control").is_none());
    }
}
