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
    if matches!(
        name,
        "displayOff" | "privacyScreen" | "normal" | "lock" | "shutdown"
    ) && let Some(mut old) = shield.take()
        && old.running()
    {
        ensure!(old.restore(), "已请求恢复，显示器未确认。请检查屏幕电源");
    }
    match name {
        "displayOff" | "privacyScreen" => *shield = Some(Shield::open(name == "displayOff")?),
        "normal" => {}
        "lock" => {
            *shield = None;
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
