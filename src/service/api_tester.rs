use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub status: u16,
    pub elapsed_ms: u128,
    pub body: String,
}

pub struct ApiTesterService {
    busy: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<ApiResponse, String>>>>,
}

impl ApiTesterService {
    pub fn new() -> Self {
        Self {
            busy: Arc::new(AtomicBool::new(false)),
            result: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    pub fn take_result(&self) -> Option<Result<ApiResponse, String>> {
        self.result.lock().ok().and_then(|mut g| g.take())
    }

    pub fn send_async(&self, method: &str, url: &str, headers_raw: &str, body_raw: &str) {
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let method = method.to_string();
        let url = url.trim().to_string();
        let headers_raw = headers_raw.to_string();
        let body_raw = body_raw.to_string();
        let busy = Arc::clone(&self.busy);
        let result = Arc::clone(&self.result);

        std::thread::spawn(move || {
            let started = Instant::now();
            let res = (|| -> Result<ApiResponse, String> {
                if url.is_empty() {
                    return Err("URL is empty".into());
                }
                let mut req = ureq::request(&method, &url).timeout(Duration::from_secs(20));
                for line in headers_raw.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let k = k.trim();
                        let v = v.trim();
                        if !k.is_empty() {
                            req = req.set(k, v);
                        }
                    }
                }
                let resp = if matches!(method.as_str(), "POST" | "PUT" | "PATCH")
                    && !body_raw.trim().is_empty()
                {
                    if !headers_raw.to_lowercase().contains("content-type") {
                        req = req.set("Content-Type", "application/json");
                    }
                    req.send_string(&body_raw)
                } else {
                    req.call()
                };

                let (status, text) = match resp {
                    Ok(r) => {
                        let st = r.status();
                        let txt = r.into_string().unwrap_or_default();
                        (st, txt)
                    }
                    Err(ureq::Error::Status(st, r)) => {
                        let txt = r.into_string().unwrap_or_default();
                        (st, txt)
                    }
                    Err(e) => return Err(e.to_string()),
                };

                let pretty = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or(text);

                Ok(ApiResponse {
                    status,
                    elapsed_ms: started.elapsed().as_millis(),
                    body: pretty,
                })
            })();

            if let Ok(mut g) = result.lock() {
                *g = Some(res);
            }
            busy.store(false, Ordering::Release);
        });
    }
}
