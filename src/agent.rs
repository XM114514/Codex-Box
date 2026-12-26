//! One stdio App Server for an authorized phone connection. Only typed actions
//! are accepted. A phone never supplies an RPC method, shell, cwd or policy object.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn executable() -> Result<PathBuf> {
    // Windows Store desktop app and standalone CLI. Never search a project cwd.
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths).filter(|d| d.is_absolute()) {
            let path = dir.join("codex.exe");
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    let root = PathBuf::from(std::env::var_os("SystemRoot").context("Windows 目录不可用")?);
    let out=Command::new(root.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command",
        "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); (Get-AppxPackage -Name OpenAI.Codex | Select-Object -First 1).InstallLocation"])
        .output()?;
    let path = PathBuf::from(String::from_utf8(out.stdout)?.trim()).join("app/resources/codex.exe");
    ensure!(
        path.is_absolute() && path.is_file(),
        "未找到 Codex，请安装桌面版或配置 codex.exe"
    );
    Ok(path)
}
#[derive(Default)]
pub struct Remote {
    worker: Option<Worker>,
}
type State = Arc<Mutex<Value>>;
struct Worker {
    tx: mpsc::SyncSender<Value>,
    state: State,
    alive: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
    }
}
impl Remote {
    pub fn clear(&mut self) {
        self.worker = None;
    }
    pub fn request(&mut self, p: &Value) -> Value {
        let action = p["op"].as_str().unwrap_or_default();
        if !matches!(action, "models" | "status" | "send" | "stop") {
            return json!({"error":"操作不可用"});
        }
        if self.worker.is_none() && action != "models" {
            return json!({"reset":true});
        }
        if action == "models"
            && self
                .worker
                .as_ref()
                .is_some_and(|w| !w.alive.load(Ordering::Acquire))
        {
            self.clear();
        }
        let w = self.worker.get_or_insert_with(Worker::new);
        let mut s = w.state.lock().unwrap();
        if action == "send" || action == "stop" {
            if s["loading"] == true || s["busy"] == true || !w.alive.load(Ordering::Acquire) {
                return json!({"error":"请稍后再试"});
            }
            let nonce = p["nonce"].as_str().unwrap_or("");
            if nonce.len() < 8 || nonce.len() > 80 {
                return json!({"error":"请求标识无效"});
            }
            if s["nonce"] == nonce {
                return s.clone();
            }
            if action == "send" && s["running"] == true {
                return json!({"error":"请等待当前任务完成，或先停止生成"});
            }
            if action == "stop" && (s["running"] != true || p["id"] != s["id"]) {
                return json!({"error":"这不是当前手机发起的任务"});
            }
            if w.tx.try_send(p.clone()).is_err() {
                return json!({"error":"连接已结束，请重新打开对话"});
            }
            s["nonce"] = nonce.into();
            s["busy"] = true.into();
            s["error"] = Value::Null;
        }
        s.clone()
    }
}
impl Worker {
    fn new() -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        let state = Arc::new(Mutex::new(json!({"loading":true})));
        let alive = Arc::new(AtomicBool::new(true));
        let (shared, flag) = (state.clone(), alive.clone());
        std::thread::spawn(move || {
            if let Err(e) = serve(rx, &shared, &flag) {
                let mut s = shared.lock().unwrap();
                s["error"] = e.to_string().into();
                s["busy"] = false.into();
                s["loading"] = false.into();
                s["running"] = false.into();
            }
            flag.store(false, Ordering::Release);
        });
        Self { tx, state, alive }
    }
}
struct Client {
    child: Child,
    pipe: ChildStdin,
    events: mpsc::Receiver<Value>,
    seq: u64,
    state: State,
    alive: Arc<AtomicBool>,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Client {
    fn start(state: State, alive: Arc<AtomicBool>) -> Result<Self> {
        let exe = executable()?;
        let mut child = Command::new(exe)
            .args(["app-server"])
            .current_dir(std::env::var_os("USERPROFILE").context("用户目录不可用")?)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("无法启动 Codex 服务")?;
        let out = child.stdout.take().unwrap();
        let pipe = child.stdin.take().unwrap();
        let (tx, events) = mpsc::sync_channel(32);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&line)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        let mut c = Self {
            child,
            pipe,
            events,
            seq: 0,
            state,
            alive,
        };
        c.rpc("initialize",json!({"clientInfo":{"name":"codex_box","title":"Codex Box","version":env!("CARGO_PKG_VERSION")}}))?;
        c.write(json!({"method":"initialized","params":{}}))?;
        Ok(c)
    }
    fn permitted(&self) -> bool {
        self.alive.load(Ordering::Acquire) && crate::settings::can_send()
    }
    fn write(&mut self, m: Value) -> Result<()> {
        ensure!(self.permitted(), "电脑授权已关闭");
        writeln!(self.pipe, "{m}")?;
        self.pipe.flush()?;
        Ok(())
    }
    fn event(&mut self, m: &Value) -> Result<()> {
        if m.get("id").is_some() && m["method"].is_string() {
            // Do not silently approve permissions or answer questions for a user.
            let result = match m["method"].as_str().unwrap_or("") {
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    json!({"decision":"decline"})
                }
                "item/permissions/requestApproval" => json!({"permissions":{},"scope":"turn"}),
                _ => Value::Null,
            };
            self.write(if result.is_null(){json!({"id":m["id"],"error":{"code":-32601,"message":"Unsupported interactive request"}})}else{json!({"id":m["id"],"result":result})})?;
            self.state.lock().unwrap()["notice"] = "有额外授权或交互请求，未自动批准".into();
            return Ok(());
        }
        let p = &m["params"];
        let mut s = self.state.lock().unwrap();
        if !s["id"].is_string() || s["id"] != p["threadId"] {
            return Ok(());
        }
        match m["method"].as_str().unwrap_or_default() {
            "item/agentMessage/delta" => {
                let mut text = s["draft"].as_str().unwrap_or_default().to_owned();
                text.push_str(p["delta"].as_str().unwrap_or_default());
                if text.len() > 6000 {
                    text = text
                        .chars()
                        .rev()
                        .take(1400)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                }
                s["draft"] = text.into();
            }
            "item/started" => {
                s["stage"] = p["item"]["type"].clone();
                s["draft"] = "".into();
            }
            "turn/completed" if s["turn"] == p["turn"]["id"] => {
                s["running"] = false.into();
                s["draft"] = "".into();
                s["stage"] = p["turn"]["status"].clone();
                if p["turn"]["status"] == "failed" {
                    s["error"] = "生成失败，请在电脑上检查登录、模型与可用额度".into();
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        self.seq += 1;
        self.write(json!({"method":method,"params":params,"id":self.seq}))?;
        let start = Instant::now();
        while self.permitted() && start.elapsed() < Duration::from_secs(30) {
            match self.events.recv_timeout(Duration::from_millis(150)) {
                Ok(m) if m["id"] == self.seq && !m["method"].is_string() => {
                    ensure!(
                        m.get("error").is_none(),
                        "Codex 拒绝了 {method}，请核对项目、模型和权限"
                    );
                    return Ok(m["result"].clone());
                }
                Ok(m) => self.event(&m)?,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                _ => bail!("Codex 服务已退出"),
            }
        }
        bail!("Codex 响应超时或授权已关闭，请核对会话后再试")
    }
    fn models(&mut self) -> Result<Vec<Value>> {
        let mut cursor = Value::Null;
        let mut list = vec![];
        for _ in 0..10 {
            let data = self.rpc(
                "model/list",
                json!({"limit":100,"cursor":cursor,"includeHidden":false}),
            )?;
            for m in data["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["hidden"] != true && m["model"].is_string())
            {
                let levels = m["supportedReasoningEfforts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["reasoningEffort"].as_str())
                    .collect::<Vec<_>>();
                list.push(json!({"id":m["model"],"name":m["displayName"],"default":m["isDefault"],"effort":m["defaultReasoningEffort"],"levels":levels}));
            }
            cursor = data["nextCursor"].clone();
            if !cursor.is_string() {
                break;
            }
        }
        ensure!(!list.is_empty(), "电脑未提供可用的模型");
        Ok(list)
    }
    fn dispatch(&mut self, p: &Value, models: &[Value]) -> Result<()> {
        if p["op"] == "stop" {
            let s = self.state.lock().unwrap().clone();
            ensure!(s["running"] == true && p["id"] == s["id"], "当前生成已结束");
            self.rpc(
                "turn/interrupt",
                json!({"threadId":s["id"],"turnId":s["turn"]}),
            )?;
            return Ok(());
        }
        let mut turn = turn_params(p, models)?;
        let id = p["id"].as_str().context("无效会话")?;
        let new = id.is_empty();
        let project = if new {
            p["project"].as_str().unwrap_or_default()
        } else {
            id
        };
        let cwd = crate::library::workspace(project)?;
        let mut init =
            json!({"model":p["model"],"sandbox":p["permission"],"approvalPolicy":"never"});
        let session = if new {
            init["cwd"] = json!(cwd);
            self.rpc("thread/start", init)?
        } else {
            init["threadId"] = id.into();
            init["excludeTurns"] = true.into();
            self.rpc("thread/resume", init)?
        };
        let thread = &session["thread"];
        let thread_id = thread["id"].as_str().context("未返回会话编号")?;
        ensure!(new || thread_id == id, "会话已变化");
        ensure!(
            thread["status"]["type"] != "active",
            "电脑正在执行该会话，请稍后再试"
        );
        turn["threadId"] = thread_id.into();
        let result = self.rpc("turn/start", turn)?;
        ensure!(result["turn"]["id"].is_string(), "未收到生成确认");
        let mut state = self.state.lock().unwrap();
        state["id"] = thread_id.into();
        state["turn"] = result["turn"]["id"].clone();
        state["stage"] = "working".into();
        state["running"] = true.into();
        state["draft"] = "".into();
        state["notice"] = Value::Null;
        Ok(())
    }
}
fn turn_params(p: &Value, models: &[Value]) -> Result<Value> {
    let text = p["text"].as_str().context("消息无效")?;
    ensure!(
        !text.trim().is_empty() && text.len() <= 12000,
        "请发送 1 至 12000 字节的文字"
    );
    let model = models
        .iter()
        .find(|m| m["id"] == p["model"])
        .context("请重新选择可用模型")?;
    let policy = match p["permission"].as_str() {
        Some("read-only") => json!({"type":"readOnly","networkAccess":false}),
        Some("workspace-write") => {
            json!({"type":"workspaceWrite","networkAccess":false,"excludeTmpdirEnvVar":true,"excludeSlashTmp":true})
        }
        _ => bail!("权限不可用"),
    };
    let mut args = json!({"model":p["model"],"input":[{"type":"text","text":text}],"sandboxPolicy":policy,"approvalPolicy":"never"});
    if let Some(level) = p["effort"].as_str().filter(|s| !s.is_empty()) {
        ensure!(
            model["levels"]
                .as_array()
                .is_some_and(|v| v.iter().any(|e| e == level)),
            "该模型不支持所选思考强度"
        );
        args["effort"] = level.into();
    }
    Ok(args)
}
fn serve(rx: mpsc::Receiver<Value>, state: &State, alive: &Arc<AtomicBool>) -> Result<()> {
    let mut client = Client::start(state.clone(), alive.clone())?;
    let models = client.models()?;
    *state.lock().unwrap() = json!({"models":models,"loading":false});
    while client.permitted() {
        if let Ok(p) = rx.try_recv() {
            let r = client.dispatch(&p, &models);
            let mut s = state.lock().unwrap();
            s["busy"] = false.into();
            if let Err(e) = r {
                s["error"] = e.to_string().into();
            }
        }
        match client.events.recv_timeout(Duration::from_millis(80)) {
            Ok(m) => client.event(&m)?,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            _ => bail!("Codex 连接已断开"),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    // Only the helper starts an isolated, loopback-only Responses provider.
    #[test]
    #[ignore = "run with tools/check_agent.py"]
    fn local_provider() {
        let tmp = std::env::var("CODEXBOX_FIXTURE").expect("use tools/check_agent.py");
        assert_eq!(std::env::var("CODEX_HOME").unwrap(), tmp);
        assert_eq!(std::env::var("USERPROFILE").unwrap(), tmp);
        let conf = std::fs::read_to_string(PathBuf::from(&tmp).join("config.toml")).unwrap();
        assert!(conf.starts_with(r#"model_provider="local_test""#));
        assert!(conf.contains("http://127.0.0.1:"));
        crate::settings::reading(true);
        crate::settings::agent(true);
        let mut controller = Remote::default();
        let mut reader = crate::library::Reader::default();
        let mut id = String::new();
        #[track_caller]
        fn wait(mut check: impl FnMut() -> bool) {
            let t = Instant::now();
            while !check() {
                assert!(t.elapsed().as_secs() < 20, "local server timed out");
                std::thread::sleep(Duration::from_millis(80));
            }
        }
        controller.request(&json!({"op":"models"}));
        wait(|| {
            let s = controller.request(&json!({"op":"status"}));
            assert!(s["error"].is_null(), "{s}");
            s["models"][0]["id"].is_string()
        });
        let available = controller.request(&json!({"op":"status"}));
        let model = &available["models"][0];
        for n in 0..3 {
            let send = json!({"id":id,"op":"send","nonce":format!("message-{n}"),"permission":"read-only","model":model["id"],"effort":model["levels"][0],"text":"Local test"});
            assert_eq!(controller.request(&send)["busy"], true);
            wait(|| {
                let s = controller.request(&json!({"op":"status"}));
                assert!(s["error"].is_null(), "{s}");
                if s["busy"] == true {
                    return false;
                }
                if id.is_empty() {
                    id = s["id"].as_str().unwrap().to_owned();
                }
                assert_eq!(s["id"], id);
                if n == 2 {
                    if s["running"] != true {
                        return false;
                    }
                    assert_eq!(
                        controller.request(&json!({"id":id,"op":"stop","nonce":"stop-now"}))["busy"],
                        true
                    );
                    return true;
                }
                s["running"] == false
            });
            if n == 2 {
                wait(|| controller.request(&json!({"op":"status"}))["stage"] == "interrupted");
            } else {
                assert_ne!(controller.request(&send)["busy"], true);
                wait(|| reader.request(&json!({"op":"list"}))["items"][0]["id"] == id);
                wait(|| {
                    reader
                        .request(&json!({"op":"open","id":id}))
                        .to_string()
                        .matches("local-test")
                        .count()
                        > n
                });
            }
        }
        controller.clear();
        crate::settings::reading(false);
    }
    #[test]
    fn restricted_turns() {
        let m = [json!({"id":"model","levels":["low","high"]})];
        let mut p = json!({"permission":"read-only","model":"model","effort":"low","text":"测试","cwd":"other","approvalPolicy":"on-request"});
        let t = turn_params(&p, &m).unwrap();
        assert_eq!(t["sandboxPolicy"]["type"], "readOnly");
        assert!(t.get("cwd").is_none());
        assert_eq!(t["approvalPolicy"], "never");
        p["permission"] = "workspace-write".into();
        assert!(turn_params(&p, &m).is_ok());
        p["permission"] = "danger-full-access".into();
        assert!(turn_params(&p, &m).is_err());
        p["permission"] = "read-only".into();
        p["effort"] = "invalid".into();
        assert!(turn_params(&p, &m).is_err());
        p["effort"] = "low".into();
        p["model"] = "wrong".into();
        assert!(turn_params(&p, &m).is_err());
    }
}
