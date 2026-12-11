use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTask {
    pub id: String,
    pub name: String,
    pub command: String,
    pub cwd: String,
}

pub struct TaskRunnerService {
    store_path: PathBuf,
    tasks: Mutex<Vec<SavedTask>>,
    running: Arc<AtomicBool>,
    active_pid: Arc<Mutex<Option<u32>>>,
    output: Arc<Mutex<String>>,
    last_exit: Arc<Mutex<Option<i32>>>,
}

impl TaskRunnerService {
    pub fn new() -> Self {
        let dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("aladen-hub-rust");
        let _ = fs::create_dir_all(&dir);
        let store_path = dir.join("tasks.json");
        let tasks = fs::read_to_string(&store_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<SavedTask>>(&s).ok())
            .unwrap_or_else(|| {
                let cwd = std::env::current_dir()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                vec![
                    SavedTask {
                        id: "preset_git_status".into(),
                        name: "Git Status".into(),
                        command: "git status -sb".into(),
                        cwd: cwd.clone(),
                    },
                    SavedTask {
                        id: "preset_cargo_check".into(),
                        name: "Cargo Check".into(),
                        command: "cargo check".into(),
                        cwd,
                    },
                ]
            });

        Self {
            store_path,
            tasks: Mutex::new(tasks),
            running: Arc::new(AtomicBool::new(false)),
            active_pid: Arc::new(Mutex::new(None)),
            output: Arc::new(Mutex::new(String::new())),
            last_exit: Arc::new(Mutex::new(None)),
        }
    }

    pub fn list(&self) -> Vec<SavedTask> {
        self.tasks.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn add(&self, name: String, command: String, cwd: String) {
        if let Ok(mut g) = self.tasks.lock() {
            g.push(SavedTask {
                id: format!("task_{}", chrono::Utc::now().timestamp_millis()),
                name,
                command,
                cwd,
            });
            if let Ok(j) = serde_json::to_string_pretty(&*g) {
                let _ = fs::write(&self.store_path, j);
            }
        }
    }

    pub fn remove(&self, id: &str) {
        if let Ok(mut g) = self.tasks.lock() {
            g.retain(|t| t.id != id);
            if let Ok(j) = serde_json::to_string_pretty(&*g) {
                let _ = fs::write(&self.store_path, j);
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn output_text(&self) -> String {
        self.output.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn last_exit_code(&self) -> Option<i32> {
        self.last_exit.lock().ok().and_then(|g| *g)
    }

    pub fn clear_output(&self) {
        if let Ok(mut g) = self.output.lock() {
            g.clear();
        }
        if let Ok(mut e) = self.last_exit.lock() {
            *e = None;
        }
    }

    pub fn stop(&self) {
        if let Ok(mut g) = self.active_pid.lock() {
            if let Some(pid) = g.take() {
                #[cfg(windows)]
                {
                    let mut c = Command::new("taskkill");
                    c.args(["/F", "/T", "/PID", &pid.to_string()])
                        .creation_flags(CREATE_NO_WINDOW);
                    let _ = c.output();
                }
                #[cfg(not(windows))]
                {
                    let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
                }
            }
        }
    }

    pub fn run(&self, command: &str, cwd: &str) {
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut g) = self.output.lock() {
            *g = format!("$ {command}\n");
        }
        if let Ok(mut e) = self.last_exit.lock() {
            *e = None;
        }

        let cmd_str = command.to_string();
        let cwd_str = cwd.to_string();
        let running = Arc::clone(&self.running);
        let active_pid = Arc::clone(&self.active_pid);
        let output = Arc::clone(&self.output);
        let last_exit = Arc::clone(&self.last_exit);

        std::thread::spawn(move || {
            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("cmd.exe");
                c.args(["/C", &cmd_str]);
                c
            } else {
                let mut c = Command::new("sh");
                c.args(["-c", &cmd_str]);
                c
            };
            if !cwd_str.trim().is_empty() && std::path::Path::new(cwd_str.trim()).exists() {
                cmd.current_dir(cwd_str.trim());
            }
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

            match cmd.spawn() {
                Ok(mut child) => {
                    let pid = child.id();
                    if let Ok(mut p) = active_pid.lock() {
                        *p = Some(pid);
                    }
                    let stdout = child.stdout.take();
                    let stderr = child.stderr.take();
                    let out_clone = Arc::clone(&output);
                    let err_thread = stderr.map(|se| {
                        std::thread::spawn(move || {
                            let reader = BufReader::new(se);
                            for line in reader.lines().map_while(Result::ok) {
                                if let Ok(mut g) = out_clone.lock() {
                                    g.push_str(&line);
                                    g.push('\n');
                                }
                            }
                        })
                    });
                    if let Some(so) = stdout {
                        let reader = BufReader::new(so);
                        for line in reader.lines().map_while(Result::ok) {
                            if let Ok(mut g) = output.lock() {
                                g.push_str(&line);
                                g.push('\n');
                            }
                        }
                    }
                    if let Some(t) = err_thread {
                        let _ = t.join();
                    }
                    let code = child.wait().ok().and_then(|s| s.code());
                    if let Ok(mut e) = last_exit.lock() {
                        *e = code;
                    }
                    if let Ok(mut p) = active_pid.lock() {
                        *p = None;
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = output.lock() {
                        g.push_str(&format!("Failed to start: {e}\n"));
                    }
                }
            }
            running.store(false, Ordering::Release);
        });
    }
}
