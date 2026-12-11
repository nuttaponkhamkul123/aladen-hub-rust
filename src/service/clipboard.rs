use crate::model::types::ClipboardEntry;
use arboard::Clipboard;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct ClipboardService {
    history: Mutex<Vec<ClipboardEntry>>,
    last_text: Mutex<String>,
    last_poll: Mutex<Option<Instant>>,
}

impl ClipboardService {
    pub fn new() -> Self {
        Self {
            history: Mutex::new(Vec::new()),
            last_text: Mutex::new(String::new()),
            last_poll: Mutex::new(None),
        }
    }

    pub fn poll(&self) -> Vec<ClipboardEntry> {
        let should_poll = self
            .last_poll
            .lock()
            .ok()
            .and_then(|g| *g)
            .map(|t| t.elapsed() >= Duration::from_millis(800))
            .unwrap_or(true);

        if should_poll {
            if let Ok(mut lp) = self.last_poll.lock() {
                *lp = Some(Instant::now());
            }
            if let Ok(mut cb) = Clipboard::new() {
                if let Ok(text) = cb.get_text() {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        let mut last = self.last_text.lock().unwrap();
                        if *last != text {
                            *last = text.clone();
                            let mut list = self.history.lock().unwrap();
                            if !list.iter().any(|e| e.text == text) {
                                list.insert(
                                    0,
                                    ClipboardEntry {
                                        id: format!("cb_{}", chrono::Utc::now().timestamp_millis()),
                                        text,
                                        pinned: false,
                                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                                    },
                                );
                                if list.len() > 60 {
                                    list.retain(|e| e.pinned);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.history.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn write_text(&self, text: &str) -> bool {
        if let Ok(mut cb) = Clipboard::new() {
            if cb.set_text(text.to_string()).is_ok() {
                if let Ok(mut last) = self.last_text.lock() {
                    *last = text.to_string();
                }
                return true;
            }
        }
        false
    }

    pub fn toggle_pin(&self, id: &str) {
        if let Ok(mut list) = self.history.lock() {
            if let Some(entry) = list.iter_mut().find(|e| e.id == id) {
                entry.pinned = !entry.pinned;
            }
        }
    }

    pub fn remove(&self, id: &str) {
        if let Ok(mut list) = self.history.lock() {
            list.retain(|e| e.id != id);
        }
    }

    pub fn clear_unpinned(&self) {
        if let Ok(mut list) = self.history.lock() {
            list.retain(|e| e.pinned);
        }
    }
}
