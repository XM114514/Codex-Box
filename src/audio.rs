use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};
unsafe extern "C" {
    fn box_audio() -> i32;
    fn box_mute() -> bool;
}
pub fn mute() -> bool {
    unsafe { box_mute() }
}
pub fn guard() -> i32 {
    unsafe { box_audio() }
}
pub struct Sound {
    child: Child,
    pipe: ChildStdin,
    samples: Arc<Mutex<Vec<u8>>>,
}
impl Drop for Sound {
    fn drop(&mut self) {
        // Wait for the loopback guard to restore its old state before an exit mute.
        let _ = self.pipe.write_all(b"!");
        let until = std::time::Instant::now() + std::time::Duration::from_millis(2600);
        while matches!(self.child.try_wait(), Ok(None)) && std::time::Instant::now() < until {
            thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
impl Sound {
    pub fn start() -> Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--audio-guard")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut pipe = child.stdin.take().unwrap();
        let mut out = child.stdout.take().unwrap();
        let samples = Arc::new(Mutex::new(Vec::<u8>::new()));
        let queue = samples.clone();
        thread::spawn(move || {
            let mut chunk = [0; 3840];
            while out.read_exact(&mut chunk).is_ok() {
                let mut q = queue.lock().unwrap();
                if q.len() >= 38400 {
                    q.drain(..3840);
                }
                q.extend_from_slice(&chunk);
            }
        });
        pipe.write_all(b"A")?;
        Ok(Self {
            child,
            pipe,
            samples,
        })
    }
    pub fn pull(&mut self) -> Result<String> {
        ensure!(self.child.try_wait()?.is_none(), "audio unavailable");
        self.pipe.write_all(b".")?;
        let mut q = self.samples.lock().unwrap();
        let data = STANDARD.encode(&*q);
        q.clear();
        Ok(data)
    }
}
