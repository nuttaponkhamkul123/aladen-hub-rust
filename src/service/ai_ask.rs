use crate::model::types::LocalAiRuntime;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const EMBEDDED_ENDPOINT: &str = "embedded://qwen2.5-0.5b";
const EMBEDDED_MODEL_ID: &str = "onnx-community/Qwen2.5-0.5B-Instruct";

struct EmbeddedWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Drop for EmbeddedWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct AiAskService {
    cached_runtime: Arc<Mutex<(Option<LocalAiRuntime>, Option<Instant>)>>,
    detect_in_flight: Arc<AtomicBool>,
    detect_just_finished: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<String, String>>>>,
    group_busy: Arc<AtomicBool>,
    group_result: Arc<Mutex<Option<Result<Vec<(String, String)>, String>>>>,
    embedded_worker: Arc<Mutex<Option<EmbeddedWorker>>>,
}

fn embedded_cache_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("aladen-hub").join("hf-models"))
}

fn embedded_model_exists() -> bool {
    let Some(cache) = embedded_cache_dir() else {
        return false;
    };
    cache
        .join("onnx-community")
        .join("Qwen2.5-0.5B-Instruct")
        .is_dir()
}

fn find_transformers_pkg_dir() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.clone());
        if let Some(p) = cwd.parent() {
            roots.push(p.join("aladen-hub-main"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().take(5) {
            roots.push(anc.join("aladen-hub-main"));
        }
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(
            home.join("Desktop")
                .join("empty_space")
                .join("aladen-hub-main"),
        );
    }
    for root in roots {
        let pkg = root
            .join("node_modules")
            .join("@huggingface")
            .join("transformers");
        if pkg.is_dir() {
            return Some(pkg);
        }
    }
    None
}

fn ensure_worker_script() -> Result<PathBuf, String> {
    let dir = dirs::data_local_dir()
        .ok_or_else(|| "No local data dir".to_string())?
        .join("aladen-hub-rust");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let script_path = dir.join("qwen_worker.mjs");
    let script = r#"import { createRequire } from 'node:module';
import path from 'node:path';
import readline from 'node:readline';
import { pathToFileURL } from 'node:url';

const pkgDir = process.env.ALADEN_TRANSFORMERS_DIR;
const cacheDir = process.env.ALADEN_HF_CACHE_DIR;
const require = createRequire(import.meta.url);
const pkgJson = require(path.join(pkgDir, 'package.json'));
const entry = path.join(pkgDir, typeof pkgJson.exports?.['.'] === 'string'
  ? pkgJson.exports['.']
  : (pkgJson.exports?.['.']?.node?.import || pkgJson.exports?.['.']?.import || pkgJson.main || 'src/transformers.js'));

const transformers = await import(pathToFileURL(entry).href);
transformers.env.cacheDir = cacheDir;
transformers.env.allowLocalModels = true;
transformers.env.allowRemoteModels = false;

const pipe = await transformers.pipeline('text-generation', 'onnx-community/Qwen2.5-0.5B-Instruct', {
  dtype: 'q4',
});

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of rl) {
  if (!line.trim()) continue;
  try {
    const req = JSON.parse(line);
    const messages = [
      { role: 'system', content: String(req.system || 'You are a concise, accurate desktop utility assistant. Never invent features, modules, or facts—if something does not exist or you are unsure, say so clearly.') },
      { role: 'user', content: String(req.prompt || '').trim() },
    ];
    const out = await pipe(messages, { max_new_tokens: 384, do_sample: false });
    const first = out?.[0]?.generated_text;
    let reply = '';
    if (Array.isArray(first)) {
      const last = first[first.length - 1];
      reply = typeof last?.content === 'string' ? last.content.trim() : '';
    } else if (typeof first === 'string') {
      reply = first.trim();
    }
    process.stdout.write(JSON.stringify({ ok: true, text: reply }) + '\n');
  } catch (err) {
    process.stdout.write(JSON.stringify({ ok: false, error: err?.message || String(err) }) + '\n');
  }
}
"#;
    fs::write(&script_path, script).map_err(|e| e.to_string())?;
    Ok(script_path)
}

