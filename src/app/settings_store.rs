use super::{AnimSpeed, DockSide, FontStyle, HubState, ModuleConfig, TabAnimStyle};
use crate::ui_kit::{apply_hud_style_with_theme, set_custom_accent, set_theme_bg, AccentTheme};
use eframe::egui;
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedSettings {
    always_on_top: bool,
    dock_side: DockSide,
    dock_side_locked: bool,
    auto_launch: bool,
    accent_theme: AccentTheme,
    custom_accent: Option<[u8; 3]>,
    theme_bg: [u8; 3],
    window_opacity: u8,
    font_style: FontStyle,
    font_size_pct: u8,
    tab_anim_style: TabAnimStyle,
    anim_speed: AnimSpeed,
    reduce_motion: bool,
    dock_grouped: bool,
    module_order: Vec<String>,
    module_configs: HashMap<String, ModuleConfig>,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            always_on_top: true,
            dock_side: DockSide::Right,
            dock_side_locked: false,
            auto_launch: false,
            accent_theme: AccentTheme::Indigo,
            custom_accent: None,
            theme_bg: [22, 24, 29],
            window_opacity: 100,
            font_style: FontStyle::Inter,
            font_size_pct: 100,
            tab_anim_style: TabAnimStyle::Lamp,
            anim_speed: AnimSpeed::Normal,
            reduce_motion: false,
            dock_grouped: true,
            module_order: Vec::new(),
            module_configs: HashMap::new(),
        }
    }
}

fn settings_file_path() -> Option<std::path::PathBuf> {
    dirs::data_local_dir().map(|d| d.join("aladen-hub-rust").join("settings.json"))
}


impl HubState {
    fn reconcile_module_settings(&mut self) {
        let valid_ids: Vec<&'static str> = self
            .registered_modules
            .iter()
            .filter(|m| m.id != "settings")
            .map(|m| m.id)
            .collect();

        // Keep existing valid order, drop stale/settings entries
        let mut order: Vec<String> = self
            .module_order
            .iter()
            .filter(|id| valid_ids.contains(&id.as_str()))
            .cloned()
            .collect();
        // Append any newly registered modules not yet in saved order
        for id in &valid_ids {
            if !order.iter().any(|existing| existing == id) {
                order.push((*id).to_string());
            }
        }
        self.module_order = order;

        // Ensure every registered module has a config entry
        for meta in &self.registered_modules {
            if meta.id == "settings" {
                continue;
            }
            self.module_configs
                .entry(meta.id.to_string())
                .or_insert_with(|| ModuleConfig::default_for(meta.default_pinned));
        }
    }

    pub fn load_persisted_settings(&mut self) {
        if let Some(path) = settings_file_path() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(saved) = serde_json::from_str::<SavedSettings>(&raw) {
                    self.always_on_top = saved.always_on_top;
                    self.dock_side = saved.dock_side;
                    self.dock_side_locked = saved.dock_side_locked;
                    self.auto_launch = saved.auto_launch;
                    self.accent_theme = saved.accent_theme;
                    self.custom_accent = saved.custom_accent;
                    self.theme_bg = saved.theme_bg;
                    self.window_opacity = saved.window_opacity.clamp(30, 100);
                    self.font_style = saved.font_style;
                    self.font_size_pct = saved.font_size_pct.clamp(85, 145);
                    self.font_size_draft = self.font_size_pct;
                    self.tab_anim_style = saved.tab_anim_style;
                    self.anim_speed = saved.anim_speed;
                    self.reduce_motion = saved.reduce_motion;
                    self.dock_grouped = saved.dock_grouped;
                    self.module_order = saved.module_order;
                    self.module_configs = saved.module_configs;
                }
            }
        }
        self.reconcile_module_settings();
    }

    pub fn save_settings(&self) {
        let Some(path) = settings_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = SavedSettings {
            always_on_top: self.always_on_top,
            dock_side: self.dock_side,
            dock_side_locked: self.dock_side_locked,
            auto_launch: self.auto_launch,
            accent_theme: self.accent_theme,
            custom_accent: self.custom_accent,
            theme_bg: self.theme_bg,
            window_opacity: self.window_opacity.clamp(30, 100),
            font_style: self.font_style,
            font_size_pct: self.font_size_pct.clamp(85, 145),
            tab_anim_style: self.tab_anim_style,
            anim_speed: self.anim_speed,
            reduce_motion: self.reduce_motion,
            dock_grouped: self.dock_grouped,
            module_order: self.module_order.clone(),
            module_configs: self.module_configs.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn apply_auto_launch(&self, enabled: bool) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            const VAL_NAME: &str = "AladenHubRust";

            if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .display()
                    .to_string();
                let quoted = format!("\"{exe}\"");
                let out = std::process::Command::new("reg.exe")
                    .args(["add", RUN_KEY, "/v", VAL_NAME, "/t", "REG_SZ", "/d", &quoted, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            } else {
                let out = std::process::Command::new("reg.exe")
                    .args(["delete", RUN_KEY, "/v", VAL_NAME, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr).to_lowercase();
                    if !stderr.contains("unable to find") {
                        return Err(stderr.trim().to_string());
                    }
                }
            }
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = enabled;
            Err("Auto-launch is only supported on Windows".to_string())
        }
    }

    pub fn reset_all_settings(&mut self, ctx: &egui::Context) {
        let defaults = SavedSettings::default();
        self.always_on_top = defaults.always_on_top;
        self.dock_side = defaults.dock_side;
        self.dock_side_locked = defaults.dock_side_locked;
        self.auto_launch = defaults.auto_launch;
        let _ = self.apply_auto_launch(false);
        self.accent_theme = defaults.accent_theme;
        self.custom_accent = defaults.custom_accent;
        self.theme_bg = defaults.theme_bg;
        self.window_opacity = defaults.window_opacity;
        set_custom_accent(self.custom_accent);
        set_theme_bg(self.theme_bg);
        self.font_style = defaults.font_style;
        self.font_size_pct = defaults.font_size_pct;
        self.font_size_draft = defaults.font_size_pct;
        self.tab_anim_style = defaults.tab_anim_style;
        self.anim_speed = defaults.anim_speed;
        self.reduce_motion = defaults.reduce_motion;
        self.module_order.clear();
        self.module_configs.clear();
        self.reconcile_module_settings();

        apply_hud_style_with_theme(ctx, self.accent_theme);
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        self.save_settings();
    }
}
