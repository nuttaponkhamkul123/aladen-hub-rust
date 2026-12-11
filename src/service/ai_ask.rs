use crate::helper::cache::TtlCache;
use crate::model::types::LocalAiRuntime;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct AiAskService {
    cache: TtlCache<Option<LocalAiRuntime>>,
    busy: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<String, String>>>>,
}

impl AiAskService {
    pub fn new() -> Self {
        Self {
            cache: TtlCache::new(),
            busy: Arc::new(AtomicBool::new(false)),
            result: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    pub fn take_result(&self) -> Option<Result<String, String>> {
        self.result.lock().ok().and_then(|mut g| g.take())
    }

    pub fn detect_local(&self, force_refresh: bool) -> Option<LocalAiRuntime> {
        self.cache.get_or_load("local_ai", Duration::from_secs(15), force_refresh, || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_millis(600))
                .timeout_read(Duration::from_millis(1200))
                .build();

            if let Ok(resp) = agent.get("http://127.0.0.1:11434/api/tags").call() {
                if let Ok(v) = resp.into_json::<Value>() {
                    let models = v
                        .get("models")
                        .and_then(|m| m.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(str::to_string))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    return Some(LocalAiRuntime {
                        runtime: "ollama".into(),
                        endpoint: "http://127.0.0.1:11434/v1/chat/completions".into(),
                        models,
                    });
                }
            }

            if let Ok(resp) = agent.get("http://127.0.0.1:1234/v1/models").call() {
                if let Ok(v) = resp.into_json::<Value>() {
                    let models = v
                        .get("data")
                        .and_then(|m| m.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.get("id").and_then(|n| n.as_str()).map(str::to_string))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    return Some(LocalAiRuntime {
                        runtime: "lmstudio".into(),
                        endpoint: "http://127.0.0.1:1234/v1/chat/completions".into(),
                        models,
                    });
                }
            }

            None
        })
    }

    fn execute_ask(endpoint: &str, model: &str, api_key: &str, prompt: &str) -> Result<String, String> {
        let ep = endpoint.trim();
        if ep.is_empty() {
            return Err("Endpoint URL is empty — click Detect Local AI or enter an endpoint".into());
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
        let body = json!({
            "model": mdl,
            "messages": [{ "role": "user", "content": prompt }],
            "temperature": 0.3
        });
        let resp = req.send_json(body).map_err(|e| e.to_string())?;
        let data: Value = resp.into_json().map_err(|e| e.to_string())?;
        let text = data
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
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
        Self::execute_ask(endpoint, model, api_key, prompt)
    }

    pub fn ask_async(&self, endpoint: &str, model: &str, api_key: &str, prompt: &str) {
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

        std::thread::spawn(move || {
            let res = Self::execute_ask(&endpoint, &model, &api_key, &prompt);
            if let Ok(mut guard) = result.lock() {
                *guard = Some(res);
            }
            busy.store(false, Ordering::SeqCst);
        });
    }
}
