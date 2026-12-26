//! Recover only public transcript items when Codex's history projection lags the file.
//! Never render raw model inputs, tool arguments, hidden reasoning or compacted prompts.
use super::*;
pub(super) const LOG: u64 = 1 << 50;

fn normalize(mut item: Value) -> Option<Value> {
    let kind = item["type"].as_str()?;
    let name = match kind {
        "UserMessage" => "userMessage",
        "AgentMessage" => "agentMessage",
        "ContextCompaction" => "contextCompaction",
        "Plan" => "plan",
        "CommandExecution" => "commandExecution",
        "FileChange" => "fileChange",
        "WebSearch" => "webSearch",
        "ImageView" => "imageView",
        "ImageGeneration" => "imageGeneration",
        "McpToolCall" => "mcpToolCall",
        "DynamicToolCall" => "dynamicToolCall",
        "CollabAgentToolCall" => "collabAgentToolCall",
        "Extension" => match item["kind"].as_str()? {
            "webSearch" | "web_search" | "WebSearch" => "webSearch",
            "imageView" | "image_view" | "ImageView" => "imageView",
            "imageGeneration" | "image_generation" | "ImageGeneration" => "imageGeneration",
            "mcpToolCall" | "mcp_tool_call" | "McpToolCall" => "mcpToolCall",
            _ => return None,
        },
        _ => return None,
    };
    item["type"] = name.into();
    for (key, target) in [
        ("aggregated_output", "aggregatedOutput"),
        ("exit_code", "exitCode"),
        ("saved_path", "savedPath"),
        ("content_items", "contentItems"),
        ("mcp_app_ui", "mcpAppUi"),
    ] {
        if let Some(v) = item.as_object_mut()?.remove(key) {
            item[target] = v;
        }
    }
    if name == "agentMessage" && !item["text"].is_string() {
        item["text"] = item["content"]
            .as_array()?
            .iter()
            .filter_map(|v| v["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
            .into();
    }
    if name == "commandExecution" {
        if let Some(args) = item["command"].as_array() {
            item["command"] = args
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
                .into();
        }
        let d = &item["duration"];
        item["durationMs"] = (d["secs"]
            .as_u64()
            .unwrap_or(0)
            .saturating_mul(1000)
            .saturating_add(d["nanos"].as_u64().unwrap_or(0) / 1000000))
        .into();
    }
    if let Some(changes) = item["changes"].as_object() {
        item["changes"]=changes.iter().map(|(file,v)|{
            json!({"path":file,"kind":{"type":v["type"]},"diff":v.get("unified_diff").or_else(||v.get("content")).or_else(||v.get("diff"))})
        }).collect::<Vec<_>>().into();
    }
    Some(item)
}
impl Reader {
    pub(super) fn recover(
        &mut self,
        file: &mut File,
        start: u64,
        end: u64,
        cwd: &Path,
    ) -> Result<Vec<Value>> {
        file.seek(SeekFrom::Start(start))?;
        let mut reader = BufReader::new(file.take(end - start));
        let mut visible: Vec<Value> = vec![];
        let mut line = Vec::new();
        let mut turn = String::new();
        let mut settings = Value::Null;
        let mut starts = vec![];

        let mut last_answer = String::new();
        let mut pos = start;
        loop {
            line.clear();
            let n = reader
                .by_ref()
                .take(64 * 1024 * 1024)
                .read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            if !line.ends_with(b"\n") && n >= 64 * 1024 * 1024 {
                bail!("event too large");
            }
            pos += n as u64;
            let Ok(mut row) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            let kind = row["type"].take();
            let p = &mut row["payload"];
            match kind.as_str() {
                Some("turn_context") => {
                    if let Some(id) = p["turn_id"].as_str() {
                        turn = id.into();
                    }
                    settings = json!({"model":p["model"],"effort":p["effort"],"mode":p["collaboration_mode"]["mode"]});
                    continue;
                }
                Some("event_msg") => {}
                _ => continue,
            }
            let ty = p["type"].as_str().unwrap_or("");
            let item = match ty {
                "task_started" => {
                    turn = p["turn_id"].as_str().unwrap_or("").into();
                    starts.push(visible.len());
                    settings = Value::Null;
                    last_answer.clear();
                    continue;
                }
                "thread_rolled_back" => {
                    let n = p["num_turns"].as_u64().unwrap_or(0) as usize;
                    if n > 0 && !starts.is_empty() {
                        let at = starts.len().saturating_sub(n);
                        visible.truncate(starts[at]);
                        starts.truncate(at);
                    }
                    continue;
                }
                "task_complete" | "turn_aborted" => {
                    let first = starts.last().copied().unwrap_or(0);
                    if let Some(e) = visible.get_mut(first) {
                        e["duration"] = p["duration_ms"].clone();
                        e["status"] = if ty == "task_complete" {
                            "completed"
                        } else {
                            "interrupted"
                        }
                        .into();
                    }
                    let Some(reply) = p["last_agent_message"].as_str() else {
                        continue;
                    };
                    if reply.is_empty() || reply == last_answer {
                        continue;
                    }
                    json!({"type":"agentMessage","text":reply})
                }
                "user_message" => json!({"type":"userMessage","content":[{"text":p["message"]}]}),
                "agent_message" => json!({"type":"agentMessage","text":p["message"]}),
                "context_compacted" => json!({"type":"contextCompaction"}),
                "item_completed" => {
                    let Some(item) = normalize(p["item"].take()) else {
                        continue;
                    };
                    item
                }
                _ => continue,
            };

            if item["type"] == "agentMessage" {
                last_answer = item["text"].as_str().unwrap_or("").into();
            }
            let mut event = self.visible(&item, cwd);
            if event["kind"] == "userMessage" && event["text"] == "" && event["media"] == json!([])
            {
                continue;
            }
            if visible.last().is_some_and(|x| {
                x["turn"] == turn
                    && x["kind"] == event["kind"]
                    && x["text"] == event["text"]
                    && event["text"] != ""
                    && matches!(event["kind"].as_str(), Some("userMessage" | "agentMessage"))
            }) {
                continue;
            }
            if let Some(id) = p["turn_id"].as_str() {
                turn = id.into();
            }
            event["key"] = item["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("log-{pos}"))
                .into();
            event["time"] = p["started_at_ms"].clone();
            event["turn"] = turn.clone().into();
            event["settings"] = settings.clone();
            if starts.last() == Some(&visible.len()) {
                event["status"] = "inProgress".into();
            }
            visible.push(event);
        }

        Ok(visible)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_events_only_and_rollbacks() {
        let path = std::env::temp_dir().join(format!("cb-{:x}.jsonl", rand::random::<u64>()));
        let mut rows=vec![json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"hidden"}}).to_string()];
        for event in [
            json!({"type":"task_started","turn_id":"T"}),
            json!({"type":"item_completed","item":{"type":"UserMessage","content":[{"text":"question"}]}}),
            json!({"type":"item_completed","item":{"type":"Reasoning","content":[{"text":"private"}]}}),
            json!({"type":"item_completed","item":{"type":"AgentMessage","content":[{"text":"public"}]}}),
            json!({"type":"task_complete","last_agent_message":"public","duration_ms":103}),
            json!({"type":"task_started","turn_id":"X"}),
            json!({"type":"agent_message","message":"removed"}),
            json!({"type":"thread_rolled_back","num_turns":1}),
        ] {
            rows.push(json!({"type":"event_msg","payload":event}).to_string());
        }
        let raw = rows.join("\n");
        std::fs::write(&path, &raw).unwrap();
        let items = Reader::default()
            .recover(
                &mut File::open(&path).unwrap(),
                0,
                raw.len() as u64,
                Path::new("."),
            )
            .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["duration"], 103);
        assert_eq!(items[1]["text"], "public");
    }
}
