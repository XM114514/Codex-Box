//! Read-only projection of Codex's visible items. The phone never supplies a path or SQL.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    ptr,
    sync::LazyLock,
};
#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        name: *const c_char,
        out: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        n: c_int,
        out: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(s: *mut c_void) -> c_int;
    fn sqlite3_column_text(s: *mut c_void, i: c_int) -> *const c_char;
    fn sqlite3_column_count(s: *mut c_void) -> c_int;
    fn sqlite3_finalize(s: *mut c_void) -> c_int;
}
fn query(path: PathBuf, sql: &str) -> Result<Vec<Vec<String>>> {
    let name = CString::new(path.to_str().context("path")?)?;
    let sql = CString::new(sql)?;
    let (mut db, mut s) = (ptr::null_mut(), ptr::null_mut());
    let mut rows = vec![];
    unsafe {
        let mut ok = sqlite3_open_v2(name.as_ptr(), &mut db, 1, ptr::null()) == 0
            && sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut s, ptr::null_mut()) == 0;
        if ok {
            loop {
                match sqlite3_step(s) {
                    100 => rows.push(
                        (0..sqlite3_column_count(s))
                            .map(|i| {
                                let p = sqlite3_column_text(s, i);
                                if p.is_null() {
                                    String::new()
                                } else {
                                    CStr::from_ptr(p).to_string_lossy().into_owned()
                                }
                            })
                            .collect(),
                    ),
                    101 => break,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if !s.is_null() {
            sqlite3_finalize(s);
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
        ensure!(ok, "index");
    }
    Ok(rows)
}
const LOCAL: &str = "t.source in ('vscode','cli','exec','appServer','app_server') and coalesce(t.thread_source,'user')='user'";
const BLOCK: usize = 196608;
fn home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")))
        .filter(|p| p.is_absolute())
}
pub(crate) fn valid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn num(s: &str) -> u64 {
    s.parse().unwrap_or_default()
}
mod history;
mod rollout;
fn session_file(root: &Path, raw: &str, archived: bool) -> Option<PathBuf> {
    let base = root
        .join(if archived {
            "archived_sessions"
        } else {
            "sessions"
        })
        .canonicalize()
        .ok()?;
    let path = Path::new(raw);
    if !path.is_absolute() || path.symlink_metadata().ok()?.is_symlink() {
        return None;
    }
    let p = path.canonicalize().ok()?;
    (p.starts_with(base)
        && p.extension().is_some_and(|x| x == "jsonl")
        && p.is_file()
        && p.metadata().ok()?.len() > 0)
        .then_some(p)
}
#[derive(Default)]
struct Snapshot {
    changes: Vec<Vec<String>>,
    len: u64,
    projected: u64,
    modified: u128,
}
impl Snapshot {
    fn file_only(file: &File) -> Result<Self> {
        let meta = file.metadata()?;
        Ok(Self {
            len: meta.len(),
            modified: meta
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos(),
            ..Default::default()
        })
    }
    fn capture(root: &Path, id: &str, file: &File) -> Result<Self> {
        let meta = file.metadata()?;
        let len = meta.len();
        let modified = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let history = root.join("thread_history_1.sqlite");
        let mut changes = vec![];
        let mut projected = 0;
        if history.is_file() {
            let state = query(
                history.clone(),
                &format!(
                    "SELECT next_rollout_byte_offset FROM thread_history_projection_state WHERE thread_id='{id}'"
                ),
            )?;
            projected = state.first().map_or(0, |r| num(&r[0]));
            if projected > 0 && projected <= len {
                changes = query(
                    history,
                    &format!(
                        "SELECT min(i.rollout_ordinal),i.turn_id,count(*),max(i.rollout_ordinal),sum(i.updated_at_ordinal),t.status,t.duration_ms FROM thread_items i LEFT JOIN thread_turns t ON i.thread_id=t.thread_id AND i.turn_id=t.turn_id WHERE i.thread_id='{id}' AND i.item_type NOT IN ('reasoning','encryptedContent') GROUP BY i.turn_id ORDER BY 1"
                    ),
                )?;
            }
        }
        if changes.is_empty() {
            projected = 0;
        }
        Ok(Self {
            changes,
            len,
            projected,
            modified,
        })
    }
    fn delta(&self, new: &Self) -> Option<u64> {
        let index = self
            .changes
            .iter()
            .zip(&new.changes)
            .take_while(|(a, b)| a == b)
            .count();
        if index < self.changes.len() || index < new.changes.len() {
            return Some(
                [self.changes.get(index), new.changes.get(index)]
                    .into_iter()
                    .flatten()
                    .map(|r| num(&r[0]))
                    .min()
                    .unwrap_or(0),
            );
        }
        if (self.len, self.modified, self.projected) == (new.len, new.modified, new.projected) {
            return None;
        }
        if self.projected == 0 || new.projected == 0 || new.len < self.len {
            return Some(0);
        }
        Some(self.changes.last().map_or(0, |r| num(&r[0])))
    }
}
/// A phone can only select a local root already associated with an active user thread.
pub fn workspace(id: &str) -> Result<PathBuf> {
    if id.is_empty() {
        let dir = PathBuf::from(std::env::var_os("USERPROFILE").context("本机用户目录不可用")?)
            .join("Codex Box");
        std::fs::create_dir_all(&dir)?;
        return Ok(dir.canonicalize()?);
    }
    ensure!(valid(id), "会话编号无效");
    let root = home().context("未找到 Codex 数据")?;
    let rows = query(
        root.join("state_5.sqlite"),
        &format!(
            "SELECT t.cwd,t.rollout_path FROM threads t WHERE {LOCAL} AND t.attached_thread_parent_id IS NULL AND t.archived=0 AND t.id='{id}'"
        ),
    )?;
    let m = rows.first().context("只能操作本机未归档会话")?;
    ensure!(session_file(&root, &m[1], false).is_some(), "记录已不存在");
    let cwd = PathBuf::from(&m[0]);
    ensure!(cwd.is_absolute() && cwd.is_dir(), "原项目目录不可用");
    Ok(cwd.canonicalize()?)
}
pub(crate) fn resume_path(id: &str) -> Result<PathBuf> {
    workspace(id)?;
    let root = home().context("未找到 Codex 目录")?;
    let records = query(
        root.join("state_5.sqlite"),
        &format!(
            "SELECT t.rollout_path FROM threads t WHERE {LOCAL} AND t.attached_thread_parent_id IS NULL AND t.archived=0 AND t.id='{id}'"
        ),
    )?;
    let file = records
        .first()
        .and_then(|r| session_file(&root, &r[0], false))
        .context("记录已不存在")?;
    ensure!(
        file.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.ends_with(id)),
        "记录编号不一致"
    );
    Ok(file)
}
fn list(root: &Path, off: u64) -> Result<Value> {
    let rows = query(
        root.join("state_5.sqlite"),
        &format!(
            "SELECT t.id,substr(coalesce(nullif(t.name,''),nullif(t.title,''),t.first_user_message),1,240),t.updated_at_ms,t.cwd,p.name,t.archived,t.is_pinned,t.rollout_path FROM threads t LEFT JOIN projects p ON t.project_id=p.id WHERE {LOCAL} AND t.attached_thread_parent_id IS NULL ORDER BY t.updated_at_ms DESC,t.id LIMIT 80 OFFSET {off}"
        ),
    )?;
    let mut list = vec![];
    for r in &rows {
        if valid(&r[0]) && session_file(root, &r[7], r[5] == "1").is_some() {
            let group = if r[4].is_empty() {
                r[3].rsplit(['\\', '/']).next().unwrap_or("")
            } else {
                &r[4]
            };
            list.push(json!({"id":r[0],"title":r[1],"time":num(&r[2]),"project":group,"inProject":!r[4].is_empty(),"archived":r[5]=="1","pin":r[6]=="1"}));
        }
    }
    Ok(
        json!({"items":list,"next":off+rows.len() as u64,"more":rows.len()==80,"account":crate::codex::library_account(root)}),
    )
}
enum Data {
    Disk(PathBuf),
    Embedded(Vec<u8>),
}
struct Media {
    data: Data,
    size: u64,
}
fn kind(buf: &[u8]) -> Option<&'static str> {
    if buf.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if buf.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if buf.starts_with(b"GIF8") {
        Some("image/gif")
    } else if buf.starts_with(b"RIFF") && buf.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if buf.get(4..8) == Some(b"ftyp") {
        Some("video/mp4")
    } else if buf.starts_with(b"\x1a\x45\xdf\xa3") {
        Some("video/webm")
    } else {
        None
    }
}
impl Media {
    fn read(&self, off: u64, len: usize) -> Result<Vec<u8>> {
        ensure!(off < self.size);
        let mut chunk = vec![0; len.min((self.size - off) as usize)];
        match &self.data {
            Data::Embedded(bytes) => {
                chunk.copy_from_slice(&bytes[off as usize..(off as usize + len).min(bytes.len())])
            }
            Data::Disk(path) => {
                let mut f = File::open(path)?;
                ensure!(f.metadata()?.len() == self.size && path.canonicalize()? == *path);
                f.seek(SeekFrom::Start(off))?;
                f.read_exact(&mut chunk)?;
            }
        }
        Ok(chunk)
    }
}
#[derive(Default)]
pub struct Reader {
    history: history::History,
    selected: String,
    snapshot: Snapshot,
    recovered: Option<Vec<Value>>,
    files: HashMap<String, Media>,
    memory: u64,
}
impl Reader {
    pub fn request(&mut self, p: &Value) -> Value {
        let Some(root) = home() else {
            return json!({"error":"未找到 Codex 目录"});
        };
        self.run(&root, p).unwrap_or_else(
            |_| json!({"error":"暂时无法读取此记录，请确认电脑上的 Codex 已同步此对话"}),
        )
    }
    fn run(&mut self, root: &Path, p: &Value) -> Result<Value> {
        let offset = p["offset"].as_u64().unwrap_or(0);
        ensure!(offset <= i64::MAX as u64);
        let id = p["id"].as_str().unwrap_or("");
        match p["op"].as_str() {
            Some("list") => list(root, offset),
            Some("account") => Ok(json!({"account":crate::codex::library_account(root)})),
            Some("media") => {
                let f = self.files.get(id).context("unknown")?;
                Ok(json!({"data":STANDARD.encode(f.read(offset,BLOCK)?),"size":f.size}))
            }
            Some("open") if valid(id) => self.page(root, id, offset),
            Some("check") if valid(id) => self.check(root, id),
            _ => bail!("invalid"),
        }
    }
    fn attach(&mut self, raw: &str, cwd: &Path, direct: bool) -> Option<Value> {
        if self.files.len() >= 2048 || raw.is_empty() {
            return None;
        }
        let (data, size) = if raw.starts_with("data:image/") || raw.starts_with("data:video/") {
            let bytes = STANDARD.decode(raw.split_once(";base64,")?.1).ok()?;
            let n = bytes.len() as u64;
            if n + self.memory > 96 * 1024 * 1024 {
                return None;
            }
            self.memory += n;
            (Data::Embedded(bytes), n)
        } else {
            let path = raw.trim_matches(['<', '>']).replace("%20", " ");
            if path.starts_with(['\\', '/'])
                || path.contains("://")
                || path.as_bytes().get(2..)?.contains(&b':')
            {
                return None;
            }
            let file = cwd.join(path);
            if !file.is_absolute()
                || file.starts_with("\\\\")
                || file.symlink_metadata().ok()?.is_symlink()
            {
                return None;
            }
            let full = file.canonicalize().ok()?;
            if !direct && !full.starts_with(cwd.canonicalize().ok()?) {
                return None;
            }
            if !matches!(
                full.extension()?.to_str()?.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "mp4" | "mov" | "m4v" | "webm"
            ) {
                return None;
            }
            let meta = full.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            (Data::Disk(full), meta.len())
        };
        let f = Media { data, size };
        let mime = kind(&f.read(0, 32).ok()?)?;
        let key = format!("{:032x}", rand::random::<u128>());
        self.files.insert(key.clone(), f);
        Some(json!({"id":key,"size":size,"mime":mime}))
    }
    fn source(root: &Path, id: &str) -> Result<Option<(PathBuf, File)>> {
        ensure!(valid(id));
        let meta = query(
            root.join("state_5.sqlite"),
            &format!(
                "SELECT t.cwd,t.rollout_path,t.archived FROM threads t WHERE {LOCAL} AND t.attached_thread_parent_id IS NULL AND t.id='{id}'"
            ),
        )?;
        let Some(m) = meta.first() else {
            return Ok(None);
        };
        let Some(path) = session_file(root, &m[1], m[2] == "1") else {
            return Ok(None);
        };
        Ok(Some((PathBuf::from(&m[0]), File::open(path)?)))
    }
    fn check(&mut self, root: &Path, id: &str) -> Result<Value> {
        let Some((_, file)) = Self::source(root, id)? else {
            *self = Self::default();
            return Ok(json!({"removed":true}));
        };
        if self.selected != id {
            return Ok(json!({"rewind":0}));
        }
        let new = Snapshot::capture(root, id, &file).or_else(|_| Snapshot::file_only(&file))?;
        if self.history.active {
            let rewind = self.history.refresh(id, &self.snapshot, &new);
            self.snapshot = new;
            return Ok(json!({"rewind":rewind}));
        }
        let rewind = self.snapshot.delta(&new);
        if rewind.is_some() {
            self.snapshot = new;
            self.recovered = None;
        }
        Ok(json!({"rewind":rewind}))
    }
    fn page(&mut self, root: &Path, id: &str, offset: u64) -> Result<Value> {
        use rollout::LOG;
        let Some((work, mut log)) = Self::source(root, id)? else {
            *self = Self::default();
            return Ok(json!({"removed":true,"items":[]}));
        };
        let cwd = work.as_path();
        if self.selected != id || offset == 0 {
            let client = self.history.client.take();
            *self = Self {
                selected: id.into(),
                snapshot: Snapshot::capture(root, id, &log)
                    .or_else(|_| Snapshot::file_only(&log))?,
                ..Default::default()
            };
            self.history.client = client;
        }
        if (offset == 0 || self.history.active)
            && crate::settings::can_read()
            && (!cfg!(test) || std::env::var_os("CODEXBOX_FIXTURE").is_some())
        {
            ensure!(self.history.offset == offset, "expired cursor");
            match self.api_page(root, id, &mut log, cwd) {
                Ok(result) => return Ok(result),
                Err(_) if offset != 0 => return Ok(json!({"restart":true,"items":[]})),
                _ => {}
            }
        }
        let start = self.snapshot.projected;
        let end = self.snapshot.len;
        if start == 0 || offset >= LOG {
            if self.recovered.is_none() {
                self.recovered = Some(self.recover(&mut log, start, end, cwd)?);
            }
            let tail = self.recovered.as_deref().unwrap_or_default();
            let index = offset.saturating_sub(LOG) as usize;
            let mut items = vec![];
            let mut size = 0;
            for event in tail.iter().skip(index).take(32) {
                let mut event = event.clone();
                event["ordinal"] = (LOG + index as u64 + items.len() as u64).into();
                size += event.to_string().len();
                items.push(event);
                if size >= 384000 {
                    break;
                }
            }
            let next = index + items.len();
            return Ok(
                json!({"live":true,"items":items,"next":LOG+next as u64,"more":next<tail.len(),"fallback":true}),
            );
        }
        let rows = query(
            root.join("thread_history_1.sqlite"),
            &format!(
                "SELECT i.rollout_ordinal,i.item_json,i.created_at_ms,i.turn_id,t.duration_ms,t.rollout_byte_offset,t.status,t.started_at,i.item_id FROM thread_items i LEFT JOIN thread_turns t ON i.thread_id=t.thread_id AND i.turn_id=t.turn_id WHERE i.thread_id='{id}' AND i.rollout_ordinal>={offset} AND i.item_type NOT IN ('reasoning','encryptedContent') ORDER BY i.rollout_ordinal LIMIT 32"
            ),
        )?;
        let mut events = vec![];
        let mut prev = String::new();
        let mut next = offset;
        let mut size = 0;
        for r in &rows {
            let item: Value = serde_json::from_str(&r[1])?;
            let mut event = self.visible(&item, cwd);
            event["ordinal"] = num(&r[0]).into();
            event["time"] = num(&r[2]).into();
            event["turn"] = r[3].clone().into();
            event["key"] = r[8].clone().into();
            if prev != r[3] {
                prev = r[3].clone();
                event["duration"] = num(&r[4]).into();
                event["status"] = r[6].clone().into();
                event["settings"] = settings(&mut log, num(&r[5])).unwrap_or(Value::Null);
            }
            size += event.to_string().len();
            events.push(event);
            next = num(&r[0]) + 1;
            if size >= 384000 {
                break;
            }
        }
        let more = rows.len() == 32 || events.len() < rows.len();
        if !more && start < end {
            next = LOG;
        }
        Ok(json!({"live":true,"items":events,"next":next,"more":more||start<end}))
    }
    fn visible(&mut self, item: &Value, cwd: &Path) -> Value {
        let kind = item["type"].as_str().unwrap_or("");
        let mut files = vec![];
        let mut e = json!({"kind":kind});
        let mut text = String::new();
        let attach = |reader: &mut Reader, files: &mut Vec<Value>, s: &str, direct| {
            if let Some(m) = reader.attach(s, cwd, direct) {
                files.push(m)
            }
        };
        match kind {
            "userMessage" => {
                for part in item["content"].as_array().into_iter().flatten() {
                    if let Some(t) = part["text"].as_str() {
                        if !text.is_empty() {
                            text.push('\n')
                        }
                        text.push_str(t)
                    } else if let Some(p) = part["path"].as_str().or_else(|| part["url"].as_str()) {
                        attach(self, &mut files, p, true)
                    }
                }
            }
            "agentMessage" | "plan" => {
                text = item["text"].as_str().unwrap_or("").into();
                e["phase"] = item["phase"].clone();
                e["questions"] = item["questions"].clone();
            }
            "commandExecution" => {
                e["label"] = item["command"].clone();
                e["exit"] = item["exitCode"].clone();
                e["ms"] = item["durationMs"].clone();
                text = item["aggregatedOutput"].as_str().unwrap_or("").into();
            }
            "fileChange" => {
                e["changes"] = item["changes"].clone();
            }
            "webSearch" => {
                e["label"] = item["query"].clone();
                e["results"] = item["results"].clone();
                e["action"] = item["action"].clone();
            }
            "imageView" | "imageGeneration" => {
                let disk = item["path"]
                    .as_str()
                    .or_else(|| item["savedPath"].as_str())
                    .and_then(|p| self.attach(p, cwd, true));
                if let Some(m) = disk {
                    files.push(m)
                } else if let Some(s) = item["result"].as_str()
                    && let Some(m) = self.attach(&format!("data:image/png;base64,{s}"), cwd, true)
                {
                    files.push(m)
                }
            }
            "dynamicToolCall" | "mcpToolCall" => {
                e["label"] = item["tool"].clone();
                e["server"] = item["server"].clone();
                let content = item
                    .pointer("/result/content")
                    .or_else(|| item.get("contentItems"));
                for v in content.and_then(Value::as_array).into_iter().flatten() {
                    if let Some(t) = v["text"].as_str() {
                        text.push_str(t);
                        text.push('\n')
                    }
                    if v["type"] == "image"
                        && let Some(b) = v["data"].as_str()
                    {
                        attach(
                            self,
                            &mut files,
                            &format!("data:image/png;base64,{b}"),
                            true,
                        )
                    }
                }
                if let Some(ui) = item.get("mcpAppUi").filter(|v| !v.is_null()) {
                    e["ui"] = json!({"title":ui["title"],"name":ui["name"]});
                }
                if text.is_empty() {
                    text = item["error"]["message"].as_str().unwrap_or("").into()
                }
            }
            "collabAgentToolCall" | "subAgentActivity" => {
                e["label"] = item["tool"].clone();
                e["model"] = item["model"].clone();
                e["state"] = item["status"].clone();
            }
            _ => {}
        }
        if matches!(kind, "agentMessage" | "userMessage") {
            static MD: LazyLock<regex::Regex> = LazyLock::new(|| {
                regex::Regex::new(
                    r"(?i)\]\(<?([^<>\r\n]+?\.(?:png|jpe?g|webp|gif|mp4|mov|m4v|webm))>?\)",
                )
                .unwrap()
            });
            for caps in MD.captures_iter(&text).take(40) {
                attach(self, &mut files, &caps[1], false)
            }
            if kind == "userMessage" {
                for l in text
                    .lines()
                    .filter(|l| l.starts_with("## ") && l.contains(": "))
                    .take(24)
                {
                    if let Some((_, path)) = l.split_once(": ") {
                        attach(self, &mut files, path, true)
                    }
                }
            }
        }
        e["text"] = text.into();
        e["media"] = files.into();
        e
    }
}
fn settings(f: &mut File, pos: u64) -> Option<Value> {
    f.seek(SeekFrom::Start(pos)).ok()?;
    let mut reader = BufReader::new(f.take(8 * 1024 * 1024));
    let mut buf = String::new();
    for i in 0..30 {
        buf.clear();
        if reader.read_line(&mut buf).ok()? == 0 {
            break;
        }
        if buf.len() > 160000 {
            continue;
        }
        let d: Value = serde_json::from_str(&buf).ok()?;
        if i > 0
            && matches!(
                d["payload"]["type"].as_str(),
                Some("task_started" | "task_complete")
            )
        {
            break;
        }
        if d["type"] == "turn_context" {
            let p = &d["payload"];
            return Some(
                json!({"model":p["model"],"effort":p["effort"],"mode":p["collaboration_mode"]["mode"]}),
            );
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_in_place_changes_and_deletions() {
        let mut snap = Snapshot::default();
        snap.changes = vec![vec!["1".into(), "a".into()], vec!["17".into(), "b".into()]];
        let mut new = Snapshot {
            changes: snap.changes.clone(),
            ..Default::default()
        };
        assert_eq!(snap.delta(&new), None);
        new.changes[1].push("complete".into());
        assert_eq!(snap.delta(&new), Some(17));
        new.changes.pop();
        assert_eq!(snap.delta(&new), Some(17));
    }
    #[test]
    fn projection_and_current_file_agree() {
        #[link(name = "winsqlite3", kind = "raw-dylib")]
        unsafe extern "C" {
            fn sqlite3_exec(
                db: *mut c_void,
                sql: *const c_char,
                callback: *const c_void,
                data: *mut c_void,
                err: *mut *mut c_char,
            ) -> c_int;
        }
        fn fixture(path: &Path, sql: &str) {
            let name = CString::new(path.to_str().unwrap()).unwrap();
            let query = CString::new(sql).unwrap();
            let mut db = ptr::null_mut();
            unsafe {
                assert_eq!(sqlite3_open_v2(name.as_ptr(), &mut db, 6, ptr::null()), 0);
                let rc = sqlite3_exec(
                    db,
                    query.as_ptr(),
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                sqlite3_close(db);
                assert_eq!(rc, 0);
            }
        }
        let root = std::env::temp_dir().join(format!("box-library-{:x}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        let dir = root.join("sessions");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("fixture.jsonl");
        let id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
        let state = root.join("state_5.sqlite");
        let db = root.join("thread_history_1.sqlite");
        let log =
            json!({"type":"event_msg","payload":{"type":"agent_message","message":"current"}})
                .to_string();
        std::fs::write(&file, &log).unwrap();
        let path = file.to_str().unwrap().replace('\'', "''");
        fixture(&state,&format!("CREATE TABLE threads(id,name,title,first_user_message,updated_at_ms,cwd,archived,is_pinned,project_id,source,thread_source,rollout_path,attached_thread_parent_id);
            CREATE TABLE projects(id,name);
            INSERT INTO threads VALUES('{id}','test','','',1,'',0,0,NULL,'vscode','user','{path}',NULL);"));
        let item = json!({"type":"agentMessage","text":"first"});
        fixture(&db,&format!("CREATE TABLE thread_items(thread_id,turn_id,item_id,rollout_ordinal,created_at_ms,item_type,item_json,updated_at_ordinal);
            CREATE TABLE thread_turns(thread_id,turn_id,duration_ms,rollout_byte_offset,status,started_at);
            CREATE TABLE thread_history_projection_state(thread_id,next_rollout_byte_offset);
            INSERT INTO thread_history_projection_state VALUES('{id}',{});
            INSERT INTO thread_items VALUES('{id}','turn','1',7,1,'agentMessage','{item}',7);",log.len()));
        let mut reader = Reader::default();
        assert_eq!(
            list(&root, 0).unwrap()["items"].as_array().unwrap().len(),
            1
        );
        assert_eq!(
            reader.page(&root, id, 0).unwrap()["items"][0]["text"],
            "first"
        );
        assert!(reader.check(&root, id).unwrap()["rewind"].is_null());
        let item = json!({"type":"agentMessage","text":"revised"});
        fixture(
            &db,
            &format!("UPDATE thread_items SET item_json='{item}',updated_at_ordinal=8"),
        );
        assert_eq!(reader.check(&root, id).unwrap()["rewind"], 7);
        assert_eq!(
            reader.page(&root, id, 7).unwrap()["items"][0]["text"],
            "revised"
        );
        fixture(
            &db,
            "UPDATE thread_history_projection_state SET next_rollout_byte_offset=10000",
        );
        assert_eq!(
            reader.page(&root, id, 0).unwrap()["items"][0]["text"],
            "current"
        );
        std::fs::remove_file(file).unwrap();
        assert_eq!(reader.check(&root, id).unwrap()["removed"], true);
        assert_eq!(list(&root, 0).unwrap()["items"], json!([]));
        std::fs::remove_file(state).unwrap();
        std::fs::remove_file(db).unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn scope_and_messages() {
        let mut r = Reader::default();
        let path = Path::new(".");
        assert!(r.run(path, &json!({"op":"open","id":"x' OR 1=1"})).is_err());
        assert!(
            r.run(path, &json!({"op":"media","id":"Cargo.toml"}))
                .is_err()
        );
        assert!(r.attach("Cargo.toml", path, true).is_none());
        let e = r.visible(
            &json!({"type":"userMessage","content":[{"text":"first"},{"text":"last"}]}),
            path,
        );
        assert_eq!(e["text"], "first\nlast");
        let e = r.visible(
            &json!({"type":"imageView","path":"icons/icon.png"}),
            &path.canonicalize().unwrap(),
        );
        let k = e["media"][0]["id"].as_str().unwrap();
        assert_eq!(
            STANDARD
                .decode(
                    r.run(path, &json!({"op":"media","id":k})).unwrap()["data"]
                        .as_str()
                        .unwrap()
                )
                .unwrap(),
            include_bytes!("../icons/icon.png").as_slice()
        );
    }
    #[test]
    #[ignore]
    fn local_index() {
        let root = home().unwrap();
        let l = list(&root, 0).unwrap();
        let mut r = Reader::default();
        let mut n = 0;
        for t in l["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["archived"] == false)
        {
            let mut page = 0;
            for _ in 0..500 {
                let d = r.page(&root, t["id"].as_str().unwrap(), page).unwrap();
                n += d["items"].as_array().unwrap().len();
                if d["more"] == false {
                    break;
                }
                assert!(num(&d["next"].to_string()) > page);
                page = d["next"].as_u64().unwrap();
            }
        }
        println!("Read {} visible items (no contents logged)", n);
        assert!(n > 0);
    }
}
