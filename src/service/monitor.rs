use crate::helper::cache::TtlCache;
use crate::model::types::{AntigravityTokenStats, SystemStats};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use sysinfo::System;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const DEFAULT_CONTEXT_LIMIT_TOKENS: u64 = 1_048_576;

#[derive(Debug, Clone)]
struct GpuSnapshot {
    usage: f32,
    model: String,
    memory_used_gb: f64,
    memory_total_gb: f64,
}

pub struct MonitorService {
    sys: Mutex<System>,
    cache: TtlCache<SystemStats>,
    agy_cache: TtlCache<AntigravityTokenStats>,
    gpu_snapshot: Arc<Mutex<Option<GpuSnapshot>>>,
    gpu_in_flight: Arc<AtomicBool>,
    gpu_unavailable: Arc<AtomicBool>,
    gpu_last_fetch: Arc<Mutex<Option<Instant>>>,
}

impl MonitorService {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let svc = Self {
            sys: Mutex::new(sys),
            cache: TtlCache::new(),
            agy_cache: TtlCache::new(),
            gpu_snapshot: Arc::new(Mutex::new(None)),
            gpu_in_flight: Arc::new(AtomicBool::new(false)),
            gpu_unavailable: Arc::new(AtomicBool::new(false)),
            gpu_last_fetch: Arc::new(Mutex::new(None)),
        };
        svc.trigger_gpu_refresh(false);
        svc
    }

    fn trigger_gpu_refresh(&self, force_refresh: bool) {
        if !force_refresh {
            let cooldown = if self.gpu_unavailable.load(Ordering::Relaxed) {
                Duration::from_secs(30)
            } else {
                Duration::from_millis(2200)
            };
            if let Ok(guard) = self.gpu_last_fetch.lock() {
                if let Some(last) = *guard {
                    if last.elapsed() < cooldown {
                        return;
                    }
                }
            }
        }

        if self
            .gpu_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        let snapshot = Arc::clone(&self.gpu_snapshot);
        let in_flight = Arc::clone(&self.gpu_in_flight);
        let unavailable = Arc::clone(&self.gpu_unavailable);
        let last_fetch = Arc::clone(&self.gpu_last_fetch);

        std::thread::spawn(move || {
            let result = query_nvidia_smi();
            if let Ok(mut guard) = snapshot.lock() {
                match result {
                    Some(gpu) => {
                        unavailable.store(false, Ordering::Relaxed);
                        *guard = Some(gpu);
                    }
                    None => {
                        unavailable.store(true, Ordering::Relaxed);
                    }
                }
            }
            if let Ok(mut guard) = last_fetch.lock() {
                *guard = Some(Instant::now());
            }
            in_flight.store(false, Ordering::Release);
        });
    }

    pub fn get_stats(&self, force_refresh: bool) -> SystemStats {
        self.trigger_gpu_refresh(force_refresh);

        let mut stats = self
            .cache
            .get_or_load("stats", Duration::from_millis(1200), force_refresh, || {
                let Ok(mut sys) = self.sys.lock() else {
                    return SystemStats::default();
                };
                sys.refresh_cpu_usage();
                sys.refresh_memory();

                let total_mem = sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
                let used_mem = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
                let mem_pct = if total_mem > 0.0 {
                    ((used_mem / total_mem) * 100.0) as f32
                } else {
                    0.0
                };

                let cpu_model = sys
                    .cpus()
                    .first()
                    .map(|c| c.brand().trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "CPU".to_string());

                SystemStats {
                    cpu_usage: sys.global_cpu_usage(),
                    cpu_model,
                    cpu_cores: sys.cpus().len(),
                    total_memory_gb: total_mem,
                    used_memory_gb: used_mem,
                    memory_usage_pct: mem_pct,
                    host_name: System::host_name().unwrap_or_else(|| "Windows".to_string()),
                    os_name: System::long_os_version().unwrap_or_else(|| "Windows".to_string()),
                    uptime_secs: System::uptime(),
                    gpu_usage: None,
                    gpu_model: None,
                    gpu_memory_used_gb: None,
                    gpu_memory_total_gb: None,
                }
            });

        if let Ok(guard) = self.gpu_snapshot.lock() {
            if let Some(ref gpu) = *guard {
                stats.gpu_usage = Some(gpu.usage);
                stats.gpu_model = Some(gpu.model.clone());
                stats.gpu_memory_used_gb = Some(gpu.memory_used_gb);
                stats.gpu_memory_total_gb = Some(gpu.memory_total_gb);
            }
        }

        stats
    }

    pub fn get_antigravity_tokens(&self, force_refresh: bool) -> AntigravityTokenStats {
        self.agy_cache.get_or_load(
            "agy_tokens",
            Duration::from_millis(2000),
            force_refresh,
            read_antigravity_tokens,
        )
    }
}

