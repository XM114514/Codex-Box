//! Only Codex selects the order and content of a live transcript. The Android
//! client gets integer page positions, never a server cursor or an arbitrary RPC.
use super::*;
use crate::agent::Client;

#[derive(Default)]
pub(super) struct History {
    pub client: Option<Client>,
    pub active: bool,
    pub offset: u64,
    resume: Value,
    pending: std::collections::VecDeque<Value>,
    stamp: Option<Value>,
    checkpoint: Option<(u64, Value)>,
    previous: String,
    times: HashMap<String, Vec<String>>,
}
impl History {
    fn revision(&mut self, id: &str) -> Option<Value> {
        let data = self
            .client
            .as_mut()?
            .rpc(
                "thread/turns/list",
                json!({"threadId":id,"sortDirection":"desc","itemsView":"notLoaded","limit":1}),
            )
            .ok()?;
        let last = &data["data"][0];
        Some(json!([
            data["itemsRevision"],
            last["id"],
            last["status"],
            last["durationMs"]
        ]))
    }
    pub fn refresh(&mut self, id: &str, old: &Snapshot, new: &Snapshot) -> Option<u64> {
        let rev = self.revision(id);
        let change = old.delta(new);
        if rev == self.stamp && change.is_none() {
            return None;
        }
        self.stamp = rev;
        // Only append-only changes may reuse an opaque item anchor. Re-read at
        // least the last two pages to replace streamed text and terminal state.
        let append = new.len >= old.len
            && (new.len > old.len || new.modified == old.modified)
            && change.is_none_or(|at| at >= old.changes.last().map_or(0, |r| num(&r[0])));
        let (offset, cursor) = self
            .checkpoint
            .take()
            .filter(|_| append)
            .unwrap_or((0, Value::Null));
        self.offset = offset;
        self.resume = cursor;
        self.pending.clear();
        self.previous.clear();
        self.times.clear();
        Some(offset)
    }
    fn page(
        &mut self,
        reader: &mut Reader,
        root: &Path,
        id: &str,
        log: &mut File,
        cwd: &Path,
    ) -> Result<Value> {
        let at = self.offset;
        if at == 0 {
            if self.client.is_none() {
                self.client = Some(Client::reader()?);
            }
            let info = self
                .client
                .as_mut()
                .unwrap()
                .rpc("thread/read", json!({"threadId":id,"includeTurns":false}))?;
            ensure!(info["thread"]["id"] == id);
            self.stamp = self.revision(id);
        }
        if self.pending.is_empty() {
            let mut result = self.client.as_mut().context("no client")?.rpc(
                "thread/items/list",
                json!({
                    "threadId":id,"limit":32,"sortDirection":"asc","cursor":self.resume
                }),
            )?;
            let next = result["nextCursor"].take();
            ensure!(next.is_null() || (next.is_string() && next != self.resume));
            let data = result["data"].as_array_mut().context("missing items")?;
            ensure!(
                !data.is_empty() || at > 0 || next.is_string(),
                "empty projection"
            );
            if next.is_string() {
                self.checkpoint = Some((at, self.resume.clone()));
            }
            self.resume = next;
            self.pending.extend(data.drain(..));
        }
        if self.times.is_empty() {
            // Optional display metadata only. Transcript retrieval never depends on this projection.
            if let Ok(rows) = query(
                root.join("thread_history_1.sqlite"),
                &format!(
                    "SELECT turn_id,duration_ms,status,rollout_byte_offset FROM thread_turns WHERE thread_id='{id}'"
                ),
            ) {
                for row in rows {
                    self.times.insert(row[0].clone(), row);
                }
            }
        }
        let mut events = vec![];
        let mut size = 0;
        while let Some(entry) = self.pending.pop_front() {
            self.offset += 1;
            let raw = &entry["item"];
            let Some(kind) = raw["type"].as_str() else {
                continue;
            };
            if matches!(
                kind,
                "reasoning" | "encryptedContent" | "developerMessage" | "systemMessage"
            ) {
                continue;
            }
            let turn = entry["turnId"].as_str().unwrap_or("");
            let mut item = reader.visible(raw, cwd);
            item["ordinal"] = (self.offset - 1).into();
            item["turn"] = turn.into();
            item["key"] = raw["id"].clone();
            item["time"] = entry["startedAtMs"]
                .as_u64()
                .or_else(|| entry["completedAtMs"].as_u64())
                .unwrap_or(0)
                .into();
            if turn != self.previous {
                self.previous = turn.to_string();
                if let Some(r) = self.times.get(turn) {
                    item["duration"] = num(&r[1]).into();
                    item["status"] = r[2].clone().into();
                    item["settings"] = settings(log, num(&r[3])).unwrap_or_default();
                }
            }
            size += item.to_string().len();
            events.push(item);
            if size >= 350000 {
                break;
            }
        }
        let more = !self.pending.is_empty() || self.resume.is_string();
        if at == self.offset && more {
            self.offset += 1;
        }
        self.active = true;
        Ok(json!({"live":true,"api":true,"items":events,"next":self.offset,"more":more}))
    }
}
impl Reader {
    pub(super) fn api_page(
        &mut self,
        root: &Path,
        id: &str,
        log: &mut File,
        cwd: &Path,
    ) -> Result<Value> {
        let mut history = std::mem::take(&mut self.history);
        let result = history.page(self, root, id, log, cwd);
        if result.is_ok() {
            self.history = history;
        }
        result
    }
}