impl AiAskService {
    pub fn new() -> Self {
        Self {
            cached_runtime: Arc::new(Mutex::new((None, None))),
            detect_in_flight: Arc::new(AtomicBool::new(false)),
            detect_just_finished: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            result: Arc::new(Mutex::new(None)),
            group_busy: Arc::new(AtomicBool::new(false)),
            group_result: Arc::new(Mutex::new(None)),
            embedded_worker: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_grouping(&self) -> bool {
        self.group_busy.load(Ordering::Acquire)
    }

    pub fn take_group_result(&self) -> Option<Result<Vec<(String, String)>, String>> {
        self.group_result.lock().ok().and_then(|mut g| g.take())
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    pub fn is_detecting(&self) -> bool {
        self.detect_in_flight.load(Ordering::Acquire)
    }

    pub fn take_detect_finished(&self) -> bool {
        self.detect_just_finished.swap(false, Ordering::AcqRel)
    }

    pub fn take_result(&self) -> Option<Result<String, String>> {
        self.result.lock().ok().and_then(|mut g| g.take())
    }

    fn probe_local_runtimes() -> Option<LocalAiRuntime> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(350))
            .timeout_read(Duration::from_millis(700))
            .build();

        // 1. Ollama (127.0.0.1 & localhost)
        for host in ["127.0.0.1:11434", "localhost:11434"] {
            if let Ok(resp) = agent.get(&format!("http://{host}/api/tags")).call() {
                if let Ok(v) = resp.into_json::<Value>() {
                    let models = v
                        .get("models")
                        .and_then(|m| m.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| {
                                    x.get("name").and_then(|n| n.as_str()).map(str::to_string)
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    return Some(LocalAiRuntime {
                        runtime: "ollama".into(),
                        endpoint: format!("http://{host}/v1/chat/completions"),
                        models,
                    });
                }
            }
        }

        // 2. LM Studio / llama.cpp / Jan / LocalAI / Oobabooga OpenAI-compatible endpoints
        for (name, url) in [
            ("lmstudio", "http://127.0.0.1:1234/v1/models"),
            ("lmstudio", "http://localhost:1234/v1/models"),
            ("llama.cpp", "http://127.0.0.1:8080/v1/models"),
            ("jan", "http://127.0.0.1:1337/v1/models"),
            ("localai", "http://127.0.0.1:8000/v1/models"),
            ("oobabooga", "http://127.0.0.1:5000/v1/models"),
        ] {
            if let Ok(resp) = agent.get(url).call() {
                if let Ok(v) = resp.into_json::<Value>() {
                    let models = v
                        .get("data")
                        .and_then(|m| m.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| {
                                    x.get("id").and_then(|n| n.as_str()).map(str::to_string)
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    let chat_ep = url.replace("/v1/models", "/v1/chat/completions");
                    return Some(LocalAiRuntime {
                        runtime: name.into(),
                        endpoint: chat_ep,
                        models,
                    });
                }
            }
        }

        // 3. Cached local ONNX model from aladen-hub JS (Qwen2.5-0.5B-Instruct)
        if embedded_model_exists() && find_transformers_pkg_dir().is_some() {
            return Some(LocalAiRuntime {
                runtime: "embedded-local".into(),
                endpoint: EMBEDDED_ENDPOINT.into(),
                models: vec![EMBEDDED_MODEL_ID.into()],
            });
        }

        None
    }

    pub fn detect_local(&self, force_refresh: bool) -> Option<LocalAiRuntime> {
        let (cached, stale) = self
            .cached_runtime
            .lock()
            .ok()
            .map(|g| {
                let is_stale = force_refresh
                    || g.1
                        .map(|ts| ts.elapsed() >= Duration::from_secs(15))
                        .unwrap_or(true);
                (g.0.clone(), is_stale)
            })
            .unwrap_or((None, true));

        if stale
            && self
                .detect_in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let cache = Arc::clone(&self.cached_runtime);
            let inflight = Arc::clone(&self.detect_in_flight);
            let finished = Arc::clone(&self.detect_just_finished);
            std::thread::spawn(move || {
                let found = Self::probe_local_runtimes();
                if let Ok(mut g) = cache.lock() {
                    *g = (found, Some(Instant::now()));
                }
                inflight.store(false, Ordering::Release);
                finished.store(true, Ordering::Release);
            });
        }

        cached
    }

    fn execute_embedded_ask(
        worker_slot: &Arc<Mutex<Option<EmbeddedWorker>>>,
        system_prompt: Option<&str>,
        prompt: &str,
    ) -> Result<String, String> {
        let mut guard = worker_slot
            .lock()
            .map_err(|_| "Embedded worker lock poisoned".to_string())?;

        let need_spawn = match guard.as_mut() {
            Some(w) => !matches!(w.child.try_wait(), Ok(None)),
            None => true,
        };
        if need_spawn {
            let pkg_dir = find_transformers_pkg_dir()
                .ok_or_else(|| "Missing @huggingface/transformers in aladen-hub-main/node_modules".to_string())?;
            let cache_dir = embedded_cache_dir()
                .ok_or_else(|| "Missing hf-models cache directory".to_string())?;
            let script = ensure_worker_script()?;

            let mut cmd = Command::new("node");
            cmd.arg(&script)
                .env("ALADEN_TRANSFORMERS_DIR", pkg_dir)
                .env("ALADEN_HF_CACHE_DIR", cache_dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let mut child = cmd
                .spawn()
                .map_err(|e| format!("Failed to start Node local AI worker: {e}"))?;
            let stdin = child
                .stdin
                .take()
                .ok_or_else(|| "Failed to open worker stdin".to_string())?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "Failed to open worker stdout".to_string())?;
            *guard = Some(EmbeddedWorker {
                child,
                stdin,
                stdout: BufReader::new(stdout),
            });
        }

        let worker = guard.as_mut().unwrap();
        let req_line = format!(
            "{}\n",
            json!({
                "system": system_prompt.unwrap_or("You are a concise, accurate desktop utility assistant."),
                "prompt": prompt
            })
        );
        if let Err(e) = worker
            .stdin
            .write_all(req_line.as_bytes())
            .and_then(|_| worker.stdin.flush())
        {
            *guard = None;
            return Err(format!("Local AI worker write failed: {e}"));
        }

        let mut resp_line = String::new();
        if let Err(e) = worker.stdout.read_line(&mut resp_line) {
            *guard = None;
            return Err(format!("Local AI worker read failed: {e}"));
        }
        let val: Value = serde_json::from_str(resp_line.trim())
            .map_err(|_| "Local AI worker closed unexpectedly".to_string())?;
        if val.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let text = val
                .get("text")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                Err("Embedded model returned empty output".into())
            } else {
                Ok(text)
            }
        } else {
            Err(val
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Embedded inference failed")
                .to_string())
        }
    }

    fn execute_ask(
        endpoint: &str,
        model: &str,
        api_key: &str,
        system_prompt: Option<&str>,
        prompt: &str,
        worker_slot: &Arc<Mutex<Option<EmbeddedWorker>>>,
    ) -> Result<String, String> {
        let ep = endpoint.trim();
        if ep.is_empty() {
            return Err(
                "Endpoint URL is empty — click Detect Local AI or enter an endpoint".into(),
            );
        }
        if ep.eq_ignore_ascii_case(EMBEDDED_ENDPOINT) {
            return Self::execute_embedded_ask(worker_slot, system_prompt, prompt);
        }
        let mdl = model.trim();
        if mdl.is_empty() {
            return Err("Model name is empty".into());
        }

        let mut req = ureq::post(ep)
            .timeout(Duration::from_secs(45))
            .set("Content-Type", "application/json");
        if !api_key.trim().is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", api_key.trim()));
        }
        let mut messages = Vec::new();
        if let Some(sys) = system_prompt {
            if !sys.trim().is_empty() {
                messages.push(json!({ "role": "system", "content": sys }));
            }
        }
        messages.push(json!({ "role": "user", "content": prompt }));
        let body = json!({
            "model": mdl,
            "messages": messages,
            "temperature": 0.1
        });
        let resp = req.send_json(body).map_err(|e| e.to_string())?;
        let data: Value = resp.into_json().map_err(|e| e.to_string())?;
        let text = data
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
            .or_else(|| data.get("response").and_then(|s| s.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() {
            Err("Empty response from AI endpoint".into())
        } else {
            Ok(text)
        }
    }

    #[allow(dead_code)]
    pub fn ask(&self, endpoint: &str, model: &str, api_key: &str, prompt: &str) -> Result<String, String> {
        Self::execute_ask(endpoint, model, api_key, None, prompt, &self.embedded_worker)
    }

    pub fn ask_async(
        &self,
        endpoint: &str,
        model: &str,
        api_key: &str,
        system_prompt: Option<String>,
        prompt: &str,
    ) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut guard) = self.result.lock() {
            *guard = None;
        }

        let endpoint = endpoint.to_string();
        let model = model.to_string();
        let api_key = api_key.to_string();
        let prompt = prompt.to_string();
        let busy = Arc::clone(&self.busy);
        let result = Arc::clone(&self.result);
        let worker_slot = Arc::clone(&self.embedded_worker);

        std::thread::spawn(move || {
            let res = Self::execute_ask(
                &endpoint,
                &model,
                &api_key,
                system_prompt.as_deref(),
                &prompt,
                &worker_slot,
            );
            if let Ok(mut guard) = result.lock() {
                *guard = Some(res);
            }
            busy.store(false, Ordering::SeqCst);
        });
    }

    pub fn auto_group_modules_async(
        &self,
        modules: Vec<(String, String)>,
        endpoint: &str,
        model: &str,
        api_key: &str,
    ) {
        if self.group_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut g) = self.group_result.lock() {
            *g = None;
        }

        let mut ep = endpoint.trim().to_string();
        let mut mdl = model.trim().to_string();
        if ep.is_empty() {
            if embedded_model_exists() && find_transformers_pkg_dir().is_some() {
                ep = EMBEDDED_ENDPOINT.to_string();
                mdl = EMBEDDED_MODEL_ID.to_string();
            } else if let Some(rt) = Self::probe_local_runtimes() {
                ep = rt.endpoint;
                if let Some(first) = rt.models.first() {
                    mdl = first.clone();
                }
            }
        }
        let api_key = api_key.to_string();
        let group_busy = Arc::clone(&self.group_busy);
        let group_result = Arc::clone(&self.group_result);
        let worker_slot = Arc::clone(&self.embedded_worker);

        std::thread::spawn(move || {
            let valid_ids: Vec<String> = modules.iter().map(|(id, _)| id.clone()).collect();
            let mut prompt = String::from(
                "Categorize each module id into exactly one group: Core, Dev, Tools, or System.\n\
                 Reply ONLY with lines in format: id=Group\n\
                 Modules:\n",
            );
            for (id, desc) in &modules {
                prompt.push_str(&format!("- {id}: {desc}\n"));
            }

            let sys = "You output only id=Group lines using Core, Dev, Tools, or System.";
            let res = Self::execute_ask(&ep, &mdl, &api_key, Some(sys), &prompt, &worker_slot)
                .map(|raw| parse_ai_group_lines(&raw, &valid_ids));

            if let Ok(mut g) = group_result.lock() {
                *g = Some(res);
            }
            group_busy.store(false, Ordering::Release);
        });
    }
}

