use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct CacheEntry<V> {
    value: V,
    expires_at: Instant,
}

/// Thread-safe in-memory TTL cache with force-refresh and key invalidation.
pub struct TtlCache<V: Clone> {
    entries: Mutex<HashMap<String, CacheEntry<V>>>,
}

impl<V: Clone> Default for TtlCache<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Clone> TtlCache<V> {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_or_load<F>(&self, key: &str, ttl: Duration, force_refresh: bool, loader: F) -> V
    where
        F: FnOnce() -> V,
    {
        if !force_refresh {
            if let Ok(guard) = self.entries.lock() {
                if let Some(entry) = guard.get(key) {
                    if Instant::now() < entry.expires_at {
                        return entry.value.clone();
                    }
                }
            }
        }

        let value = loader();
        if let Ok(mut guard) = self.entries.lock() {
            guard.insert(
                key.to_string(),
                CacheEntry {
                    value: value.clone(),
                    expires_at: Instant::now() + ttl,
                },
            );
        }
        value
    }

    pub fn invalidate(&self, key: &str) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.remove(key);
        }
    }
}
