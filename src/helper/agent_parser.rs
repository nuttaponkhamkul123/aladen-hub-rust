use crate::model::types::{AgentMessage, AgentSession, AgentSource, AgentStatus};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

pub fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn read_tail_lines(path: &Path, max_bytes: u64) -> Vec<String> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let Ok(meta) = file.metadata() else {
        return Vec::new();
    };
    let size = meta.len();
    if size == 0 {
        return Vec::new();
    }
    let start = size.saturating_sub(max_bytes);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

fn extract_claude_text(content: Option<&Value>) -> String {
    let Some(val) = content else {
        return String::new();
    };
    if let Some(s) = val.as_str() {
        return s.trim().to_string();
    }
    if let Some(arr) = val.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|item| {
                if item.get("type")?.as_str()? == "text" {
                    let t = item.get("text")?.as_str()?.trim();
                    if !t.is_empty() && !t.starts_with("<ide_") {
                        return Some(t.to_string());
                    }
                }
                None
            })
            .collect();
        return parts.join("\n\n");
    }
    String::new()
}

pub fn parse_claude_session(path: &Path, mtime_ms: i64) -> Option<AgentSession> {
    let lines = read_tail_lines(path, 512 * 1024);
    if lines.is_empty() {
        return None;
    }

    let raw_id = path.file_stem()?.to_string_lossy().to_string();
    let mut cwd = String::new();
    let mut title = String::new();
    let mut model = String::new();
    let mut last_assistant = String::new();
    let mut last_user = String::new();
    let mut status = AgentStatus::Idle;

    let entries: Vec<Value> = lines
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect();

    for e in entries.iter().rev() {
        if cwd.is_empty() {
            if let Some(c) = e.get("cwd").and_then(|v| v.as_str()) {
                cwd = c.to_string();
            }
        }
        if title.is_empty() && e.get("type").and_then(|v| v.as_str()) == Some("ai-title") {
            if let Some(t) = e.get("aiTitle").and_then(|v| v.as_str()) {
                title = t.to_string();
            }
        }
        let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let sidechain = e.get("isSidechain").and_then(|v| v.as_bool()).unwrap_or(false);
        if sidechain {
            continue;
        }
        if etype == "assistant" {
            let msg = e.get("message");
            if model.is_empty() {
                if let Some(m) = msg.and_then(|m| m.get("model")).and_then(|v| v.as_str()) {
                    if m != "<synthetic>" {
                        model = m.to_string();
                    }
                }
            }
            if last_assistant.is_empty() {
                let text = extract_claude_text(msg.and_then(|m| m.get("content")));
                if !text.is_empty() {
                    last_assistant = text;
                }
            }
        } else if etype == "user" && last_user.is_empty() {
            let text = extract_claude_text(e.get("message").and_then(|m| m.get("content")));
            if !text.is_empty() && !text.trim_start().starts_with("<local-command") {
                last_user = text;
            }
        }
    }

    if let Some(last) = entries.last() {
        let etype = last.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if etype == "assistant" {
            let stop_reason = last
                .get("message")
                .and_then(|m| m.get("stop_reason"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if stop_reason == "tool_use" {
                status = AgentStatus::Running;
            } else if stop_reason.is_empty() {
                status = AgentStatus::Running;
            } else if last_assistant.trim_end().ends_with('?') {
                status = AgentStatus::NeedsInput;
            }
        } else if etype == "user" || etype == "api-request" {
            status = AgentStatus::Running;
        }
    }

    let now_ms = chrono::Utc::now().timestamp_millis();
    if status == AgentStatus::Running && now_ms - mtime_ms > 180_000 {
        status = AgentStatus::Idle;
    }

    let project_name = Path::new(&cwd)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Claude".to_string());

    let resolved_title = if !title.is_empty() {
        title
    } else if !last_user.is_empty() {
        last_user.chars().take(60).collect()
    } else {
        project_name.clone()
    };

    let detail = if !last_assistant.is_empty() {
        last_assistant.chars().take(160).collect()
    } else if !last_user.is_empty() {
        last_user.chars().take(160).collect()
    } else {
        "Session ready".to_string()
    };

    Some(AgentSession {
        id: format!("claude_{raw_id}"),
        raw_id,
        source: AgentSource::Claude,
        title: resolved_title,
        project_name,
        cwd,
        status,
        detail,
        model: if model.is_empty() {
            "claude".to_string()
        } else {
            model
        },
        updated_ms: mtime_ms,
        file_path: Some(path.to_string_lossy().to_string()),
    })
}

pub fn read_claude_messages(path: &Path, limit: usize) -> Vec<AgentMessage> {
    let lines = read_tail_lines(path, 1024 * 1024);
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let Ok(e) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if e.get("isSidechain").and_then(|v| v.as_bool()).unwrap_or(false)
            || e.get("isMeta").and_then(|v| v.as_bool()).unwrap_or(false)
        {
            continue;
        }
        let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if etype != "user" && etype != "assistant" {
            continue;
        }
        let text = extract_claude_text(e.get("message").and_then(|m| m.get("content")));
        if text.is_empty() || text.trim_start().starts_with("<local-command") {
            continue;
        }
        out.push(AgentMessage {
            id: format!("{etype}_{idx}"),
            is_user: etype == "user",
            text,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        });
    }
    if out.len() > limit {
        out.split_off(out.len() - limit)
    } else {
        out
    }
}

pub fn read_antigravity_messages(path: &Path, limit: usize) -> Vec<AgentMessage> {
    if path.extension().and_then(|s| s.to_str()) == Some("md") {
        if let Ok(text) = fs::read_to_string(path) {
            if !text.trim().is_empty() {
                return vec![AgentMessage {
                    id: "ag_task".to_string(),
                    is_user: false,
                    text,
                    timestamp_ms: file_mtime_ms(path),
                }];
            }
        }
        return Vec::new();
    }

    let lines = read_tail_lines(path, 512 * 1024);
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let Ok(e) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let text = e
            .get("text")
            .or_else(|| e.get("content"))
            .or_else(|| e.get("user_input"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        out.push(AgentMessage {
            id: format!("ag_{idx}"),
            is_user: etype == "user" || etype == "USER_INPUT",
            text,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        });
    }
    if out.len() > limit {
        out.split_off(out.len() - limit)
    } else {
        out
    }
}
