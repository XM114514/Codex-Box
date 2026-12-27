use serde_json::{Value, json};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::{LazyLock, Mutex},
};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

static START: LazyLock<Mutex<Value>> = LazyLock::new(|| Mutex::new(json!({"busy":false})));
static WOL: LazyLock<Mutex<Value>> = LazyLock::new(|| Mutex::new(json!({})));

fn shell(script: &str, argument: &str) -> Option<Value> {
    let out = Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("BOX_VALUE", argument)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).ok())
        .flatten()
}
pub fn startup(action: &str) {
    let mut state = START.lock().unwrap();
    if state["busy"] == true {
        return;
    }
    state["busy"] = true.into();
    let op = match action {
        "auto-on" => "on",
        "auto-off" => "off",
        _ => "read",
    };
    std::thread::spawn(move || {
        let result=std::env::current_exe().ok().and_then(|path|{
            let script=r#"
$ErrorActionPreference='Stop'
$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$cmd='"'+$env:BOX_VALUE+'" --tray'
switch('ACTION'){
'on' {New-ItemProperty -LiteralPath $key -Name CodexBox -Value $cmd -PropertyType String -Force | Out-Null}
'off' {Remove-ItemProperty -LiteralPath $key -Name CodexBox -ErrorAction Stop}
}
$v=(Get-ItemProperty -LiteralPath $key).CodexBox
@{enabled=($v -eq $cmd);other=([bool]$v -and $v -ne $cmd)}|ConvertTo-Json -Compress
"#.replace("ACTION",op);
            shell(&script,path.to_str()?)
        });
        let mut v = result.unwrap_or_else(|| json!({"error":true}));
        v["busy"] = false.into();
        *START.lock().unwrap() = v;
    });
}
pub fn wake(ip: std::net::Ipv4Addr) {
    let mut state = WOL.lock().unwrap();
    if state["busy"] == true {
        return;
    }
    *state = json!({"ip":ip,"busy":true});
    std::thread::spawn(move || {
        let mut v=shell(r#"
$ErrorActionPreference='Stop'
$idx=(Get-NetIPAddress -IPAddress $env:BOX_VALUE -AddressFamily IPv4 | Select-Object -First 1).InterfaceIndex
$nic=Get-NetAdapter -InterfaceIndex $idx
$p=$nic | Get-NetAdapterPowerManagement -ErrorAction SilentlyContinue
$props=$nic | Get-NetAdapterAdvancedProperty -AllProperties -ErrorAction SilentlyContinue
function Check-DriverFlag($pattern){
 $x=$props | Where-Object {$_.RegistryKeyword -match $pattern} | Select-Object -First 1
 if($x){return ([string]$x.RegistryValue[0] -eq '1')}
}
$magic=Check-DriverFlag '^\*?WakeOnMagicPacket$'
if("$($p.WakeOnMagicPacket)" -in 'Enabled','Disabled'){$magic=("$($p.WakeOnMagicPacket)" -eq 'Enabled')}
$devices=& powercfg.exe /devicequery wake_armed
$armed=if($LASTEXITCODE -eq 0){$devices -contains $nic.InterfaceDescription}
@{ethernet=($nic.HardwareInterface -and $nic.MediaType -eq '802.3' -and $nic.Status -eq 'Up');magic=$magic;shutdown=(Check-DriverFlag '^(ShutdownWakeOnLan|S5WakeOnLan|WakeOnLanFromPowerOff|ShutdownWol)$');armed=$armed;mac=$nic.MacAddress.Replace('-',':')} | ConvertTo-Json -Compress
"#,&ip.to_string()).unwrap_or_else(||json!({"error":true}));
        v["ip"] = ip.to_string().into();
        *WOL.lock().unwrap() = v;
    });
}
fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("CodexBox/keep-awake"))
}
static READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AGENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn agent(enable: bool) {
    AGENT.store(enable && can_read(), std::sync::atomic::Ordering::Release);
}
pub fn can_send() -> bool {
    can_read() && AGENT.load(std::sync::atomic::Ordering::Acquire)
}
pub fn reading(enabled: bool) {
    if !enabled {
        agent(false);
    }
    READ.store(enabled, std::sync::atomic::Ordering::Release);
}
pub fn can_read() -> bool {
    READ.load(std::sync::atomic::Ordering::Acquire)
}
pub struct Power {
    on: bool,
    failed: bool,
}
impl Power {
    pub fn load() -> Self {
        let mut p = Self {
            on: false,
            failed: false,
        };
        if file().is_some_and(|f| f.is_file()) {
            p.set(true)
        }
        p
    }
    pub fn set(&mut self, on: bool) {
        let old = self.on;
        self.failed = true;
        let Some(f) = file() else { return };
        if !apply(on) {
            return;
        }
        let write = if on {
            fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&f, b"1"))
        } else if f.exists() {
            fs::remove_file(&f)
        } else {
            Ok(())
        };
        if write.is_err() {
            apply(old);
            return;
        }
        self.on = on;
        self.failed = false;
    }
    pub fn snapshot(&self) -> Value {
        json!({"boot":crate::boot::status(),"agent":can_send(),"reading":can_read(),"awake":self.on,"failed":self.failed,"startup":*START.lock().unwrap(),"wake":*WOL.lock().unwrap()})
    }
}
fn apply(on: bool) -> bool {
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | if on { ES_SYSTEM_REQUIRED } else { 0 }) != 0 }
}
impl Drop for Power {
    fn drop(&mut self) {
        if self.on {
            apply(false);
        }
    }
}
