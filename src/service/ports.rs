use crate::model::types::ListeningPort;
use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct PortsService {
    last_ports: Arc<Mutex<Vec<ListeningPort>>>,
    last_fetch: Arc<Mutex<Option<Instant>>>,
    in_flight: Arc<AtomicBool>,
}

impl PortsService {
    pub fn new() -> Self {
        Self {
            last_ports: Arc::new(Mutex::new(Vec::new())),
            last_fetch: Arc::new(Mutex::new(None)),
            in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    fn fetch_sync() -> Vec<ListeningPort> {
        let mut pid_names: HashMap<u32, String> = HashMap::new();
        let mut tl = Command::new("tasklist");
        tl.args(["/FO", "CSV", "/NH"]);
        #[cfg(windows)]
        tl.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = tl.output() {
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                let cols: Vec<&str> = line.split(',').collect();
                if cols.len() >= 2 {
                    let name = cols[0].trim_matches('"').to_string();
                    if let Ok(pid) = cols[1].trim_matches('"').parse::<u32>() {
                        pid_names.insert(pid, name);
                    }
                }
            }
        }

        let mut ns = Command::new("netstat");
        ns.args(["-ano", "-p", "TCP"]);
        #[cfg(windows)]
        ns.creation_flags(CREATE_NO_WINDOW);
        let Ok(out) = ns.output() else {
            return Vec::new();
        };

        let txt = String::from_utf8_lossy(&out.stdout);
        let mut seen = HashMap::<(u16, u32), ListeningPort>::new();
        for line in txt.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 5 || parts[0] != "TCP" || parts[3] != "LISTENING" {
                continue;
            }
            let addr_port = parts[1];
            let Some((addr, port_str)) = addr_port.rsplit_once(':') else {
                continue;
            };
            let Ok(port) = port_str.parse::<u16>() else {
                continue;
            };
            let Ok(pid) = parts[4].parse::<u32>() else {
                continue;
            };
            let process_name = pid_names
                .get(&pid)
                .cloned()
                .unwrap_or_else(|| format!("PID {pid}"));
            seen.entry((port, pid)).or_insert(ListeningPort {
                port,
                pid,
                address: addr.to_string(),
                process_name,
            });
        }

        let mut list: Vec<ListeningPort> = seen.into_values().collect();
        list.sort_by_key(|p| p.port);
        list
    }

    pub fn list(&self, force_refresh: bool) -> Vec<ListeningPort> {
        let stale = force_refresh
            || self
                .last_fetch
                .lock()
                .ok()
                .and_then(|g| *g)
                .map(|t| t.elapsed() >= Duration::from_secs(4))
                .unwrap_or(true);

        if stale
            && self
                .in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let last_ports = Arc::clone(&self.last_ports);
            let last_fetch = Arc::clone(&self.last_fetch);
            let in_flight = Arc::clone(&self.in_flight);
            std::thread::spawn(move || {
                let next = Self::fetch_sync();
                if let Ok(mut g) = last_ports.lock() {
                    *g = next;
                }
                if let Ok(mut t) = last_fetch.lock() {
                    *t = Some(Instant::now());
                }
                in_flight.store(false, Ordering::Release);
            });
        }

        self.last_ports.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn kill_pid(&self, pid: u32) -> Result<(), String> {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/PID", &pid.to_string()]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if let Ok(mut t) = self.last_fetch.lock() {
            *t = None;
        }
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}
