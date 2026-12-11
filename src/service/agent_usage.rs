use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct SessionUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_create_tokens: u64,
    pub context_tokens: u64,
    pub context_limit: u64,
    pub cost_usd: f64,
    pub edited_files: Vec<String>,
}

impl SessionUsage {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens + self.cache_read_tokens + self.cache_create_tokens
    }

    pub fn context_pct(&self) -> f32 {
        if self.context_limit == 0 {
            return 0.0_f32;
        }
        ((self.context_tokens as f64 / self.context_limit as f64) * 100.0).clamp(0.0, 100.0) as f32
    }
}

#[derive(Debug, Clone, Default)]
pub struct DailyUsageSummary {
    pub today_tokens: u64,
    pub today_cost_usd: f64,
    pub sessions_today: usize,
}

fn model_rates_per_mtok(model: &str) -> (f64, f64, f64, f64) {
    let m = model.to_lowercase();
    if m.contains("opus") {
        (15.0, 75.0, 1.5, 18.75)
    } else if m.contains("haiku") {
        (0.8, 4.0, 0.08, 1.0)
    } else {
        // Sonnet default
        (3.0, 15.0, 0.3, 3.75)
    }
}

pub fn parse_claude_session_usage(path: &Path) -> SessionUsage {
    let Ok(raw) = fs::read_to_string(path) else {
        return SessionUsage::default();
    };
    let mut usage = SessionUsage {
        context_limit: 200_000,
        ..Default::default()
    };
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut last_model = String::new();

    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(msg) = v.get("message") {
            if let Some(m) = msg.get("model").and_then(|x| x.as_str()) {
                last_model = m.to_string();
            }
            if let Some(u) = msg.get("usage") {
                let inp = u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                let out = u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                let cr = u
                    .get("cache_read_input_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                let cc = u
                    .get("cache_creation_input_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                usage.input_tokens += inp;
                usage.output_tokens += out;
                usage.cache_read_tokens += cr;
                usage.cache_create_tokens += cc;
                let turn_ctx = inp + cr + cc;
                if turn_ctx > 0 {
                    usage.context_tokens = turn_ctx;
                }
            }
            if let Some(arr) = msg.get("content").and_then(|c| c.as_array()) {
                for block in arr {
                    if block.get("type").and_then(|t| t.as_str()) == Some("tool_use") {
                        let name = block.get("name").and_then(|n| n.as_str()).unwrap_or("");
                        if matches!(
                            name,
                            "Edit"
                                | "MultiEdit"
                                | "Write"
                                | "NotebookEdit"
                                | "edit_file"
                                | "write_file"
                        ) {
                            if let Some(fp) = block
                                .get("input")
                                .and_then(|i| {
                                    i.get("file_path")
                                        .or_else(|| i.get("path"))
                                        .or_else(|| i.get("notebook_path"))
                                })
                                .and_then(|s| s.as_str())
                            {
                                if seen_files.insert(fp.to_string()) {
                                    usage.edited_files.push(fp.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let (r_in, r_out, r_cr, r_cc) = model_rates_per_mtok(&last_model);
    usage.cost_usd = (usage.input_tokens as f64 * r_in
        + usage.output_tokens as f64 * r_out
        + usage.cache_read_tokens as f64 * r_cr
        + usage.cache_create_tokens as f64 * r_cc)
        / 1_000_000.0;
    usage
}

pub fn compute_today_claude_usage(home: &Path) -> DailyUsageSummary {
    let root = home.join(".claude").join("projects");
    if !root.exists() {
        return DailyUsageSummary::default();
    }
    let start_of_day_ms = chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|ndt| ndt.and_local_timezone(chrono::Local).single())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or(0);

    let mut summary = DailyUsageSummary::default();
    if let Ok(projects) = fs::read_dir(&root) {
        for proj in projects.flatten() {
            if !proj.path().is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(proj.path()) {
                for entry in entries.flatten() {
                    let fp = entry.path();
                    if fp.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                        continue;
                    }
                    let mtime = fs::metadata(&fp)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    if mtime < start_of_day_ms {
                        continue;
                    }
                    let u = parse_claude_session_usage(&fp);
                    summary.today_tokens += u.total_tokens();
                    summary.today_cost_usd += u.cost_usd;
                    summary.sessions_today += 1;
                }
            }
        }
    }
    summary
}

pub fn format_tokens_short(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}
