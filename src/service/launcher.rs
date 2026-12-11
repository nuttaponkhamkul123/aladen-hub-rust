use crate::helper::cache::TtlCache;
use crate::model::types::LaunchAction;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub struct LauncherService {
    cache: TtlCache<Vec<LaunchAction>>,
    store_path: PathBuf,
}

impl LauncherService {
    pub fn new() -> Self {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("aladen-hub-rust");
        let _ = fs::create_dir_all(&dir);
        Self {
            cache: TtlCache::new(),
            store_path: dir.join("launcher-actions.json"),
        }
    }

    pub fn default_actions(&self) -> Vec<LaunchAction> {
        vec![
            LaunchAction {
                id: "builtin_terminal".into(),
                name: "Windows Terminal / PowerShell".into(),
                subtitle: "Open shell in current workspace".into(),
                kind: "Terminal".into(),
                target: "powershell.exe".into(),
                built_in: true,
            },
            LaunchAction {
                id: "builtin_explorer".into(),
                name: "File Explorer".into(),
                subtitle: "Open home folder".into(),
                kind: "Path".into(),
                target: dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("C:\\"))
                    .to_string_lossy()
                    .to_string(),
                built_in: true,
            },
            LaunchAction {
                id: "builtin_vscode".into(),
                name: "VS Code".into(),
                subtitle: "Launch Visual Studio Code".into(),
                kind: "IDE".into(),
                target: "code".into(),
                built_in: true,
            },
            LaunchAction {
                id: "builtin_bt".into(),
                name: "Bluetooth Settings".into(),
                subtitle: "Open Windows Bluetooth settings".into(),
                kind: "System".into(),
                target: "ms-settings:bluetooth".into(),
                built_in: true,
            },
        ]
    }

    pub fn list_actions(&self, force_refresh: bool) -> Vec<LaunchAction> {
        self.cache.get_or_load("actions", Duration::from_secs(30), force_refresh, || {
            let mut list = self.default_actions();
            if let Ok(raw) = fs::read_to_string(&self.store_path) {
                if let Ok(custom) = serde_json::from_str::<Vec<LaunchAction>>(&raw) {
                    list.extend(custom);
                }
            }
            list
        })
    }

    pub fn add_custom(&self, name: String, subtitle: String, kind: String, target: String) {
        let mut custom = if let Ok(raw) = fs::read_to_string(&self.store_path) {
            serde_json::from_str::<Vec<LaunchAction>>(&raw).unwrap_or_default()
        } else {
            Vec::new()
        };
        custom.push(LaunchAction {
            id: format!("custom_{}", chrono::Utc::now().timestamp_millis()),
            name,
            subtitle,
            kind,
            target,
            built_in: false,
        });
        if let Ok(json) = serde_json::to_string_pretty(&custom) {
            let _ = fs::write(&self.store_path, json);
        }
        self.cache.invalidate("actions");
    }

    pub fn remove_custom(&self, id: &str) {
        if let Ok(raw) = fs::read_to_string(&self.store_path) {
            if let Ok(mut custom) = serde_json::from_str::<Vec<LaunchAction>>(&raw) {
                custom.retain(|a| a.id != id);
                if let Ok(json) = serde_json::to_string_pretty(&custom) {
                    let _ = fs::write(&self.store_path, json);
                }
            }
        }
        self.cache.invalidate("actions");
    }

    pub fn run(&self, action: &LaunchAction) -> Result<(), String> {
        let target = action.target.trim();
        if target.is_empty() {
            return Err("Empty target".into());
        }
        if action.kind == "URL" || action.kind == "System" || action.kind == "Path" {
            Command::new("cmd")
                .args(["/C", "start", "", target])
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
        Command::new("cmd")
            .args(["/C", "start", "", target])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
