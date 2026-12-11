use crate::helper::agent_parser::{
    file_mtime_ms, parse_claude_session, read_antigravity_messages, read_claude_messages,
};
use crate::model::types::{AgentMessage, AgentSession, AgentSource, AgentStatus};
use crate::service::agent_approvals::ApprovalService;
use crate::service::agent_usage::{
    compute_today_claude_usage, parse_claude_session_usage, DailyUsageSummary, SessionUsage,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

fn play_alert_chime() {
    #[cfg(windows)]
    unsafe {
        let _ = MessageBeep(0x0000_0040);
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReplyOptions {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub plan_mode: bool,
}

#[derive(Debug, Clone)]
pub struct TranscriptSearchHit {
    pub session_id: String,
    pub session_title: String,
    pub project_name: String,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct SkillCommand {
    pub trigger: String,
    pub description: String,
    pub is_builtin: bool,
}

#[derive(Debug, Clone)]
struct QueuedReply {
    prompt: String,
    attachments: Vec<String>,
    opts: ReplyOptions,
}

pub struct AgentHudService {
    pub approvals: Arc<ApprovalService>,
    last_sessions: Arc<Mutex<Vec<AgentSession>>>,
    last_sessions_at: Arc<Mutex<Option<Instant>>>,
    sessions_in_flight: Arc<AtomicBool>,
    prev_statuses: Arc<Mutex<HashMap<String, AgentStatus>>>,
    last_alert: Arc<Mutex<Option<String>>>,
    last_messages: Arc<Mutex<HashMap<String, (Vec<AgentMessage>, Instant)>>>,
    messages_in_flight: Arc<Mutex<HashSet<String>>>,
    pending_messages: Arc<Mutex<HashMap<String, Vec<AgentMessage>>>>,
    replying_ids: Arc<Mutex<HashSet<String>>>,
    active_pids: Arc<Mutex<HashMap<String, u32>>>,
    stopped_ids: Arc<Mutex<HashSet<String>>>,
    queued_replies: Arc<Mutex<HashMap<String, Vec<QueuedReply>>>>,
    session_usage: Arc<Mutex<HashMap<String, (SessionUsage, Instant)>>>,
    daily_usage: Arc<Mutex<(DailyUsageSummary, Option<Instant>)>>,
    daily_in_flight: Arc<AtomicBool>,
    notes: Arc<Mutex<HashMap<String, Vec<String>>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

fn notes_file_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("aladen-hub-rust").join("agent-notes.json"))
}

pub fn resolve_claude_binary() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local").join("bin").join("claude.exe"));
            candidates.push(home.join(".local").join("bin").join("claude.cmd"));
            candidates.push(home.join(".claude").join("local").join("claude.exe"));
        }
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("Programs").join("claude").join("claude.exe"));
        }
        if let Some(roaming) = dirs::config_dir() {
            candidates.push(roaming.join("npm").join("claude.cmd"));
            candidates.push(roaming.join("npm").join("claude.exe"));
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                candidates.push(dir.join("claude.exe"));
                candidates.push(dir.join("claude.cmd"));
            }
        }
        for c in candidates {
            if c.is_file() {
                return c;
            }
        }
        std::path::PathBuf::from("claude")
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = dirs::home_dir() {
            let local_bin = home.join(".local").join("bin").join("claude");
            if local_bin.is_file() {
                return local_bin;
            }
        }
        std::path::PathBuf::from("claude")
    }
}

impl AgentHudService {
    pub fn new() -> Self {
        let loaded_notes = notes_file_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<HashMap<String, Vec<String>>>(&s).ok())
            .unwrap_or_default();

