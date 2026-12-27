//! v1 is status only. A new explicit control grant is needed to install the v2 task.
//! The LocalService task has a separate scoped key. Never load the interactive Pair there.
mod console;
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
    Some(crate::pairing::path()?.with_file_name("boot-v2.key"))
}
pub fn forget() {
    if let Some(f) = file() {
        let _ = fs::remove_file(f.with_file_name("boot-v1.key"));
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
    hmac::sign(&root, b"CodexBox/boot/v2")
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
    if path.is_absolute() && path.file_name() == Some(std::ffi::OsStr::new("boot-v2.key")) {
        return tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(console::serve(path));
    }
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
// No password is supplied to the installer. Let the owner set it in the vendor UI.
const INSTALLER: &str = r#"
$ErrorActionPreference='Stop'
if (Get-Service tvnserver -ErrorAction SilentlyContinue) {exit 1}
$hash='1E62D0C6A61EA0CBE8427C1ED4A926E84C53B0DA85BF97056BD2261A88AC8BF8'
$msi=Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()+'.msi')
try{
  try{
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 25 -Uri 'https://www.tightvnc.com/download/2.8.91/tightvnc-2.8.91-gpl-setup-64bit.msi' -OutFile $msi
  }catch{
    Add-Type -AssemblyName System.Windows.Forms
    $pick=New-Object Windows.Forms.OpenFileDialog
    $pick.Title='Select TightVNC 2.8.91 x64 installer'
    $pick.Filter='TightVNC (*.msi)|*.msi'
    if($pick.ShowDialog() -ne 'OK'){exit 1}
    Copy-Item -LiteralPath $pick.FileName -Destination $msi -Force
  }
  $guard=[IO.File]::Open($msi,'Open','Read','Read')
  if((Get-FileHash -InputStream $guard -Algorithm SHA256).Hash -ne $hash){exit 2}
  $argsList=@('/i',([char]34+$msi+[char]34),'ADDLOCAL=Server','SERVER_REGISTER_AS_SERVICE=1','SERVER_ADD_FIREWALL_EXCEPTION=0','VIEWER_ADD_FIREWALL_EXCEPTION=0','SET_ALLOWLOOPBACK=1','VALUE_OF_ALLOWLOOPBACK=1','SET_LOOPBACKONLY=1','VALUE_OF_LOOPBACKONLY=1','SET_ACCEPTHTTPCONNECTIONS=1','VALUE_OF_ACCEPTHTTPCONNECTIONS=0','SET_USEVNCAUTHENTICATION=1','VALUE_OF_USEVNCAUTHENTICATION=1')
  $job=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\msiexec.exe') -ArgumentList $argsList -Wait -PassThru
  exit $job.ExitCode
}finally{
  if($guard){$guard.Dispose()}
  if(Test-Path -LiteralPath $msi){Remove-Item -LiteralPath $msi -Force}
}
"#;
const CHECK_SERVER: &str = r#"
$ErrorActionPreference='Stop'
$s=Get-Service -Name tvnserver
if($s.Status -ne 'Running' -or $s.StartType -ne 'Automatic'){exit 1}
$cfg=Get-Item -LiteralPath 'HKLM:\SOFTWARE\TightVNC\Server'
if($cfg.GetValue('LoopbackOnly',0) -ne 1 -or $cfg.GetValue('AllowLoopback',0) -ne 1 -or
   $cfg.GetValue('UseVncAuthentication',0) -ne 1 -or $cfg.GetValue('AcceptHttpConnections',1) -ne 0){exit 2}
$ports=@(Get-NetTCPConnection -State Listen -LocalPort 5900)
if(!$ports.Count -or '127.0.0.1' -notin @($ports.LocalAddress)){exit 3}
foreach($p in $ports){
  if($p.LocalAddress -notin @('127.0.0.1','::1') -or (Get-Process -Id $p.OwningProcess).ProcessName -ne 'tvnserver'){exit 4}
}
exit 0
"#;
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
    foreach($rule in @($name,"$name-TLS","$name-Phone","$name-PhoneTLS")){
      Get-NetFirewallRule -Name $rule -EA SilentlyContinue | Remove-NetFirewallRule
    }
    if($install){
      if(!(Test-Path -LiteralPath $dir)){New-Item -ItemType Directory -Path $dir | Out-Null}
      if(Test-Path -LiteralPath $dst){Remove-Item -LiteralPath $dst -Force}
      [IO.File]::Copy($src,$dst,$false)
      $act=New-ScheduledTaskAction -Execute $dst -Argument ('--boot-link '+[char]34+$file+[char]34)
      $who=New-ScheduledTaskPrincipal -UserId 'S-1-5-19' -LogonType ServiceAccount -RunLevel Limited
      $settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
      Register-ScheduledTask -TaskName $name -TaskPath '\' -Action $act -Principal $who -Trigger (New-ScheduledTaskTrigger -AtStartup) -Settings $settings | Out-Null
      $rules=@{Program=$dst;Direction='Inbound';Action='Allow';Profile=@('Private','Domain');RemoteAddress='LocalSubnet'}
      New-NetFirewallRule @rules -Name $name -DisplayName 'Codex Box sign-in discovery' -Protocol UDP -LocalPort 48523 | Out-Null
      New-NetFirewallRule @rules -Name ($name+'-TLS') -DisplayName 'Codex Box sign-in TLS' -Protocol TCP -LocalPort 48524 | Out-Null
      if($phone){
        $rules.Profile='Public'; $rules.RemoteAddress=$phone
        New-NetFirewallRule @rules -Name ($name+'-Phone') -DisplayName 'Codex Box sign-in discovery (phone)' -Protocol UDP -LocalPort 48523 | Out-Null
        New-NetFirewallRule @rules -Name ($name+'-PhoneTLS') -DisplayName 'Codex Box sign-in TLS (phone)' -Protocol TCP -LocalPort 48524 | Out-Null
      }
    }elseif(Test-Path -LiteralPath $dst){Remove-Item -LiteralPath $dst -Force}
    exit 0
  }catch{exit 1}
}
function QuoteBoxPath([string]$value){
  if($value -match '[\r\n"]'){throw 'Invalid path'}
  return ("'"+$value.Replace("'","''")+"'")
}
$prefix='$src='+(QuoteBoxPath $env:BOX_PROGRAM)+';$file='+(QuoteBoxPath $env:BOX_FILE)+';$install=$'+$install+';$phone=''PHONE'';'
$payload=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($prefix+$cmd.ToString()))
$job=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand',$payload) -Verb RunAs -WindowStyle Hidden -Wait -PassThru
exit $job.ExitCode
"#;
fn configure(action: &str) -> Result<bool> {
    let path = file().context("no path")?;
    if action == "boot-off" {
        forget();
        ensure!(run(&MANAGE.replace("ACTION", "off"))?);
        forget();
        return Ok(false);
    }
    if action == "read" && !path.is_file() {
        let old = path.with_file_name("boot-v1.key");
        if old.is_file() {
            fs::OpenOptions::new()
                .write(true)
                .open(old)?
                .set_modified(std::time::SystemTime::now())?;
        }
        ensure!(!installed(), "reconfigure");
        return Ok(false);
    }
    let pair = crate::pairing::Pair::load(&crate::pairing::path().context("no profile")?)?;
    ensure!(pair.control, "control");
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
    ensure!(matches!(action, "boot-on" | "boot-phone"));
    ensure!(run(CHECK_SERVER)?, "server");
    let phone = if action == "boot-phone" {
        ensure!(pair.phone.is_private());
        pair.phone.to_string()
    } else {
        String::new()
    };
    fs::write(&path, key)?;
    let ok = run(
        r#"& (Join-Path $env:SystemRoot 'System32\icacls.exe') $env:BOX_FILE /grant '*S-1-5-19:(R)' | Out-Null;exit $LASTEXITCODE"#,
    )? && run(&MANAGE.replace("ACTION", "on").replace("PHONE", &phone))?;
    if !ok {
        let _ = fs::remove_file(path);
        anyhow::bail!("registration");
    }
    let approved = crate::pairing::path().and_then(|f| crate::pairing::Pair::load(&f).ok());
    if !approved.is_some_and(|p| p.token == pair.token && p.control)
        || fs::read(&path).ok().as_deref() != Some(&key[..])
    {
        forget();
        anyhow::bail!("control");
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
        if op == "boot-install" {
            let ok = run(INSTALLER).unwrap_or(false);
            let mut s = STATUS.lock().unwrap();
            s["busy"] = false.into();
            s["error"] = if ok {
                "向导已结束。请检查回环限制和访问密码，再检测并启用"
            } else {
                "未安装。请检查网络或选择厂商 2.8.91 x64 原版 MSI"
            }
            .into();
            return;
        }
        let result = configure(&op);
        let mut s = STATUS.lock().unwrap();
        *s = match result {
            Ok(on) => json!({"enabled":on}),
            Err(e) => {
                let msg = match e.to_string().as_str() {
                    "control" => "请先给已配对的手机开启「允许控制」",
                    "server" => "请检查 TightVNC 服务、5900 端口、仅回环、密码认证及 HTTP 设置",
                    "reconfigure" => "旧版或已失效，请关闭开机连接后重新配置",
                    _ => "请确认手机已配对、管理员授权成功，或关闭后重新配置",
                };
                json!({"enabled":op=="boot-off"||installed()||file().is_some_and(|f|f.exists()),"error":msg})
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
