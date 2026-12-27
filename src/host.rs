use crate::privacy::Shield;
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::{os::windows::process::CommandExt, process::Command, sync::OnceLock, thread};

static INFO: OnceLock<Value> = OnceLock::new();
pub fn inventory() -> Value {
    INFO.get_or_init(||{
        let output=Command::new("powershell.exe").creation_flags(0x08000000)
          .args(["-NoProfile","-NonInteractive","-Command",r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
$o=Get-CimInstance Win32_OperatingSystem
$c=Get-CimInstance Win32_ComputerSystem
@{os="$($o.Caption) $($o.Version)"; model="$($c.Manufacturer) $($c.Model)"; cpu=(Get-CimInstance Win32_Processor|Select-Object -First 1).Name; gpu=((Get-CimInstance Win32_VideoController).Name -join ' / ');ram=([math]::Round($c.TotalPhysicalMemory/1GB,1).ToString()+' GB')}|ConvertTo-Json -Compress"#]).output();
        output.ok().and_then(|o|serde_json::from_slice(&o.stdout).ok()).unwrap_or_else(||json!({"os":"Windows"}))
    }).clone()
}
pub fn warmup() {
    thread::spawn(|| {
        inventory();
    });
}
pub fn info() -> Value {
    INFO.get()
        .cloned()
        .unwrap_or_else(|| json!({"os":"Windows"}))
}

pub fn action(shield: &mut Option<Shield>, name: &str, display_allowed: bool) -> Result<Value> {
    if matches!(name, "displayOff" | "privacyScreen") {
        ensure!(display_allowed, "请先进入电脑控制，或更新控制端后单独操作");
        if let Some(current) = shield.as_mut()
            && current.mode == name
            && current.running()
        {
            return Ok(json!({"accepted":true,"displayMode":name}));
        }
    }
    if matches!(name, "displayOff" | "privacyScreen" | "normal" | "shutdown")
        && let Some(mut old) = shield.take()
        && old.running()
    {
        ensure!(old.restore(), "已请求恢复，显示器未确认。请检查屏幕电源");
    }
    match name {
        "displayOff" | "privacyScreen" => *shield = Some(Shield::open(name == "displayOff")?),
        "normal" => {}
        "lock" => {
            ensure!(
                unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } != 0,
                "锁定失败"
            );
        }
        "shutdown" => {
            *shield = None;
            let bin = std::path::PathBuf::from(
                std::env::var_os("SystemRoot").ok_or(anyhow::anyhow!("Windows"))?,
            )
            .join("System32/shutdown.exe");
            ensure!(
                Command::new(bin)
                    .args(["/s", "/t", "0"])
                    .creation_flags(0x08000000)
                    .status()?
                    .success(),
                "关机失败"
            );
        }
        _ => bail!("操作不可用"),
    }
    Ok(json!({"accepted":true,"displayMode":name}))
}

pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "Windows PC".into())
}

// One fixed, signed installation only. No path, URI, argument or script from the phone.
pub fn launch_uu() -> bool {
    let Some(dir) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let ps = std::path::PathBuf::from(dir).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    Command::new(ps).creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command",r#"
$ErrorActionPreference='Stop'
foreach($root in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall','HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'){
  $p=Get-ItemProperty -LiteralPath "$root\GameViewer" -ErrorAction SilentlyContinue
  if(!$p.DisplayIcon){continue}
  $path=($p.DisplayIcon -replace ',\s*-?\d+$','').Trim('"')
  if($path -notmatch '^[a-z]:\\.*\\GameViewer\.exe$' -or !(Test-Path -LiteralPath $path -PathType Leaf)){continue}
  $sig=Get-AuthenticodeSignature -LiteralPath $path
  if($sig.Status -ne 'Valid' -or $sig.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'NetEase (Hangzhou) Network Co., Ltd'){continue}
  Start-Process -FilePath $path -WorkingDirectory (Split-Path -LiteralPath $path) -WindowStyle Normal
  exit 0
}
exit 1"#]).status().is_ok_and(|status|status.success())
}