        Self {
            approvals: Arc::new(ApprovalService::new()),
            last_sessions: Arc::new(Mutex::new(Vec::new())),
            last_sessions_at: Arc::new(Mutex::new(None)),
            sessions_in_flight: Arc::new(AtomicBool::new(false)),
            prev_statuses: Arc::new(Mutex::new(HashMap::new())),
            last_alert: Arc::new(Mutex::new(None)),
            last_messages: Arc::new(Mutex::new(HashMap::new())),
            messages_in_flight: Arc::new(Mutex::new(HashSet::new())),
            pending_messages: Arc::new(Mutex::new(HashMap::new())),
            replying_ids: Arc::new(Mutex::new(HashSet::new())),
            active_pids: Arc::new(Mutex::new(HashMap::new())),
            stopped_ids: Arc::new(Mutex::new(HashSet::new())),
            queued_replies: Arc::new(Mutex::new(HashMap::new())),
            session_usage: Arc::new(Mutex::new(HashMap::new())),
            daily_usage: Arc::new(Mutex::new((DailyUsageSummary::default(), None))),
            daily_in_flight: Arc::new(AtomicBool::new(false)),
            notes: Arc::new(Mutex::new(loaded_notes)),
            last_error: Arc::new(Mutex::new(None)),
        }
    }

    pub fn take_last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|mut g| g.take())
    }

    pub fn take_alert(&self) -> Option<String> {
        self.last_alert.lock().ok().and_then(|mut g| g.take())
    }

    pub fn is_replying(&self, session_id: &str) -> bool {
        self.replying_ids
            .lock()
            .map(|g| g.contains(session_id))
            .unwrap_or(false)
    }

    pub fn queued_count(&self, session_id: &str) -> usize {
        self.queued_replies
            .lock()
            .ok()
            .and_then(|g| g.get(session_id).map(|v| v.len()))
            .unwrap_or(0)
    }

    pub fn clear_queue(&self, session_id: &str) {
        if let Ok(mut g) = self.queued_replies.lock() {
            g.remove(session_id);
        }
    }

    pub fn list_notes(&self, session_id: &str) -> Vec<String> {
        self.notes
            .lock()
            .ok()
            .and_then(|g| g.get(session_id).cloned())
            .unwrap_or_default()
    }

    pub fn add_note(&self, session_id: &str, text: String) {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut g) = self.notes.lock() {
            g.entry(session_id.to_string()).or_default().push(trimmed);
            Self::persist_notes(&g);
        }
    }

    pub fn remove_note(&self, session_id: &str, idx: usize) {
        if let Ok(mut g) = self.notes.lock() {
            if let Some(list) = g.get_mut(session_id) {
                if idx < list.len() {
                    list.remove(idx);
                    Self::persist_notes(&g);
                }
            }
        }
    }

    fn persist_notes(map: &HashMap<String, Vec<String>>) {
        if let Some(p) = notes_file_path() {
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(map) {
                let _ = fs::write(p, json);
            }
        }
    }

    pub fn get_session_usage(&self, session: &AgentSession) -> SessionUsage {
        if session.source != AgentSource::Claude {
            return SessionUsage::default();
        }
        let cached = self.session_usage.lock().ok().and_then(|g| {
            g.get(&session.id).and_then(|(u, ts)| {
                if ts.elapsed() < Duration::from_secs(4) {
                    Some(u.clone())
                } else {
                    None
                }
            })
        });
        if let Some(u) = cached {
            return u;
        }
        if let Some(ref fp) = session.file_path {
            let u = parse_claude_session_usage(Path::new(fp));
            if let Ok(mut g) = self.session_usage.lock() {
                g.insert(session.id.clone(), (u.clone(), Instant::now()));
            }
            return u;
        }
        SessionUsage::default()
    }

    pub fn get_daily_usage(&self) -> DailyUsageSummary {
        let (cached, stale) = self
            .daily_usage
            .lock()
            .ok()
            .map(|g| {
                let is_stale = g
                    .1
                    .map(|ts| ts.elapsed() >= Duration::from_secs(30))
                    .unwrap_or(true);
                (g.0.clone(), is_stale)
            })
            .unwrap_or_else(|| (DailyUsageSummary::default(), true));

        if stale
            && self
                .daily_in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let daily = Arc::clone(&self.daily_usage);
            let inflight = Arc::clone(&self.daily_in_flight);
            std::thread::spawn(move || {
                let summary = dirs::home_dir()
                    .map(|h| compute_today_claude_usage(&h))
                    .unwrap_or_default();
                if let Ok(mut g) = daily.lock() {
                    *g = (summary, Some(Instant::now()));
                }
                inflight.store(false, Ordering::Release);
            });
        }
        cached
    }

    pub fn list_skills(&self, cwd: &str) -> Vec<SkillCommand> {
        let mut out = vec![
            SkillCommand {
                trigger: "/handoff".into(),
                description: "Summarize this chat & open a fresh session".into(),
                is_builtin: true,
            },
            SkillCommand {
                trigger: "/plan".into(),
                description: "Toggle Plan Mode for next message".into(),
                is_builtin: true,
            },
            SkillCommand {
                trigger: "/stop".into(),
                description: "Stop the running agent reply".into(),
                is_builtin: true,
            },
            SkillCommand {
                trigger: "/export".into(),
                description: "Export conversation to Markdown".into(),
                is_builtin: true,
            },
        ];

        let mut skill_roots: Vec<PathBuf> = Vec::new();
        if let Some(home) = dirs::home_dir() {
            skill_roots.push(home.join(".claude").join("skills"));
        }
        if !cwd.is_empty() {
            skill_roots.push(Path::new(cwd).join(".claude").join("skills"));
        }
        let mut seen: HashSet<String> = out.iter().map(|s| s.trigger.clone()).collect();
        for root in skill_roots {
            if let Ok(rd) = fs::read_dir(&root) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().to_string();
                    let trigger = format!("/{name}");
                    if !seen.insert(trigger.clone()) {
                        continue;
                    }
                    let desc = fs::read_to_string(p.join("SKILL.md"))
                        .ok()
                        .and_then(|raw| {
                            raw.lines()
                                .find(|l| l.starts_with("description:"))
                                .map(|l| l.trim_start_matches("description:").trim().trim_matches('"').to_string())
                        })
                        .unwrap_or_else(|| "Custom skill".to_string());
                    out.push(SkillCommand {
                        trigger,
                        description: desc,
                        is_builtin: false,
                    });
                }
            }
        }
        out
    }

    pub fn search_all_transcripts(&self, query: &str) -> Vec<TranscriptSearchHit> {
        let q = query.trim().to_lowercase();
        if q.len() < 2 {
            return Vec::new();
        }
        let sessions = self.list_sessions(false);
        let mut hits = Vec::new();
        for s in sessions {
            let Some(ref fp) = s.file_path else {
                continue;
            };
            let Ok(raw) = fs::read_to_string(fp) else {
                continue;
            };
            if let Some(pos) = raw.to_lowercase().find(&q) {
                let start = raw[..pos].char_indices().rev().nth(40).map(|(i, _)| i).unwrap_or(0);
                let end = raw[pos..]
                    .char_indices()
                    .nth(90)
                    .map(|(i, _)| pos + i)
                    .unwrap_or(raw.len());
                let snippet = raw[start..end].replace(['\n', '\r'], " ");
                hits.push(TranscriptSearchHit {
                    session_id: s.id,
                    session_title: s.title,
                    project_name: s.project_name,
                    snippet,
                });
                if hits.len() >= 15 {
                    break;
                }
            }
        }
        hits
    }

    pub fn export_session_markdown(&self, session: &AgentSession) -> String {
        let msgs = self.get_messages(session, false);
        let mut md = format!(
            "# {}\n\n- **Source**: {}\n- **Project**: {}\n- **Model**: {}\n- **Workspace**: `{}`\n\n---\n\n",
            session.title,
            session.source.label(),
            session.project_name,
            session.model,
            session.cwd
        );
        for m in msgs {
            let who = if m.is_user {
                "You"
            } else {
                session.source.label()
            };
            md.push_str(&format!("### {who}\n\n{}\n\n---\n\n", m.text.trim()));
        }
        md
    }

    fn scan_claude(home: &Path, cutoff_ms: i64) -> Vec<AgentSession> {
        let root = home.join(".claude").join("projects");
        if !root.exists() {
            return Vec::new();
        }
        let mut files: Vec<(PathBuf, i64)> = Vec::new();
        if let Ok(dirs) = fs::read_dir(&root) {
            for proj in dirs.flatten() {
                let p = proj.path();
                if p.is_dir() {
                    if let Ok(entries) = fs::read_dir(&p) {
                        for item in entries.flatten() {
                            let fp = item.path();
                            if fp.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                                let mtime = file_mtime_ms(&fp);
                                if mtime > cutoff_ms {
                                    files.push((fp, mtime));
                                }
                            }
                        }
                    }
                }
            }
        }
        files.sort_by(|a, b| b.1.cmp(&a.1));
        files
            .into_iter()
            .take(12)
            .filter_map(|(p, m)| parse_claude_session(&p, m))
            .collect()
    }

    fn scan_antigravity(home: &Path, cutoff_ms: i64) -> Vec<AgentSession> {
        let mut out = Vec::new();
        for dir_name in ["antigravity", "antigravity-ide", "antigravity-cli"] {
            let brain = home.join(".gemini").join(dir_name).join("brain");
            if !brain.exists() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&brain) {
                for entry in entries.flatten() {
                    let conv = entry.path();
                    if !conv.is_dir() {
                        continue;
                    }
                    let id = entry.file_name().to_string_lossy().to_string();
                    let transcript = conv.join(".system_generated").join("logs").join("transcript.jsonl");
                    let task = conv.join("task.md");
                    let mtime = file_mtime_ms(&transcript).max(file_mtime_ms(&task));
                    if mtime <= cutoff_ms {
                        continue;
                    }
                    let title = fs::read_to_string(&task)
                        .ok()
                        .and_then(|t| {
                            t.lines()
                                .find(|l| l.starts_with("# "))
                                .map(|l| l.trim_start_matches("# ").trim().to_string())
                        })
                        .unwrap_or_else(|| format!("Antigravity {}", &id.chars().take(8).collect::<String>()));

                    let age = chrono::Utc::now().timestamp_millis() - mtime;
                    let status = if age < 20_000 {
                        AgentStatus::Running
                    } else {
                        AgentStatus::Idle
                    };

                    out.push(AgentSession {
                        id: format!("antigravity_{id}"),
                        raw_id: id,
                        source: AgentSource::Antigravity,
                        title,
                        project_name: "Antigravity".to_string(),
                        cwd: conv.to_string_lossy().to_string(),
                        status,
                        detail: conv.to_string_lossy().to_string(),
                        model: "antigravity".to_string(),
                        updated_ms: mtime,
                        file_path: Some(
                            if transcript.exists() { transcript } else { task }
                                .to_string_lossy()
                                .to_string(),
                        ),
                    });
                }
            }
        }
        out
    }

    fn scan_opencode(home: &Path, cutoff_ms: i64) -> Vec<AgentSession> {
        let cfg_path = home.join(".local").join("state").join("opencode").join("service.json");
        let Ok(raw) = fs::read_to_string(&cfg_path) else {
            return Vec::new();
        };
        let Ok(cfg) = serde_json::from_str::<Value>(&raw) else {
            return Vec::new();
        };
        let Some(url) = cfg.get("url").and_then(|v| v.as_str()) else {
            return Vec::new();
        };
        let base_url = url.trim_end_matches('/');
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(500))
            .timeout_read(Duration::from_millis(900))
            .build();
        let Ok(resp) = agent.get(&format!("{base_url}/session")).call() else {
            return Vec::new();
        };
        let Ok(rows) = resp.into_json::<Vec<Value>>() else {
            return Vec::new();
        };

        rows.into_iter()
            .filter_map(|row| {
                let raw_id = row.get("id")?.as_str()?.to_string();
                let updated = row
                    .get("time")
                    .and_then(|t| t.get("updated").or_else(|| t.get("created")))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if updated <= cutoff_ms {
                    return None;
                }
                let cwd = row
                    .get("directory")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let project_name = Path::new(&cwd)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "OpenCode".to_string());
                let title = row
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| project_name.clone());
                Some(AgentSession {
                    id: format!("opencode_{raw_id}"),
                    raw_id,
                    source: AgentSource::OpenCode,
                    title,
                    project_name,
                    cwd: cwd.clone(),
                    status: AgentStatus::Idle,
                    detail: cwd,
                    model: "opencode".to_string(),
                    updated_ms: updated,
                    file_path: None,
                })
            })
            .take(12)
            .collect()
    }

    pub fn list_sessions(&self, force_refresh: bool) -> Vec<AgentSession> {
        let stale = force_refresh
            || self
                .last_sessions_at
                .lock()
                .ok()
                .and_then(|g| *g)
                .map(|t| t.elapsed() >= Duration::from_secs(3))
                .unwrap_or(true);

        if stale
            && self
                .sessions_in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let last_sessions = Arc::clone(&self.last_sessions);
            let last_at = Arc::clone(&self.last_sessions_at);
            let in_flight = Arc::clone(&self.sessions_in_flight);
            let prev_statuses = Arc::clone(&self.prev_statuses);
            let last_alert = Arc::clone(&self.last_alert);
            let approvals = Arc::clone(&self.approvals);
            std::thread::spawn(move || {
                approvals.poll_opencode();
                let merged = if let Some(home) = dirs::home_dir() {
                    let cutoff = chrono::Utc::now().timestamp_millis() - (48 * 60 * 60 * 1000);
                    let mut m = Self::scan_claude(&home, cutoff);
                    m.extend(Self::scan_antigravity(&home, cutoff));
                    m.extend(Self::scan_opencode(&home, cutoff));
                    m.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
                    m
                } else {
                    Vec::new()
                };
                if let Ok(mut prev) = prev_statuses.lock() {
                    let had_prev = !prev.is_empty();
                    for s in &merged {
                        if had_prev {
                            if let Some(&old) = prev.get(&s.id) {
                                if old == AgentStatus::Running && s.status == AgentStatus::Idle {
                                    play_alert_chime();
                                    if let Ok(mut al) = last_alert.lock() {
                                        *al = Some(format!("{} finished: {}", s.source.label(), s.project_name));
                                    }
                                } else if old != AgentStatus::NeedsInput
                                    && s.status == AgentStatus::NeedsInput
                                {
                                    play_alert_chime();
                                    if let Ok(mut al) = last_alert.lock() {
                                        *al = Some(format!("{} needs input: {}", s.source.label(), s.project_name));
                                    }
                                }
                            }
                        }
                        prev.insert(s.id.clone(), s.status);
                    }
                }
                if let Ok(mut g) = last_sessions.lock() {
                    *g = merged;
                }
                if let Ok(mut t) = last_at.lock() {
                    *t = Some(Instant::now());
                }
                in_flight.store(false, Ordering::Release);
            });
        }

        let mut sessions = self.last_sessions.lock().map(|g| g.clone()).unwrap_or_default();
        if let Ok(replying) = self.replying_ids.lock() {
            for s in &mut sessions {
                if replying.contains(&s.id) {
                    s.status = AgentStatus::Running;
                }
            }
        }
        sessions
    }

    pub fn get_messages(&self, session: &AgentSession, force_refresh: bool) -> Vec<AgentMessage> {
        let (cached_list, stale) = self
            .last_messages
            .lock()
            .ok()
            .and_then(|g| {
                g.get(&session.id)
                    .map(|(msgs, ts)| (msgs.clone(), force_refresh || ts.elapsed() >= Duration::from_secs(2)))
            })
            .unwrap_or_else(|| (Vec::new(), true));

        if stale {
            let mut should_spawn = false;
            if let Ok(mut inflight) = self.messages_in_flight.lock() {
                if inflight.insert(session.id.clone()) {
                    should_spawn = true;
                }
            }
            if should_spawn {
                let sid = session.id.clone();
                let source = session.source;
                let file_path = session.file_path.clone();
                let last_msgs = Arc::clone(&self.last_messages);
                let inflight = Arc::clone(&self.messages_in_flight);
                std::thread::spawn(move || {
                    let loaded = match file_path {
                        Some(fp) => {
                            let path = Path::new(&fp);
                            match source {
                                AgentSource::Claude => read_claude_messages(path, 50),
                                AgentSource::Antigravity => read_antigravity_messages(path, 50),
                                AgentSource::OpenCode => Vec::new(),
                            }
                        }
                        None => Vec::new(),
                    };
                    if let Ok(mut g) = last_msgs.lock() {
                        g.insert(sid.clone(), (loaded, Instant::now()));
                    }
                    if let Ok(mut f) = inflight.lock() {
                        f.remove(&sid);
                    }
                });
            }
        }

        let mut list = cached_list;
        if let Ok(mut guard) = self.pending_messages.lock() {
            if let Some(pending) = guard.get_mut(&session.id) {
                let recent_user_texts: HashSet<String> = list
                    .iter()
                    .rev()
                    .take(10)
                    .filter(|m| m.is_user)
                    .map(|m| m.text.trim().to_string())
                    .collect();
                pending.retain(|pm| !recent_user_texts.contains(pm.text.trim()));
                list.extend(pending.iter().cloned());
            }
        }
        list
    }

    pub fn open_folder(&self, cwd: &str) {
        if !cwd.is_empty() && Path::new(cwd).exists() {
            let _ = Command::new("explorer.exe").arg(cwd).spawn();
        }
    }

    pub fn stop_session(&self, session: &AgentSession) -> Result<(), String> {
        if let Ok(mut st) = self.stopped_ids.lock() {
            st.insert(session.id.clone());
        }
        self.clear_queue(&session.id);

        if session.source == AgentSource::OpenCode {
            let cfg_path = dirs::home_dir()
                .unwrap_or_default()
                .join(".local")
                .join("state")
                .join("opencode")
                .join("service.json");
            if let Some(url) = fs::read_to_string(&cfg_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
            {
                let ep = format!(
                    "{}/session/{}/abort",
                    url.trim_end_matches('/'),
                    session.raw_id
                );
                let _ = ureq::post(&ep).call();
            }
            return Ok(());
        }

        let pid = self
            .active_pids
            .lock()
            .ok()
            .and_then(|mut g| g.remove(&session.id));
        if let Some(pid) = pid {
            #[cfg(windows)]
            {
                let mut cmd = Command::new("taskkill");
                cmd.args(["/F", "/T", "/PID", &pid.to_string()])
                    .creation_flags(CREATE_NO_WINDOW);
                let _ = cmd.output();
            }
            #[cfg(not(windows))]
            {
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
            }
            Ok(())
        } else {
            Err("No active reply process to stop".into())
        }
    }

    pub fn start_new_chat(
        &self,
        source: AgentSource,
        cwd: &str,
        prompt: &str,
        opts: ReplyOptions,
    ) -> Result<(), String> {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Enter a prompt to start a new chat".into());
        }
        let cwd = cwd.trim().to_string();
        let last_sessions_at = Arc::clone(&self.last_sessions_at);
        let last_err = Arc::clone(&self.last_error);

        std::thread::spawn(move || {
            let res: Result<(), String> = match source {
                AgentSource::Claude => {
                    let claude_bin = resolve_claude_binary();
                    let mut cmd = Command::new(&claude_bin);
                    cmd.args(["-p", &prompt]);
                    if let Some(ref m) = opts.model {
                        if !m.is_empty() {
                            cmd.args(["--model", m]);
                        }
                    }
                    if opts.plan_mode {
                        cmd.args(["--permission-mode", "plan"]);
                    }
                    if !cwd.is_empty() && Path::new(&cwd).exists() {
                        cmd.current_dir(&cwd);
                    }
                    #[cfg(windows)]
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    match cmd.output() {
                        Ok(o) if o.status.success() => Ok(()),
                        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                        Err(e) => Err(e.to_string()),
                    }
                }
                AgentSource::OpenCode => {
                    let cfg_path = dirs::home_dir()
                        .unwrap_or_default()
                        .join(".local")
                        .join("state")
                        .join("opencode")
                        .join("service.json");
                    match fs::read_to_string(&cfg_path)
                        .ok()
                        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                        .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
                    {
                        Some(url) => {
                            let base = url.trim_end_matches('/');
                            match ureq::post(&format!("{base}/session"))
                                .set("Content-Type", "application/json")
                                .send_json(json!({}))
                                .ok()
                                .and_then(|r| r.into_json::<Value>().ok())
                                .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(str::to_string))
                            {
                                Some(new_id) => ureq::post(&format!("{base}/session/{new_id}/prompt_async"))
                                    .set("Content-Type", "application/json")
                                    .send_json(json!({ "parts": [{ "type": "text", "text": prompt }] }))
                                    .map(|_| ())
                                    .map_err(|e| e.to_string()),
                                None => Err("Failed to create OpenCode session".into()),
                            }
                        }
                        None => Err("OpenCode service is not running".into()),
                    }
                }
                AgentSource::Antigravity => Err("Antigravity sessions cannot be started here".into()),
            };
            if let Err(err) = res {
                if let Ok(mut e) = last_err.lock() {
                    *e = Some(err);
                }
            }
            if let Ok(mut t) = last_sessions_at.lock() {
                *t = None;
            }
        });
        Ok(())
    }

    pub fn handoff_session(&self, session: &AgentSession) -> Result<(), String> {
        let msgs = self.get_messages(session, false);
        let mut excerpt = String::new();
        for m in msgs.iter().rev().take(16).rev() {
            let who = if m.is_user { "User" } else { "Assistant" };
            excerpt.push_str(&format!("{who}: {}\n\n", m.text.chars().take(500).collect::<String>()));
        }
        let cwd = session.cwd.clone();
        let last_sessions_at = Arc::clone(&self.last_sessions_at);
        let last_err = Arc::clone(&self.last_error);
        let last_alert = Arc::clone(&self.last_alert);

        std::thread::spawn(move || {
            let claude_bin = resolve_claude_binary();
            let sum_prompt = format!(
                "Write a concise hand-off briefing (goal, completed work, key files, next steps) so a fresh chat can seamlessly continue:\n\n{excerpt}"
            );
            let mut sum_cmd = Command::new(&claude_bin);
            sum_cmd
                .args(["-p", &sum_prompt, "--model", "haiku"])
                .current_dir(std::env::temp_dir());
            #[cfg(windows)]
            sum_cmd.creation_flags(CREATE_NO_WINDOW);

            let note = match sum_cmd.output() {
                Ok(o) if o.status.success() => {
                    String::from_utf8_lossy(&o.stdout).trim().to_string()
                }
                Ok(o) => {
                    if let Ok(mut e) = last_err.lock() {
                        *e = Some(String::from_utf8_lossy(&o.stderr).trim().to_string());
                    }
                    return;
                }
                Err(e) => {
                    if let Ok(mut le) = last_err.lock() {
                        *le = Some(e.to_string());
                    }
                    return;
                }
            };

            let mut new_cmd = Command::new(&claude_bin);
            new_cmd.args([
                "-p",
                &format!("Continuing from hand-off summary — acknowledge and wait for my next instruction:\n\n{note}"),
            ]);
            if !cwd.is_empty() && Path::new(&cwd).exists() {
                new_cmd.current_dir(&cwd);
            }
            #[cfg(windows)]
            new_cmd.creation_flags(CREATE_NO_WINDOW);
            match new_cmd.output() {
                Ok(o) if o.status.success() => {
                    if let Ok(mut al) = last_alert.lock() {
                        *al = Some("Hand-off complete — fresh session created".into());
                    }
                }
                Ok(o) => {
                    if let Ok(mut e) = last_err.lock() {
                        *e = Some(String::from_utf8_lossy(&o.stderr).trim().to_string());
                    }
                }
                Err(e) => {
                    if let Ok(mut le) = last_err.lock() {
                        *le = Some(e.to_string());
                    }
                }
            }
            if let Ok(mut t) = last_sessions_at.lock() {
                *t = None;
            }
        });
        Ok(())
    }

    pub fn reply_async(
        &self,
        session: &AgentSession,
        prompt: &str,
        attachment_paths: &[String],
        opts: ReplyOptions,
    ) -> Result<bool, String> {
        if session.source == AgentSource::Antigravity {
            return Err("Antigravity sessions are read-only in Agent HUD".into());
        }
        let mut full_prompt = prompt.trim().to_string();
        if !attachment_paths.is_empty() {
            full_prompt.push_str("\n\n[Attached files — inspect with your file/image tools]\n");
            for p in attachment_paths {
                full_prompt.push_str(&format!("- {p}\n"));
            }
        }
        let final_prompt = full_prompt.trim().to_string();
        if final_prompt.is_empty() {
            return Err("Empty message".into());
        }

        // If already replying to this session, enqueue and auto-send when current turn finishes
        if self.is_replying(&session.id) {
            if let Ok(mut q) = self.queued_replies.lock() {
                q.entry(session.id.clone()).or_default().push(QueuedReply {
                    prompt: prompt.to_string(),
                    attachments: attachment_paths.to_vec(),
                    opts,
                });
            }
            return Ok(true); // queued
        }

        self.spawn_reply_worker(session.clone(), final_prompt, opts);
        Ok(false) // sent immediately
    }

    fn spawn_reply_worker(
        &self,
        session: AgentSession,
        final_prompt: String,
        opts: ReplyOptions,
    ) {
        let sid = session.id.clone();
        let raw_id = session.raw_id.clone();
        let cwd = session.cwd.clone();
        let source = session.source;

        if let Ok(mut st) = self.stopped_ids.lock() {
            st.remove(&sid);
        }
        if let Ok(mut guard) = self.pending_messages.lock() {
            guard.entry(sid.clone()).or_default().push(AgentMessage {
                id: format!("local_{}", chrono::Utc::now().timestamp_millis()),
                is_user: true,
                text: final_prompt.clone(),
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
            });
        }
        if let Ok(mut rep) = self.replying_ids.lock() {
            rep.insert(sid.clone());
        }

        let last_sessions_at = Arc::clone(&self.last_sessions_at);
        let last_msgs = Arc::clone(&self.last_messages);
        let pending_msgs = Arc::clone(&self.pending_messages);
        let replying = Arc::clone(&self.replying_ids);
        let active_pids = Arc::clone(&self.active_pids);
        let stopped_ids = Arc::clone(&self.stopped_ids);
        let queued = Arc::clone(&self.queued_replies);
        let last_err = Arc::clone(&self.last_error);

        std::thread::spawn(move || {
            let mut cur_prompt = final_prompt;
            let mut cur_opts = opts;
            loop {
                let res: Result<(), String> = match source {
                    AgentSource::Claude => {
                        let claude_bin = resolve_claude_binary();
                        let is_batch = claude_bin
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| {
                                e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat")
                            })
                            .unwrap_or(false);

                        let mut cmd = if cfg!(windows) && (is_batch || !claude_bin.is_file()) {
                            let mut c = Command::new("cmd.exe");
                            c.arg("/C")
                                .arg(&claude_bin)
                                .args(["-p", &cur_prompt, "--resume", &raw_id]);
                            c
                        } else {
                            let mut c = Command::new(&claude_bin);
                            c.args(["-p", &cur_prompt, "--resume", &raw_id]);
                            c
                        };
                        if let Some(ref m) = cur_opts.model {
                            if !m.is_empty() {
                                cmd.args(["--model", m]);
                            }
                        }
                        if let Some(ref eff) = cur_opts.effort {
                            if !eff.is_empty() {
                                cmd.args(["--effort", eff]);
                            }
                        }
                        if cur_opts.plan_mode {
                            cmd.args(["--permission-mode", "plan"]);
                        }
                        if !cwd.is_empty() && Path::new(&cwd).exists() {
                            cmd.current_dir(&cwd);
                        }
                        #[cfg(windows)]
                        cmd.creation_flags(CREATE_NO_WINDOW);
                        cmd.stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped());

                        match cmd.spawn() {
                            Ok(child) => {
                                let pid = child.id();
                                if let Ok(mut pmap) = active_pids.lock() {
                                    pmap.insert(sid.clone(), pid);
                                }
                                let out = child.wait_with_output();
                                if let Ok(mut pmap) = active_pids.lock() {
                                    pmap.remove(&sid);
                                }
                                match out {
                                    Ok(o) if o.status.success() => Ok(()),
                                    Ok(o) => {
                                        let was_stopped = stopped_ids
                                            .lock()
                                            .map(|g| g.contains(&sid))
                                            .unwrap_or(false);
                                        if was_stopped {
                                            Ok(())
                                        } else {
                                            let stderr =
                                                String::from_utf8_lossy(&o.stderr).trim().to_string();
                                            let stdout =
                                                String::from_utf8_lossy(&o.stdout).trim().to_string();
                                            Err(if !stderr.is_empty() { stderr } else { stdout })
                                        }
                                    }
                                    Err(e) => Err(e.to_string()),
                                }
                            }
                            Err(e) => Err(format!("Failed to run {}: {e}", claude_bin.display())),
                        }
                    }
                    AgentSource::OpenCode => {
                        let cfg_path = dirs::home_dir()
                            .unwrap_or_default()
                            .join(".local")
                            .join("state")
                            .join("opencode")
                            .join("service.json");
                        match fs::read_to_string(&cfg_path)
                            .ok()
                            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                            .and_then(|v| {
                                v.get("url").and_then(|u| u.as_str()).map(str::to_string)
                            }) {
                            Some(url) => {
                                let endpoint = format!(
                                    "{}/session/{}/prompt_async",
                                    url.trim_end_matches('/'),
                                    raw_id
                                );
                                match ureq::post(&endpoint)
                                    .set("Content-Type", "application/json")
                                    .send_json(
                                        json!({ "parts": [{ "type": "text", "text": cur_prompt }] }),
                                    ) {
                                    Ok(_) => Ok(()),
                                    Err(e) => Err(e.to_string()),
                                }
                            }
                            None => Err("OpenCode service is not running".into()),
                        }
                    }
                    AgentSource::Antigravity => Err("Read-only".into()),
                };

                if let Err(err) = res {
                    if let Ok(mut e) = last_err.lock() {
                        *e = Some(if err.is_empty() {
                            "Reply command failed".into()
                        } else {
                            err
                        });
                    }
                }
                if let Ok(mut t) = last_sessions_at.lock() {
                    *t = None;
                }
                if let Ok(mut m) = last_msgs.lock() {
                    m.remove(&sid);
                }

                let was_stopped = stopped_ids
                    .lock()
                    .map(|g| g.contains(&sid))
                    .unwrap_or(false);
                if was_stopped {
                    break;
                }

                // Pop next queued message if any
                let next_item = queued.lock().ok().and_then(|mut q| {
                    let list = q.get_mut(&sid)?;
                    if list.is_empty() {
                        None
                    } else {
                        Some(list.remove(0))
                    }
                });
                if let Some(next) = next_item {
                    let mut fp = next.prompt.trim().to_string();
                    if !next.attachments.is_empty() {
                        fp.push_str("\n\n[Attached files — inspect with your file/image tools]\n");
                        for p in &next.attachments {
                            fp.push_str(&format!("- {p}\n"));
                        }
                    }
                    cur_prompt = fp.trim().to_string();
                    cur_opts = next.opts;
                    if let Ok(mut guard) = pending_msgs.lock() {
                        guard.entry(sid.clone()).or_default().push(AgentMessage {
                            id: format!("local_{}", chrono::Utc::now().timestamp_millis()),
                            is_user: true,
                            text: cur_prompt.clone(),
                            timestamp_ms: chrono::Utc::now().timestamp_millis(),
                        });
                    }
                    continue;
                }
                break;
            }

            if let Ok(mut rep) = replying.lock() {
                rep.remove(&sid);
            }
        });
    }
}
