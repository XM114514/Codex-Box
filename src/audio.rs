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
}
pub fn guard() -> i32 {
    unsafe { box_audio() }
}
pub struct Sound {
    child: Child,
    pipe: ChildStdin,
    samples: Arc<Mutex<Vec<u8>>>,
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