pub fn parse_ai_group_lines(raw: &str, valid_ids: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let clean = line
            .trim()
            .trim_start_matches('-')
            .trim_start_matches('*')
            .trim()
            .replace('`', "");
        let pair = clean.split_once('=').or_else(|| clean.split_once(':'));
        let Some((lhs, rhs)) = pair else {
            continue;
        };
        let id = lhs.trim().to_lowercase();
        if !valid_ids.iter().any(|v| v == &id) || out.iter().any(|(x, _)| x == &id) {
            continue;
        }
        let g_lower = rhs.trim().to_lowercase();
        let norm = if g_lower.contains("core") {
            "Core"
        } else if g_lower.contains("dev") {
            "Dev"
        } else if g_lower.contains("sys") {
            "System"
        } else {
            "Tools"
        };
        out.push((id, norm.to_string()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_id_equals_group_lines() {
        let valid = vec![
            "launcher".to_string(),
            "ports".to_string(),
            "monitor".to_string(),
        ];
        let raw = "- launcher=Core\nports: Dev\nmonitor = System\nunknown=Tools";
        let parsed = parse_ai_group_lines(raw, &valid);
        assert_eq!(
            parsed,
            vec![
                ("launcher".to_string(), "Core".to_string()),
                ("ports".to_string(), "Dev".to_string()),
                ("monitor".to_string(), "System".to_string()),
            ]
        );
    }
}