fn query_nvidia_smi() -> Option<GpuSnapshot> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,utilization.gpu,memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout.lines().find(|l| !l.trim().is_empty())?;
    let parts: Vec<&str> = first_line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 4 {
        return None;
    }

    let model = parts[0].to_string();
    let usage = parts[1].parse::<f32>().ok()?.clamp(0.0, 100.0);
    let used_mib = parts[2].parse::<f64>().unwrap_or(0.0);
    let total_mib = parts[3].parse::<f64>().unwrap_or(0.0);

    Some(GpuSnapshot {
        usage,
        model,
        memory_used_gb: (used_mib / 1024.0 * 10.0).round() / 10.0,
        memory_total_gb: (total_mib / 1024.0 * 10.0).round() / 10.0,
    })
}

fn format_model_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Unknown Model".to_string();
    }
    let mut parts: Vec<String> = trimmed
        .split(|c| c == '-' || c == '_')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    let mut suffix = String::new();
    if parts.len() > 1 {
        if let Some(last) = parts.last() {
            let lower = last.to_ascii_lowercase();
            if matches!(lower.as_str(), "low" | "medium" | "high" | "minimal") {
                let tier = parts.pop().unwrap();
                let mut chars = tier.chars();
                if let Some(first) = chars.next() {
                    suffix = format!(
                        " ({}{})",
                        first.to_ascii_uppercase(),
                        chars.as_str().to_ascii_lowercase()
                    );
                }
            }
        }
    }

    let main = parts
        .into_iter()
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                Some(c) if c.is_ascii_digit() => p,
                Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                None => p,
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    format!("{main}{suffix}")
}

fn read_antigravity_tokens() -> AntigravityTokenStats {
    let Some(home) = dirs::home_dir() else {
        return AntigravityTokenStats {
            token_limit: DEFAULT_CONTEXT_LIMIT_TOKENS,
            model_name: "No Active Session".to_string(),
            ..Default::default()
        };
    };

    let candidate_dirs = [
        home.join(".gemini").join("antigravity").join("brain"),
        home.join(".gemini").join("antigravity-ide").join("brain"),
        home.join(".gemini").join("antigravity-cli").join("brain"),
    ];

    let mut latest: Option<(PathBuf, SystemTime)> = None;
    let mut active_sessions = 0usize;

    for brain_dir in candidate_dirs {
        let Ok(entries) = fs::read_dir(&brain_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let transcript = path
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            let Ok(meta) = fs::metadata(&transcript) else {
                continue;
            };
            active_sessions += 1;
            if let Ok(mtime) = meta.modified() {
                let is_newer = latest
                    .as_ref()
                    .map(|(_, prev)| mtime > *prev)
                    .unwrap_or(true);
                if is_newer {
                    latest = Some((transcript, mtime));
                }
            }
        }
    }

    let mut context_tokens = 0u64;
    let mut prompt_tokens = 0u64;
    let mut cache_read_tokens = 0u64;
    let mut completion_tokens = 0u64;
    let mut latest_model = "No Active Session".to_string();
    let mut is_live = false;

    if let Some((path, _)) = latest {
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                if let Some(model) = obj.get("model").and_then(|v| v.as_str()) {
                    if !model.trim().is_empty() {
                        latest_model = format_model_name(model);
                        is_live = true;
                    }
                }
                let inp = obj.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let cache = obj
                    .get("cache_read_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let out = obj
                    .get("output_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if inp > 0 || cache > 0 || out > 0 {
                    prompt_tokens = prompt_tokens.saturating_add(inp);
                    cache_read_tokens = cache_read_tokens.saturating_add(cache);
                    completion_tokens = completion_tokens.saturating_add(out);
                    context_tokens = inp.saturating_add(cache).saturating_add(out);
                    is_live = true;
                }
            }
        }
    }

    AntigravityTokenStats {
        tokens_used: context_tokens,
        prompt_tokens,
        cache_read_tokens,
        completion_tokens,
        token_limit: DEFAULT_CONTEXT_LIMIT_TOKENS,
        model_name: latest_model,
        active_sessions,
        is_live,
    }
}
