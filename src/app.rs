use crate::icons;
use crate::model::types::{AgentSource, AgentStatus, LaunchAction};
use crate::module_api::{ModuleBadge, ModuleMeta};
use crate::modules::bluetooth::BluetoothTab;
use crate::modules::registry::ModuleRegistry;
use crate::service::{
    agent_hud::AgentHudService, ai_ask::AiAskService, bluetooth::BluetoothService,
    clipboard::ClipboardService, launcher::LauncherService, monitor::MonitorService,
    ports::PortsService,
};
use crate::ui_kit::{
    active_accent, active_accent_bg, active_accent_border, apply_hud_style,
    apply_hud_style_with_theme, badge_colors, bg_chrome, bg_elevated, bg_hover, bg_input,
    bg_primary, border_strong, border_subtle, set_accent_theme, set_custom_accent, set_theme_bg,
    text_muted, text_primary, AccentTheme, STATUS_DANGER, STATUS_DANGER_BG, STATUS_SUCCESS,
};
use eframe::egui::{self, Align2, Color32, FontId, Margin, Rect, RichText, Rounding, Stroke, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl DockSide {
    pub fn is_horizontal(self) -> bool {
        matches!(self, DockSide::Top | DockSide::Bottom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentThreadDrawer {
    None,
    Git,
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Modules,
    Shortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TabAnimStyle {
    Lamp,
    Slide,
    Fade,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AnimSpeed {
    Fast,
    Normal,
    Smooth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FontStyle {
    Inter,
    System,
    Mono,
    Classic,
}

impl FontStyle {
    pub fn label(self) -> &'static str {
        match self {
            FontStyle::Inter => "Inter",
            FontStyle::System => "System",
            FontStyle::Mono => "Mono",
            FontStyle::Classic => "Classic",
        }
    }
}

impl AnimSpeed {
    pub fn multiplier(self) -> f32 {
        match self {
            AnimSpeed::Fast => 0.65_f32,
            AnimSpeed::Normal => 1.0_f32,
            AnimSpeed::Smooth => 1.5_f32,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModuleConfig {
    pub enabled: bool,
    pub pinned: bool,
    pub mini_pinned: bool,
}

impl ModuleConfig {
    pub fn default_for(default_pinned: bool) -> Self {
        Self {
            enabled: true,
            pinned: true,
            mini_pinned: default_pinned,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedSettings {
    always_on_top: bool,
    dock_side: DockSide,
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
    module_order: Vec<String>,
    module_configs: HashMap<String, ModuleConfig>,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            always_on_top: true,
            dock_side: DockSide::Right,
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
            module_order: Vec::new(),
            module_configs: HashMap::new(),
        }
    }
}

fn settings_file_path() -> Option<std::path::PathBuf> {
    dirs::data_local_dir().map(|d| d.join("aladen-hub-rust").join("settings.json"))
}

fn color_with_opacity(c: Color32, opacity_pct: u8) -> Color32 {
    let pct = opacity_pct.clamp(30, 100) as f32 / 100.0_f32;
    let a = (pct * 255.0_f32).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub struct HubState {
    pub active_module_id: String,
    pub mini_mode: bool,
    pub mini_hidden: bool,
    pub always_on_top: bool,
    pub toast_message: Option<(String, Instant)>,

    // Shell preferences & Command Palette
    pub accent_theme: AccentTheme,
    pub custom_accent: Option<[u8; 3]>,
    pub theme_bg: [u8; 3],
    pub dock_side: DockSide,
    pub settings_tab: SettingsTab,
    pub settings_modules_filter: String,
    pub auto_launch: bool,
    pub window_opacity: u8,
    pub font_style: FontStyle,
    pub font_size_pct: u8,
    pub font_size_draft: u8,
    pub tab_anim_style: TabAnimStyle,
    pub anim_speed: AnimSpeed,
    pub reduce_motion: bool,
    pub module_order: Vec<String>,
    pub module_configs: HashMap<String, ModuleConfig>,
    pub cmd_palette_open: bool,
    pub cmd_palette_query: String,
    pub cmd_palette_selected: usize,
    pub cmd_palette_just_opened: bool,
    pub registered_modules: Vec<ModuleMeta>,

    // Services
    pub monitor: MonitorService,
    pub clipboard: ClipboardService,
    pub ports: PortsService,
    pub bluetooth: BluetoothService,
    pub launcher: LauncherService,
    pub agent_hud: AgentHudService,
    pub ai_ask: AiAskService,

    // Module UI states
    pub launcher_search: String,
    pub launcher_grid: bool,
    pub launcher_show_add: bool,
    pub new_action_name: String,
    pub new_action_target: String,

    pub clipboard_search: String,
    pub calc_expr: String,
    pub calc_result: String,

    pub timer_running: bool,
    pub timer_remaining_secs: f64,
    pub timer_last_tick: Option<Instant>,

    pub picked_rgb: [f32; 3],
    pub notes_text: String,
    pub dev_input: String,
    pub ports_filter: String,
    pub ocr_text: String,

    pub ai_endpoint: String,
    pub ai_model: String,
    pub ai_api_key: String,
    pub ai_prompt: String,
    pub ai_response: String,

    pub agent_filter: String,
    pub agent_status_filter: Option<AgentStatus>,
    pub agent_selected_id: Option<String>,
    pub agent_reply_text: String,
    pub agent_attachments: Vec<String>,
    pub agent_model_override: String,
    pub agent_effort_override: String,
    pub agent_plan_mode: bool,
    pub agent_show_new_chat: bool,
    pub agent_new_chat_source: AgentSource,
    pub agent_new_chat_cwd: String,
    pub agent_new_chat_prompt: String,
    pub agent_show_search: bool,
    pub agent_search_query: String,
    pub agent_show_rules: bool,
    pub agent_thread_drawer: AgentThreadDrawer,
    pub agent_note_draft: String,
    pub agent_git_summary: crate::service::agent_git::GitRepoSummary,
    pub agent_git_cwd_loaded: String,
    pub agent_git_selected_files: std::collections::HashSet<String>,
    pub agent_git_active_diff_file: Option<String>,
    pub agent_git_diff_text: String,
    pub agent_git_commit_msg: String,
    pub agent_git_push_after: bool,
    pub image_textures: HashMap<String, Option<egui::TextureHandle>>,

    pub bluetooth_filter: String,
    pub bluetooth_tab: BluetoothTab,
}

impl HubState {
    pub fn new() -> Self {
        Self {
            active_module_id: "launcher".to_string(),
            mini_mode: false,
            mini_hidden: false,
            always_on_top: true,
            toast_message: None,
            accent_theme: AccentTheme::Indigo,
            custom_accent: None,
            theme_bg: [22, 24, 29],
            dock_side: DockSide::Right,
            settings_tab: SettingsTab::General,
            settings_modules_filter: String::new(),
            auto_launch: false,
            window_opacity: 100,
            font_style: FontStyle::Inter,
            font_size_pct: 100,
            font_size_draft: 100,
            tab_anim_style: TabAnimStyle::Lamp,
            anim_speed: AnimSpeed::Normal,
            reduce_motion: false,
            module_order: Vec::new(),
            module_configs: HashMap::new(),
            cmd_palette_open: false,
            cmd_palette_query: String::new(),
            cmd_palette_selected: 0,
            cmd_palette_just_opened: false,
            registered_modules: Vec::new(),
            monitor: MonitorService::new(),
            clipboard: ClipboardService::new(),
            ports: PortsService::new(),
            bluetooth: BluetoothService::new(),
            launcher: LauncherService::new(),
            agent_hud: AgentHudService::new(),
            ai_ask: AiAskService::new(),
            launcher_search: String::new(),
            launcher_grid: true,
            launcher_show_add: false,
            new_action_name: String::new(),
            new_action_target: String::new(),
            clipboard_search: String::new(),
            calc_expr: "256 * 4".to_string(),
            calc_result: "1024".to_string(),
            timer_running: false,
            timer_remaining_secs: 25.0 * 60.0,
            timer_last_tick: None,
            picked_rgb: [0.23, 0.51, 0.96],
            notes_text: String::new(),
            dev_input: String::new(),
            ports_filter: String::new(),
            ocr_text: String::new(),
            ai_endpoint: String::new(),
            ai_model: String::new(),
            ai_api_key: String::new(),
            ai_prompt: String::new(),
            ai_response: String::new(),
            agent_filter: String::new(),
            agent_status_filter: None,
            agent_selected_id: None,
            agent_reply_text: String::new(),
            agent_attachments: Vec::new(),
            agent_model_override: String::new(),
            agent_effort_override: String::new(),
            agent_plan_mode: false,
            agent_show_new_chat: false,
            agent_new_chat_source: AgentSource::Claude,
            agent_new_chat_cwd: std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            agent_new_chat_prompt: String::new(),
            agent_show_search: false,
            agent_search_query: String::new(),
            agent_show_rules: false,
            agent_thread_drawer: AgentThreadDrawer::None,
            agent_note_draft: String::new(),
            agent_git_summary: crate::service::agent_git::GitRepoSummary::default(),
            agent_git_cwd_loaded: String::new(),
            agent_git_selected_files: std::collections::HashSet::new(),
            agent_git_active_diff_file: None,
            agent_git_diff_text: String::new(),
            agent_git_commit_msg: String::new(),
            agent_git_push_after: false,
            image_textures: HashMap::new(),
            bluetooth_filter: String::new(),
            bluetooth_tab: BluetoothTab::All,
        }
    }

    pub fn notify(&mut self, msg: &str) {
        self.toast_message = Some((msg.to_string(), Instant::now() + Duration::from_secs(3)));
    }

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

struct WindowAnim {
    from_pos: egui::Pos2,
    to_pos: egui::Pos2,
    from_size: Vec2,
    to_size: Vec2,
    started_at: Instant,
    duration_secs: f32,
    set_mini_on_end: Option<bool>,
}

pub struct AladenHubApp {
    state: HubState,
    registry: ModuleRegistry,
    applied_accent: AccentTheme,
    applied_custom_accent: Option<[u8; 3]>,
    applied_theme_bg: [u8; 3],
    applied_font_style: FontStyle,
    applied_font_size_pct: u8,
    shadow_applied: bool,
    prev_full_pos: Option<egui::Pos2>,
    prev_full_size: Vec2,
    mini_anchor_pos: Option<egui::Pos2>,
    mini_peeking: bool,
    drag_grab_local: Option<Vec2>,
    mini_drag_start: Option<egui::Pos2>,
    window_anim: Option<WindowAnim>,
    last_module_id: String,
    module_switch_at: Option<Instant>,
}

enum PaletteEntry {
    Module {
        id: &'static str,
        name: &'static str,
        description: &'static str,
        icon: &'static str,
    },
    Action(LaunchAction),
}

#[cfg(windows)]
fn apply_native_window_shadow() {
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attr: u32,
            val: *const i32,
            size: u32,
        ) -> i32;
    }

    let title: Vec<u16> = "Aladen Hub (Rust)\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd == 0 {
            return;
        }
        // Enable non-client DWM rendering & extend 1px frame so Windows renders a real drop shadow
        let ncrp_enabled: i32 = 2; // DWMNCRP_ENABLED
        let _ = DwmSetWindowAttribute(hwnd, 2, &ncrp_enabled, 4);
        let margins = Margins {
            left: 1,
            right: 1,
            top: 1,
            bottom: 1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        // Windows 11 rounded shadow corners (harmlessly ignored on Windows 10)
        let round_pref: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(hwnd, 33, &round_pref, 4);
    }
}

#[cfg(not(windows))]
fn apply_native_window_shadow() {}

fn configure_system_fonts(ctx: &egui::Context, font_style: FontStyle) {
    let mut fonts = egui::FontDefinitions::default();

    // Exact same primary fonts as aladen-hub-main (Inter + JetBrains Mono)
    fonts.font_data.insert(
        "inter".to_string(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Inter.ttf")),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_string(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono.ttf")),
    );

    let candidates = [
        ("win_segoeui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("win_leelawui", r"C:\Windows\Fonts\LeelawUI.ttf"),
        ("win_tahoma", r"C:\Windows\Fonts\tahoma.ttf"),
        ("win_seguisym", r"C:\Windows\Fonts\seguisym.ttf"),
        ("win_consola", r"C:\Windows\Fonts\consola.ttf"),
    ];

    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_string(), egui::FontData::from_owned(bytes));
        }
    }

    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        let preferred: &[&str] = match font_style {
            FontStyle::Inter => &["inter", "win_segoeui", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::System => &["win_segoeui", "inter", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::Mono => &["jetbrains_mono", "win_consola", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::Classic => &["win_tahoma", "win_segoeui", "win_leelawui", "inter", "win_seguisym"],
        };
        let mut order = Vec::new();
        for key in preferred {
            if fonts.font_data.contains_key(*key) {
                order.push((*key).to_string());
            }
        }
        order.append(prop);
        *prop = order;
    }

    if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        let preferred: &[&str] = match font_style {
            FontStyle::System | FontStyle::Classic => {
                &["win_consola", "jetbrains_mono", "win_leelawui", "win_tahoma", "win_seguisym"]
            }
            FontStyle::Inter | FontStyle::Mono => {
                &["jetbrains_mono", "win_consola", "win_leelawui", "win_tahoma", "win_seguisym"]
            }
        };
        let mut order = Vec::new();
        for key in preferred {
            if fonts.font_data.contains_key(*key) {
                order.push((*key).to_string());
            }
        }
        order.append(mono);
        *mono = order;
    }

    ctx.set_fonts(fonts);
}

fn header_icon_pill(
    ui: &mut egui::Ui,
    icon_id: &str,
    tooltip: &str,
    active: bool,
    danger: bool,
    _theme: AccentTheme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0_f32, 26.0_f32), egui::Sense::click());
    let bg = if active {
        active_accent_bg()
    } else if resp.hovered() {
        if danger {
            STATUS_DANGER_BG
        } else {
            bg_hover()
        }
    } else {
        Color32::TRANSPARENT
    };
    let border = if active {
        Stroke::new(1.0_f32, active_accent_border())
    } else if resp.hovered() {
        Stroke::new(1.0_f32, if danger { STATUS_DANGER } else { border_subtle() })
    } else {
        Stroke::NONE
    };
    let fg = if active {
        active_accent()
    } else if resp.hovered() {
        if danger {
            STATUS_DANGER
        } else {
            text_primary()
        }
    } else {
        text_muted()
    };

    ui.painter().rect(rect, Rounding::same(6.0_f32), bg, border);
    icons::draw_icon(ui.painter(), rect.center(), icon_id, 13.5_f32, fg);
    resp.on_hover_text(tooltip)
}

fn paint_edge_fade_indicators(
    ui: &egui::Ui,
    inner_rect: Rect,
    content_h: f32,
    offset_y: f32,
    bg_color: Color32,
) {
    let view_h = inner_rect.height();
    if content_h <= view_h + 2.0_f32 || view_h < 32.0_f32 {
        return;
    }

    let fade_h = 22.0_f32;
    let steps = 8;
    let step_h = fade_h / steps as f32;
    let painter = ui.painter();

    // Top fade + subtle chevron when scrolled down
    if offset_y > 2.0_f32 {
        for s in 0..steps {
            let t = 1.0_f32 - (s as f32 / steps as f32);
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(inner_rect.left(), inner_rect.top() + s as f32 * step_h),
                Vec2::new(inner_rect.width(), step_h + 0.5_f32),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.center().x;
        let cy = inner_rect.top() + 7.0_f32;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 4.0_f32, cy + 2.0_f32), egui::pos2(cx, cy - 2.0_f32)], st);
        painter.line_segment([egui::pos2(cx, cy - 2.0_f32), egui::pos2(cx + 4.0_f32, cy + 2.0_f32)], st);
    }

    // Bottom fade + subtle chevron when more icons exist below
    if offset_y + view_h < content_h - 2.0_f32 {
        for s in 0..steps {
            let t = (s as f32 + 1.0_f32) / steps as f32;
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(
                    inner_rect.left(),
                    inner_rect.bottom() - fade_h + s as f32 * step_h,
                ),
                Vec2::new(inner_rect.width(), step_h + 0.5_f32),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.center().x;
        let cy = inner_rect.bottom() - 7.0_f32;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 4.0_f32, cy - 2.0_f32), egui::pos2(cx, cy + 2.0_f32)], st);
        painter.line_segment([egui::pos2(cx, cy + 2.0_f32), egui::pos2(cx + 4.0_f32, cy - 2.0_f32)], st);
    }
}

fn paint_horizontal_edge_fade_indicators(
    ui: &egui::Ui,
    inner_rect: Rect,
    content_w: f32,
    offset_x: f32,
    bg_color: Color32,
) {
    let view_w = inner_rect.width();
    if content_w <= view_w + 2.0_f32 || view_w < 32.0_f32 {
        return;
    }

    let fade_w = 22.0_f32;
    let steps = 8;
    let step_w = fade_w / steps as f32;
    let painter = ui.painter();

    // Left fade + subtle chevron when scrolled right
    if offset_x > 2.0_f32 {
        for s in 0..steps {
            let t = 1.0_f32 - (s as f32 / steps as f32);
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(inner_rect.left() + s as f32 * step_w, inner_rect.top()),
                Vec2::new(step_w + 0.5_f32, inner_rect.height()),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.left() + 7.0_f32;
        let cy = inner_rect.center().y;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx + 2.0_f32, cy - 4.0_f32), egui::pos2(cx - 2.0_f32, cy)], st);
        painter.line_segment([egui::pos2(cx - 2.0_f32, cy), egui::pos2(cx + 2.0_f32, cy + 4.0_f32)], st);
    }

    // Right fade + subtle chevron when more icons exist to the right
    if offset_x + view_w < content_w - 2.0_f32 {
        for s in 0..steps {
            let t = (s as f32 + 1.0_f32) / steps as f32;
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(
                    inner_rect.right() - fade_w + s as f32 * step_w,
                    inner_rect.top(),
                ),
                Vec2::new(step_w + 0.5_f32, inner_rect.height()),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.right() - 7.0_f32;
        let cy = inner_rect.center().y;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 2.0_f32, cy - 4.0_f32), egui::pos2(cx + 2.0_f32, cy)], st);
        painter.line_segment([egui::pos2(cx + 2.0_f32, cy), egui::pos2(cx - 2.0_f32, cy + 4.0_f32)], st);
    }
}

fn dock_icon_button(
    ui: &mut egui::Ui,
    module_id: &str,
    label: &str,
    badge: Option<&ModuleBadge>,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0_f32, 38.0_f32), egui::Sense::click());

    let bg = if selected {
        bg_hover()
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::TRANSPARENT
    };
    let border = if selected {
        Stroke::new(1.0_f32, border_subtle())
    } else {
        Stroke::NONE
    };
    let fg = if selected || resp.hovered() {
        text_primary()
    } else {
        text_muted()
    };

    ui.painter().rect(rect, Rounding::same(9.0_f32), bg, border);
    icons::draw_icon(ui.painter(), rect.center(), module_id, 16.0_f32, fg);

    if let Some(b) = badge {
        let (_, dot_fg) = badge_colors(b.tone);
        let dot_pos = egui::pos2(rect.right() - 7.0_f32, rect.top() + 7.0_f32);
        ui.painter().circle_filled(dot_pos, 2.8_f32, dot_fg);
    }

    let tip = match badge {
        Some(b) => format!("{label} ({})", b.text),
        None => label.to_string(),
    };
    resp.on_hover_text(tip)
}

impl AladenHubApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let registry = ModuleRegistry::new();
        let mut state = HubState::new();
        state.registered_modules = registry.all().iter().map(|m| m.meta()).collect();
        state.load_persisted_settings();
        let applied_accent = state.accent_theme;
        let applied_custom_accent = state.custom_accent;
        let applied_theme_bg = state.theme_bg;
        let applied_font_style = state.font_style;
        let applied_font_size_pct = state.font_size_pct;
        configure_system_fonts(&cc.egui_ctx, applied_font_style);
        cc.egui_ctx
            .set_zoom_factor(applied_font_size_pct as f32 / 100.0_f32);
        set_accent_theme(applied_accent);
        set_custom_accent(applied_custom_accent);
        set_theme_bg(applied_theme_bg);
        apply_hud_style(&cc.egui_ctx);
        let init_level = if state.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::WindowLevel(init_level));
        let last_module_id = state.active_module_id.clone();
        Self {
            state,
            registry,
            applied_accent,
            applied_custom_accent,
            applied_theme_bg,
            applied_font_style,
            applied_font_size_pct,
            shadow_applied: false,
            prev_full_pos: None,
            prev_full_size: Vec2::new(960.0_f32, 680.0_f32),
            mini_anchor_pos: None,
            mini_peeking: false,
            drag_grab_local: None,
            mini_drag_start: None,
            window_anim: None,
            last_module_id,
            module_switch_at: None,
        }
    }

    fn start_window_anim(
        &mut self,
        ctx: &egui::Context,
        from_pos: egui::Pos2,
        from_size: Vec2,
        to_pos: egui::Pos2,
        to_size: Vec2,
        duration_ms: f32,
        set_mini_on_end: Option<bool>,
    ) {
        if self.state.reduce_motion {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(to_pos));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(to_size));
            if let Some(m) = set_mini_on_end {
                self.state.mini_mode = m;
            }
            self.window_anim = None;
            return;
        }
        let scaled_ms = duration_ms * self.state.anim_speed.multiplier();
        self.window_anim = Some(WindowAnim {
            from_pos,
            to_pos,
            from_size,
            to_size,
            started_at: Instant::now(),
            duration_secs: (scaled_ms / 1000.0_f32).max(0.01_f32),
            set_mini_on_end,
        });
    }

    fn tick_window_anim(&mut self, ctx: &egui::Context) {
        let Some(anim) = self.window_anim.as_ref() else {
            return;
        };
        let t = (anim.started_at.elapsed().as_secs_f32() / anim.duration_secs).clamp(0.0_f32, 1.0_f32);
        let eased = 1.0_f32 - (1.0_f32 - t).powi(3);
        let pos = anim.from_pos.lerp(anim.to_pos, eased);
        let size = anim.from_size + (anim.to_size - anim.from_size) * eased;
        let done = t >= 1.0_f32;
        let finish_mini = anim.set_mini_on_end;

        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));

        if done {
            if let Some(m) = finish_mini {
                self.state.mini_mode = m;
            }
            self.window_anim = None;
        } else {
            ctx.request_repaint();
        }
    }

    fn mini_bar_size(&self, monitor_size: Option<Vec2>) -> Vec2 {
        if self.state.dock_side.is_horizontal() {
            let max_w = monitor_size
                .map(|m| (m.x - 16.0_f32).max(260.0_f32))
                .unwrap_or(540.0_f32);
            Vec2::new(540.0_f32.min(max_w), 64.0_f32)
        } else {
            Vec2::new(64.0_f32, 540.0_f32)
        }
    }

    fn hidden_edge_pos(
        &self,
        mon: Vec2,
        anchor: egui::Pos2,
        mini_sz: Vec2,
        peek: bool,
    ) -> egui::Pos2 {
        let lip = if peek { 28.0_f32 } else { 12.0_f32 };
        match self.state.dock_side {
            DockSide::Left => {
                let y = anchor.y.clamp(8.0_f32, (mon.y - mini_sz.y - 8.0_f32).max(8.0_f32));
                egui::pos2(-(mini_sz.x - lip), y)
            }
            DockSide::Right => {
                let y = anchor.y.clamp(8.0_f32, (mon.y - mini_sz.y - 8.0_f32).max(8.0_f32));
                egui::pos2(mon.x - lip, y)
            }
            DockSide::Top => {
                let x = anchor.x.clamp(8.0_f32, (mon.x - mini_sz.x - 8.0_f32).max(8.0_f32));
                egui::pos2(x, -(mini_sz.y - lip))
            }
            DockSide::Bottom => {
                let x = anchor.x.clamp(8.0_f32, (mon.x - mini_sz.x - 8.0_f32).max(8.0_f32));
                egui::pos2(x, mon.y - lip)
            }
        }
    }

    fn hide_mini_to_edge(&mut self, ctx: &egui::Context) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        let mini_sz = self.mini_bar_size(monitor_size);
        let anchor = outer_rect
            .map(|r| r.min)
            .or(self.mini_anchor_pos)
            .unwrap_or(egui::pos2(100.0_f32, 100.0_f32));
        self.mini_anchor_pos = Some(anchor);
        self.state.mini_hidden = true;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let target = self.hidden_edge_pos(mon, anchor, mini_sz, false);
            self.start_window_anim(ctx, r.min, r.size(), target, mini_sz, 160.0_f32, None);
            ctx.request_repaint();
        }
    }

    fn show_mini_from_edge(&mut self, ctx: &egui::Context) {
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.collapse_to_mini(ctx);
    }

    fn collapse_to_mini(&mut self, ctx: &egui::Context) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        if !self.state.mini_mode {
            if let Some(r) = outer_rect {
                if r.width() >= 400.0_f32 && r.height() >= 320.0_f32 {
                    self.prev_full_pos = Some(r.min);
                    self.prev_full_size = r.size();
                }
            }
        }
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        let target_size = self.mini_bar_size(monitor_size);
        let mini_w = target_size.x;
        let mini_h = target_size.y;

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let ref_center = self
                .mini_anchor_pos
                .take()
                .map(|p| p + target_size * 0.5_f32)
                .unwrap_or_else(|| r.center());
            let target_pos = match self.state.dock_side {
                DockSide::Left => {
                    let y = (ref_center.y - mini_h * 0.5_f32)
                        .clamp(8.0_f32, (mon.y - mini_h - 8.0_f32).max(8.0_f32));
                    egui::pos2(6.0_f32, y)
                }
                DockSide::Right => {
                    let y = (ref_center.y - mini_h * 0.5_f32)
                        .clamp(8.0_f32, (mon.y - mini_h - 8.0_f32).max(8.0_f32));
                    egui::pos2((mon.x - mini_w - 6.0_f32).max(6.0_f32), y)
                }
                DockSide::Top => {
                    let x = (ref_center.x - mini_w * 0.5_f32)
                        .clamp(8.0_f32, (mon.x - mini_w - 8.0_f32).max(8.0_f32));
                    egui::pos2(x, 6.0_f32)
                }
                DockSide::Bottom => {
                    let x = (ref_center.x - mini_w * 0.5_f32)
                        .clamp(8.0_f32, (mon.x - mini_w - 8.0_f32).max(8.0_f32));
                    egui::pos2(x, (mon.y - mini_h - 52.0_f32).max(8.0_f32))
                }
            };
            self.start_window_anim(ctx, r.min, r.size(), target_pos, target_size, 200.0_f32, Some(true));
            ctx.request_repaint();
        } else {
            self.state.mini_mode = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target_size));
        }
    }

    fn expand_to_full(&mut self, ctx: &egui::Context, drop_pos: Option<egui::Pos2>) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        self.state.mini_mode = false;
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        let target_size = Vec2::new(
            self.prev_full_size.x.max(760.0_f32),
            self.prev_full_size.y.max(540.0_f32),
        );

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let max_x = (mon.x - target_size.x - 8.0_f32).max(8.0_f32);
            let max_y = (mon.y - target_size.y - 8.0_f32).max(8.0_f32);
            let desired = if let Some(p) = drop_pos {
                p
            } else if let Some(prev) = self.prev_full_pos {
                prev
            } else {
                match self.state.dock_side {
                    DockSide::Left => egui::pos2(10.0_f32, r.center().y - target_size.y * 0.5_f32),
                    DockSide::Right => egui::pos2(max_x, r.center().y - target_size.y * 0.5_f32),
                    DockSide::Top => egui::pos2(r.center().x - target_size.x * 0.5_f32, 10.0_f32),
                    DockSide::Bottom => egui::pos2(r.center().x - target_size.x * 0.5_f32, max_y),
                }
            };
            let clamped = egui::pos2(
                desired.x.clamp(8.0_f32, max_x),
                desired.y.clamp(8.0_f32, max_y),
            );
            self.start_window_anim(ctx, r.min, r.size(), clamped, target_size, 190.0_f32, None);
            ctx.request_repaint();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target_size));
        }
    }

    fn toggle_mini_mode(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode {
            self.expand_to_full(ctx, None);
        } else {
            self.collapse_to_mini(ctx);
        }
    }

    fn handle_frameless_resize(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode || self.window_anim.is_some() || self.drag_grab_local.is_some() {
            return;
        }
        let screen = ctx.screen_rect();
        if screen.width() >= 520.0_f32 && screen.height() >= 360.0_f32 {
            self.prev_full_size = screen.size();
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };

        let edge = 6.0_f32;
        let corner = 12.0_f32;
        let left = pos.x <= screen.left() + edge;
        let right = pos.x >= screen.right() - edge;
        let top = pos.y <= screen.top() + edge;
        let bottom = pos.y >= screen.bottom() - edge;

        let dir = if (pos.x <= screen.left() + corner && pos.y <= screen.top() + corner)
            && (left || top)
        {
            Some(egui::ResizeDirection::NorthWest)
        } else if (pos.x >= screen.right() - corner && pos.y <= screen.top() + corner)
            && (right || top)
        {
            Some(egui::ResizeDirection::NorthEast)
        } else if (pos.x <= screen.left() + corner && pos.y >= screen.bottom() - corner)
            && (left || bottom)
        {
            Some(egui::ResizeDirection::SouthWest)
        } else if (pos.x >= screen.right() - corner && pos.y >= screen.bottom() - corner)
            && (right || bottom)
        {
            Some(egui::ResizeDirection::SouthEast)
        } else if left {
            Some(egui::ResizeDirection::West)
        } else if right {
            Some(egui::ResizeDirection::East)
        } else if top {
            Some(egui::ResizeDirection::North)
        } else if bottom {
            Some(egui::ResizeDirection::South)
        } else {
            None
        };

        let Some(dir) = dir else {
            return;
        };

        let cursor = match dir {
            egui::ResizeDirection::North | egui::ResizeDirection::South => {
                egui::CursorIcon::ResizeVertical
            }
            egui::ResizeDirection::East | egui::ResizeDirection::West => {
                egui::CursorIcon::ResizeHorizontal
            }
            egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                egui::CursorIcon::ResizeNwSe
            }
            egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                egui::CursorIcon::ResizeNeSw
            }
        };
        ctx.set_cursor_icon(cursor);

        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }

    /// Oscillation-free software drag using invariant screen cursor = outer_rect.min + pointer_local.
    fn handle_manual_drag(&mut self, ctx: &egui::Context, resp: &egui::Response, is_mini: bool) {
        if self.window_anim.is_some() {
            return;
        }
        let (outer_rect, monitor_size, pointer_local) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size, i.pointer.interact_pos())
        });
        let Some(rect) = outer_rect else {
            return;
        };

        if resp.drag_started() {
            if let Some(p) = pointer_local {
                let screen = ctx.screen_rect();
                let on_resize_edge = !is_mini
                    && (p.y <= screen.top() + 6.0_f32
                        || p.x <= screen.left() + 6.0_f32
                        || p.x >= screen.right() - 6.0_f32);
                if !on_resize_edge {
                    self.drag_grab_local = Some(p.to_vec2());
                }
            }
            if is_mini {
                self.mini_drag_start = Some(rect.min);
            }
        }

        if resp.dragged() {
            if let (Some(grab), Some(p)) = (self.drag_grab_local, pointer_local) {
                // screen_cursor = rect.min + p.to_vec2() is invariant to window movement
                let target_pos = rect.min + p.to_vec2() - grab;
                if (target_pos - rect.min).length_sq() >= 0.5_f32 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(target_pos));
                }

                if is_mini {
                    if let Some(start) = self.mini_drag_start {
                        let pull = match self.state.dock_side {
                            DockSide::Left => target_pos.x - start.x,
                            DockSide::Right => start.x - target_pos.x,
                            DockSide::Top => target_pos.y - start.y,
                            DockSide::Bottom => start.y - target_pos.y,
                        };
                        if pull >= 90.0_f32 {
                            self.expand_to_full(ctx, Some(target_pos));
                            return;
                        }
                    }
                }
            }
        }

        if resp.drag_stopped() {
            self.drag_grab_local = None;
            if is_mini {
                self.mini_drag_start = None;
                if let Some(mon) = monitor_size {
                    let c = rect.center();
                    let edges = [
                        (c.x, DockSide::Left),
                        ((mon.x - c.x).max(0.0_f32), DockSide::Right),
                        (c.y, DockSide::Top),
                        ((mon.y - c.y).max(0.0_f32), DockSide::Bottom),
                    ];
                    let next_side = edges
                        .into_iter()
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, side)| side)
                        .unwrap_or(self.state.dock_side);
                    if self.state.dock_side != next_side {
                        self.state.dock_side = next_side;
                        self.state.save_settings();
                    }
                    self.collapse_to_mini(ctx);
                }
            } else if let Some(mon) = monitor_size {
                let snapped = if rect.left() <= 28.0_f32 {
                    Some(DockSide::Left)
                } else if rect.right() >= mon.x - 28.0_f32 {
                    Some(DockSide::Right)
                } else if rect.top() <= 28.0_f32 {
                    Some(DockSide::Top)
                } else if rect.bottom() >= mon.y - 60.0_f32 {
                    Some(DockSide::Bottom)
                } else {
                    None
                };
                if let Some(side) = snapped {
                    if self.state.dock_side != side {
                        self.state.dock_side = side;
                        self.state.save_settings();
                    }
                    self.collapse_to_mini(ctx);
                }
            }
        }
    }

    fn open_command_palette(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode {
            self.toggle_mini_mode(ctx);
        }
        self.state.cmd_palette_open = true;
        self.state.cmd_palette_query.clear();
        self.state.cmd_palette_selected = 0;
        self.state.cmd_palette_just_opened = true;
    }

    fn execute_palette_entry(&mut self, entry: PaletteEntry) {
        match entry {
            PaletteEntry::Module { id, .. } => {
                self.state.active_module_id = id.to_string();
            }
            PaletteEntry::Action(action) => {
                let name = action.name.clone();
                if let Err(e) = self.state.launcher.run(&action) {
                    self.state.notify(&format!("Launch failed: {e}"));
                } else {
                    self.state.notify(&format!("Launched {name}"));
                }
            }
        }
        self.state.cmd_palette_open = false;
        self.state.cmd_palette_query.clear();
        self.state.cmd_palette_selected = 0;
    }

    fn render_floating_toast(&mut self, ctx: &egui::Context) {
        let Some((ref msg, expires)) = self.state.toast_message else {
            return;
        };
        let now = Instant::now();
        if now >= expires {
            self.state.toast_message = None;
            return;
        }
        let remaining = (expires - now).as_secs_f32();
        let alpha = (remaining / 0.4_f32).clamp(0.0_f32, 1.0_f32);
        let msg_text = msg.clone();
        let is_err = {
            let lower = msg_text.to_lowercase();
            lower.contains("error") || lower.contains("failed")
        };
        let dot_color = if is_err { STATUS_DANGER } else { STATUS_SUCCESS };
        let bottom_offset = if self.state.dock_side == DockSide::Bottom {
            -68.0_f32
        } else {
            -18.0_f32
        };

        let screen = ctx.screen_rect();
        let fg = text_primary();
        let galley = ctx.fonts(|f| {
            f.layout_no_wrap(msg_text.clone(), FontId::proportional(12.0_f32), fg)
        });
        let toast_w = (galley.size().x + 48.0_f32).min((screen.width() - 32.0_f32).max(120.0_f32));
        let toast_h = 32.0_f32;
        let toast_pos = egui::pos2(
            (screen.center().x - toast_w * 0.5_f32).round(),
            (screen.bottom() + bottom_offset - toast_h).round(),
        );

        egui::Area::new(egui::Id::new("floating_toast"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(toast_pos)
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                let frame = egui::Frame::none()
                    .fill(bg_elevated())
                    .stroke(Stroke::new(1.0_f32, border_strong()))
                    .rounding(Rounding::same(99.0_f32))
                    .inner_margin(Margin::symmetric(14.0_f32, 7.0_f32))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0_f32, 6.0_f32),
                        blur: 16.0_f32,
                        spread: 0.0_f32,
                        color: Color32::from_black_alpha(150),
                    });
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0_f32;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(8.0_f32), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.5_f32, dot_color);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&msg_text).size(12.0_f32).color(fg),
                            )
                            .truncate(),
                        );
                    });
                });
            });
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    fn render_command_palette(&mut self, ctx: &egui::Context) {
        if !self.state.cmd_palette_open {
            return;
        }

        let theme = self.state.accent_theme;
        let q = self.state.cmd_palette_query.trim().to_lowercase();

        let mut entries: Vec<PaletteEntry> = Vec::new();
        for m in self.registry.all() {
            let meta = m.meta();
            if q.is_empty()
                || meta.name.to_lowercase().contains(&q)
                || meta.id.to_lowercase().contains(&q)
                || meta.description.to_lowercase().contains(&q)
            {
                entries.push(PaletteEntry::Module {
                    id: meta.id,
                    name: meta.name,
                    description: meta.description,
                    icon: meta.icon,
                });
            }
        }
        for action in self.state.launcher.list_actions(false) {
            if q.is_empty()
                || action.name.to_lowercase().contains(&q)
                || action.subtitle.to_lowercase().contains(&q)
                || action.kind.to_lowercase().contains(&q)
            {
                entries.push(PaletteEntry::Action(action));
            }
        }

        if entries.is_empty() {
            self.state.cmd_palette_selected = 0;
        } else if self.state.cmd_palette_selected >= entries.len() {
            self.state.cmd_palette_selected = entries.len() - 1;
        }

        let mut close_requested = false;
        let mut run_index: Option<usize> = None;

        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                close_requested = true;
            }
            if !entries.is_empty() {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    self.state.cmd_palette_selected =
                        (self.state.cmd_palette_selected + 1) % entries.len();
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    self.state.cmd_palette_selected = if self.state.cmd_palette_selected == 0 {
                        entries.len() - 1
                    } else {
                        self.state.cmd_palette_selected - 1
                    };
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    run_index = Some(self.state.cmd_palette_selected);
                }
            }
        });

        // Dim backdrop
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("cmd_palette_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(150));
                if resp.clicked() {
                    close_requested = true;
                }
            });

        // Floating palette dialog
        let modal_w = (screen.width() - 36.0_f32).clamp(280.0_f32, 500.0_f32);
        egui::Area::new(egui::Id::new("cmd_palette_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0_f32, 68.0_f32))
            .show(ctx, |ui| {
                let frame = egui::Frame::none()
                    .fill(bg_elevated())
                    .stroke(Stroke::new(1.0_f32, border_strong()))
                    .rounding(Rounding::same(12.0_f32))
                    .inner_margin(Margin::same(12.0_f32))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0_f32, 10.0_f32),
                        blur: 24.0_f32,
                        spread: 0.0_f32,
                        color: Color32::from_black_alpha(180),
                    });

                frame.show(ui, |ui| {
                    ui.set_width(modal_w);

                    // Search input row
                    egui::Frame::none()
                        .fill(bg_input())
                        .stroke(Stroke::new(1.0_f32, active_accent_border()))
                        .rounding(Rounding::same(8.0_f32))
                        .inner_margin(Margin::symmetric(10.0_f32, 8.0_f32))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("🔍").size(13.0_f32).color(theme.accent()));
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.state.cmd_palette_query)
                                        .frame(false)
                                        .desired_width(ui.available_width() - 38.0_f32)
                                        .hint_text("Switch module or run launcher action..."),
                                );
                                if self.state.cmd_palette_just_opened {
                                    resp.request_focus();
                                    self.state.cmd_palette_just_opened = false;
                                }
                                if resp.changed() {
                                    self.state.cmd_palette_selected = 0;
                                }
                                ui.label(
                                    RichText::new("ESC")
                                        .size(10.0_f32)
                                        .monospace()
                                        .color(text_muted()),
                                );
                            });
                        });

                    ui.add_space(8.0_f32);

                    egui::ScrollArea::vertical()
                        .max_height(300.0_f32)
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.add_space(16.0_f32);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("No matching modules or launcher actions")
                                            .size(12.5_f32)
                                            .color(text_muted()),
                                    );
                                });
                                ui.add_space(16.0_f32);
                            } else {
                                for (idx, entry) in entries.iter().enumerate() {
                                    let is_sel = idx == self.state.cmd_palette_selected;
                                    let (icon, title, subtitle, tag) = match entry {
                                        PaletteEntry::Module {
                                            icon,
                                            name,
                                            description,
                                            ..
                                        } => (*icon, *name, *description, "Module"),
                                        PaletteEntry::Action(a) => {
                                            ("⚡", a.name.as_str(), a.subtitle.as_str(), a.kind.as_str())
                                        }
                                    };

                                    let row_w = ui.available_width();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 42.0_f32),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        self.state.cmd_palette_selected = idx;
                                    }

                                    let bg = if is_sel {
                                        active_accent_bg()
                                    } else if resp.hovered() {
                                        bg_hover()
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let border = if is_sel {
                                        Stroke::new(1.0_f32, active_accent_border())
                                    } else {
                                        Stroke::NONE
                                    };
                                    ui.painter().rect(rect, Rounding::same(8.0_f32), bg, border);

                                    if is_sel {
                                        let bar = Rect::from_min_size(
                                            rect.left_top() + Vec2::new(2.0_f32, 7.0_f32),
                                            Vec2::new(3.0_f32, rect.height() - 14.0_f32),
                                        );
                                        ui.painter().rect_filled(
                                            bar,
                                            Rounding::same(2.0_f32),
                                            theme.accent(),
                                        );
                                    }

                                    ui.painter().text(
                                        egui::pos2(rect.left() + 14.0_f32, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        icon,
                                        FontId::proportional(15.0_f32),
                                        if is_sel { theme.accent() } else { text_primary() },
                                    );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 40.0_f32, rect.top() + 13.0_f32),
                                        Align2::LEFT_CENTER,
                                        title,
                                        FontId::proportional(13.0_f32),
                                        if is_sel { Color32::WHITE } else { text_primary() },
                                    );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 40.0_f32, rect.bottom() - 11.0_f32),
                                        Align2::LEFT_CENTER,
                                        subtitle,
                                        FontId::proportional(11.0_f32),
                                        text_muted(),
                                    );

                                    // Right-aligned tag pill
                                    let tag_galley = ui.painter().layout_no_wrap(
                                        tag.to_string(),
                                        FontId::monospace(10.0_f32),
                                        if is_sel { theme.hover() } else { text_muted() },
                                    );
                                    let tag_w = tag_galley.size().x + 12.0_f32;
                                    let tag_rect = Rect::from_min_size(
                                        egui::pos2(
                                            rect.right() - tag_w - 8.0_f32,
                                            rect.center().y - 9.0_f32,
                                        ),
                                        Vec2::new(tag_w, 18.0_f32),
                                    );
                                    ui.painter().rect_filled(
                                        tag_rect,
                                        Rounding::same(99.0_f32),
                                        if is_sel { bg_primary() } else { bg_input() },
                                    );
                                    ui.painter().galley(
                                        egui::pos2(
                                            tag_rect.center().x - tag_galley.size().x * 0.5_f32,
                                            tag_rect.center().y - tag_galley.size().y * 0.5_f32,
                                        ),
                                        tag_galley,
                                        if is_sel { theme.hover() } else { text_muted() },
                                    );

                                    if resp.clicked() {
                                        run_index = Some(idx);
                                    }
                                    ui.add_space(2.0_f32);
                                }
                            }
                        });

                    ui.add_space(6.0_f32);
                    let footer_rect = ui.available_rect_before_wrap();
                    ui.painter().hline(
                        footer_rect.left()..=footer_rect.right(),
                        footer_rect.top(),
                        Stroke::new(1.0_f32, border_subtle()),
                    );
                    ui.add_space(6.0_f32);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("↑↓ Navigate   ·   ↵ Open / Run   ·   Esc Close")
                                .size(11.0_f32)
                                .color(text_muted()),
                        );
                    });
                });
            });

        if let Some(idx) = run_index {
            if idx < entries.len() {
                let selected = entries.swap_remove(idx);
                self.execute_palette_entry(selected);
            }
        } else if close_requested {
            self.state.cmd_palette_open = false;
        }
    }

    fn render_dock_contents(&mut self, ui: &mut egui::Ui) {
        let max_rect = ui.max_rect();
        let bg_chrome = color_with_opacity(bg_chrome(), self.state.window_opacity);
        let entries: Vec<_> = self
            .state
            .module_order
            .iter()
            .filter_map(|id| {
                let m = self.registry.get(id)?;
                let meta = m.meta();
                if meta.id == "settings" {
                    return None;
                }
                let cfg = self
                    .state
                    .module_configs
                    .get(meta.id)
                    .cloned()
                    .unwrap_or_else(|| ModuleConfig::default_for(meta.default_pinned));
                if cfg.enabled && cfg.pinned {
                    Some((meta, m.badge(&self.state)))
                } else {
                    None
                }
            })
            .collect();

        if self.state.dock_side.is_horizontal() {
            let divider_y = match self.state.dock_side {
                DockSide::Top => max_rect.bottom() + 6.0_f32,
                DockSide::Bottom => max_rect.top() - 6.0_f32,
                _ => max_rect.bottom(),
            };
            ui.painter().hline(
                (max_rect.left() - 10.0_f32)..=(max_rect.right() + 10.0_f32),
                divider_y,
                Stroke::new(1.0_f32, border_subtle()),
            );
            let scroll_out = egui::ScrollArea::horizontal()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        for (meta, badge) in entries {
                            let selected = self.state.active_module_id == meta.id;
                            if dock_icon_button(ui, meta.id, meta.name, badge.as_ref(), selected)
                                .clicked()
                            {
                                self.state.active_module_id = meta.id.to_string();
                            }
                            ui.add_space(4.0_f32);
                        }
                    });
                });
            paint_horizontal_edge_fade_indicators(
                ui,
                scroll_out.inner_rect,
                scroll_out.content_size.x,
                scroll_out.state.offset.x,
                bg_chrome,
            );
        } else {
            let divider_x = match self.state.dock_side {
                DockSide::Right => max_rect.left() - 8.0_f32,
                DockSide::Left => max_rect.right() + 8.0_f32,
                _ => max_rect.left(),
            };
            ui.painter().vline(
                divider_x,
                (max_rect.top() - 10.0_f32)..=(max_rect.bottom() + 10.0_f32),
                Stroke::new(1.0_f32, border_subtle()),
            );
            let scroll_out = egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        for (meta, badge) in entries {
                            let selected = self.state.active_module_id == meta.id;
                            if dock_icon_button(ui, meta.id, meta.name, badge.as_ref(), selected)
                                .clicked()
                            {
                                self.state.active_module_id = meta.id.to_string();
                            }
                            ui.add_space(4.0_f32);
                        }
                    });
                });
            paint_edge_fade_indicators(
                ui,
                scroll_out.inner_rect,
                scroll_out.content_size.y,
                scroll_out.state.offset.y,
                bg_chrome,
            );
        }
    }
}

impl eframe::App for AladenHubApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.shadow_applied {
            self.shadow_applied = true;
            apply_native_window_shadow();
        }
        self.tick_window_anim(ctx);
        self.handle_frameless_resize(ctx);

        // Keep egui style, theme colors, font style, and font zoom synchronized
        if self.state.accent_theme != self.applied_accent
            || self.state.custom_accent != self.applied_custom_accent
            || self.state.theme_bg != self.applied_theme_bg
        {
            self.applied_accent = self.state.accent_theme;
            self.applied_custom_accent = self.state.custom_accent;
            self.applied_theme_bg = self.state.theme_bg;
            set_custom_accent(self.applied_custom_accent);
            set_theme_bg(self.applied_theme_bg);
            apply_hud_style_with_theme(ctx, self.applied_accent);
        }
        if self.state.font_style != self.applied_font_style {
            self.applied_font_style = self.state.font_style;
            configure_system_fonts(ctx, self.applied_font_style);
        }
        if self.state.font_size_pct != self.applied_font_size_pct {
            self.applied_font_size_pct = self.state.font_size_pct;
            ctx.set_zoom_factor(self.applied_font_size_pct as f32 / 100.0_f32);
        }

        // Global Ctrl+K shortcut to toggle Command Palette
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            if self.state.cmd_palette_open {
                self.state.cmd_palette_open = false;
            } else {
                self.open_command_palette(ctx);
            }
        }

        // Global Alt+1..9 shortcut to switch visible dock tabs
        let num_keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        let mut alt_slot: Option<usize> = None;
        ctx.input_mut(|i| {
            for (idx, key) in num_keys.iter().enumerate() {
                if i.consume_key(egui::Modifiers::ALT, *key) {
                    alt_slot = Some(idx);
                    break;
                }
            }
        });
        if let Some(slot_idx) = alt_slot {
            let visible_ids: Vec<String> = self
                .state
                .module_order
                .iter()
                .filter(|id| {
                    if id.as_str() == "settings" {
                        return false;
                    }
                    let default_pinned = self
                        .registry
                        .get(id)
                        .map(|m| m.meta().default_pinned)
                        .unwrap_or(false);
                    let cfg = self
                        .state
                        .module_configs
                        .get(id.as_str())
                        .cloned()
                        .unwrap_or_else(|| ModuleConfig::default_for(default_pinned));
                    cfg.enabled && cfg.pinned
                })
                .cloned()
                .collect();
            if let Some(target_id) = visible_ids.get(slot_idx) {
                self.state.active_module_id = target_id.clone();
            }
        }

        let theme = self.state.accent_theme;
        let bg_primary = color_with_opacity(bg_primary(), self.state.window_opacity);
        let bg_chrome = color_with_opacity(bg_chrome(), self.state.window_opacity);

        if self.state.mini_mode {
            if self.state.mini_hidden {
                let (outer_rect, monitor_size) = ctx.input(|i| {
                    let vp = i.viewport();
                    (vp.outer_rect, vp.monitor_size)
                });
                let peek = self.mini_peeking;
                let tucked_frame = egui::Frame::none()
                    .fill(bg_primary)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if peek {
                            active_accent_border()
                        } else {
                            border_strong()
                        },
                    ))
                    .rounding(Rounding::same(12.0_f32));

                let mut clicked_restore = false;
                let mut hovered_now = false;
                egui::CentralPanel::default()
                    .frame(tucked_frame)
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        let resp = ui.interact(
                            rect,
                            ui.id().with("mini_hidden_handle"),
                            egui::Sense::click(),
                        );
                        hovered_now =
                            resp.hovered() || ctx.input(|i| i.pointer.hover_pos().is_some());
                        clicked_restore = resp.clicked();

                        // Paint subtle grab pill in the exposed edge strip
                        let pill_col = if peek { active_accent() } else { text_muted() };
                        let pill = match self.state.dock_side {
                            DockSide::Left => Rect::from_center_size(
                                egui::pos2(rect.right() - 6.0_f32, rect.center().y),
                                Vec2::new(3.5_f32, 48.0_f32),
                            ),
                            DockSide::Right => Rect::from_center_size(
                                egui::pos2(rect.left() + 6.0_f32, rect.center().y),
                                Vec2::new(3.5_f32, 48.0_f32),
                            ),
                            DockSide::Top => Rect::from_center_size(
                                egui::pos2(rect.center().x, rect.bottom() - 6.0_f32),
                                Vec2::new(48.0_f32, 3.5_f32),
                            ),
                            DockSide::Bottom => Rect::from_center_size(
                                egui::pos2(rect.center().x, rect.top() + 6.0_f32),
                                Vec2::new(48.0_f32, 3.5_f32),
                            ),
                        };
                        ui.painter()
                            .rect_filled(pill, Rounding::same(99.0_f32), pill_col);
                    });

                if clicked_restore {
                    self.show_mini_from_edge(ctx);
                } else if self.window_anim.is_none() {
                    if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
                        let anchor = self.mini_anchor_pos.unwrap_or(r.min);
                        let mini_sz = self.mini_bar_size(Some(mon));
                        if hovered_now && !self.mini_peeking {
                            self.mini_peeking = true;
                            let target = self.hidden_edge_pos(mon, anchor, mini_sz, true);
                            self.start_window_anim(
                                ctx,
                                r.min,
                                r.size(),
                                target,
                                mini_sz,
                                110.0_f32,
                                None,
                            );
                        } else if !hovered_now && self.mini_peeking {
                            self.mini_peeking = false;
                            let target = self.hidden_edge_pos(mon, anchor, mini_sz, false);
                            self.start_window_anim(
                                ctx,
                                r.min,
                                r.size(),
                                target,
                                mini_sz,
                                130.0_f32,
                                None,
                            );
                        }
                    }
                }
                return;
            }

            let is_horiz = self.state.dock_side.is_horizontal();
            let mini_frame = egui::Frame::none()
                .fill(bg_primary)
                .stroke(Stroke::new(1.0_f32, border_strong()))
                .rounding(Rounding::same(12.0_f32))
                .inner_margin(if is_horiz {
                    Margin::symmetric(10.0_f32, 8.0_f32)
                } else {
                    Margin::symmetric(8.0_f32, 10.0_f32)
                });

            egui::CentralPanel::default()
                .frame(mini_frame)
                .show(ctx, |ui| {
                    let top_drag = ui.interact(
                        ui.max_rect(),
                        ui.id().with("mini_drag"),
                        egui::Sense::drag(),
                    );
                    self.handle_manual_drag(ctx, &top_drag, true);

                    let items: Vec<_> = self
                        .state
                        .module_order
                        .iter()
                        .filter_map(|id| {
                            let m = self.registry.get(id)?;
                            let meta = m.meta();
                            if meta.id == "settings" {
                                return None;
                            }
                            let cfg = self
                                .state
                                .module_configs
                                .get(meta.id)
                                .cloned()
                                .unwrap_or_else(|| ModuleConfig::default_for(meta.default_pinned));
                            if cfg.enabled
                                && (cfg.mini_pinned || meta.id == self.state.active_module_id)
                            {
                                Some((meta, m.badge(&self.state)))
                            } else {
                                None
                            }
                        })
                        .collect();

                    if is_horiz {
                        ui.horizontal_centered(|ui| {
                            if header_icon_pill(
                                ui,
                                "expand",
                                "Expand to Full Mode",
                                false,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.toggle_mini_mode(ctx);
                            }
                            if header_icon_pill(
                                ui,
                                "tuck",
                                "Hide to screen edge",
                                false,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.hide_mini_to_edge(ctx);
                            }

                            ui.add_space(4.0_f32);
                            let (sep_rect, _) = ui.allocate_exact_size(
                                Vec2::new(6.0_f32, 26.0_f32),
                                egui::Sense::hover(),
                            );
                            ui.painter().vline(
                                sep_rect.center().x,
                                sep_rect.top()..=sep_rect.bottom(),
                                Stroke::new(1.0_f32, border_subtle()),
                            );
                            ui.add_space(4.0_f32);

                            let mini_out = egui::ScrollArea::horizontal()
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal_centered(|ui| {
                                        for (meta, badge) in items {
                                            let selected = self.state.active_module_id == meta.id;
                                            if dock_icon_button(
                                                ui,
                                                meta.id,
                                                meta.name,
                                                badge.as_ref(),
                                                selected,
                                            )
                                            .clicked()
                                            {
                                                if selected {
                                                    self.toggle_mini_mode(ctx);
                                                } else {
                                                    self.state.active_module_id =
                                                        meta.id.to_string();
                                                }
                                            }
                                            ui.add_space(4.0_f32);
                                        }
                                    });
                                });
                            paint_horizontal_edge_fade_indicators(
                                ui,
                                mini_out.inner_rect,
                                mini_out.content_size.x,
                                mini_out.state.offset.x,
                                bg_primary,
                            );
                        });
                    } else {
                        ui.vertical_centered(|ui| {
                            if header_icon_pill(
                                ui,
                                "expand",
                                "Expand to Full Mode",
                                false,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.toggle_mini_mode(ctx);
                            }
                            if header_icon_pill(
                                ui,
                                "tuck",
                                "Hide to screen edge",
                                false,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.hide_mini_to_edge(ctx);
                            }

                            ui.add_space(6.0_f32);
                            let sep_rect = ui.available_rect_before_wrap();
                            ui.painter().hline(
                                (sep_rect.left() + 6.0_f32)..=(sep_rect.right() - 6.0_f32),
                                sep_rect.top(),
                                Stroke::new(1.0_f32, border_subtle()),
                            );
                            ui.add_space(8.0_f32);

                            let mini_out = egui::ScrollArea::vertical()
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        for (meta, badge) in items {
                                            let selected = self.state.active_module_id == meta.id;
                                            if dock_icon_button(
                                                ui,
                                                meta.id,
                                                meta.name,
                                                badge.as_ref(),
                                                selected,
                                            )
                                            .clicked()
                                            {
                                                if selected {
                                                    self.toggle_mini_mode(ctx);
                                                } else {
                                                    self.state.active_module_id =
                                                        meta.id.to_string();
                                                }
                                            }
                                            if selected {
                                                if let Some(active_mod) =
                                                    self.registry.get(meta.id)
                                                {
                                                    active_mod
                                                        .render_mini_detail(ui, &mut self.state);
                                                }
                                            }
                                            ui.add_space(4.0_f32);
                                        }
                                    });
                                });
                            paint_edge_fade_indicators(
                                ui,
                                mini_out.inner_rect,
                                mini_out.content_size.y,
                                mini_out.state.offset.y,
                                bg_primary,
                            );
                        });
                    }
                });
            return;
        }

        let header_frame = egui::Frame::none()
            .fill(bg_chrome)
            .inner_margin(Margin::symmetric(14.0_f32, 0.0_f32));

        egui::TopBottomPanel::top("hud_header")
            .exact_height(44.0_f32)
            .frame(header_frame)
            .show(ctx, |ui| {
                let max_rect = ui.max_rect();
                let drag_resp = ui.interact(
                    max_rect,
                    ui.id().with("titlebar_drag"),
                    egui::Sense::drag(),
                );
                self.handle_manual_drag(ctx, &drag_resp, false);

                // Subtle bottom hairline separator
                ui.painter().hline(
                    max_rect.left()..=max_rect.right(),
                    max_rect.bottom(),
                    Stroke::new(1.0_f32, border_subtle()),
                );

                ui.centered_and_justified(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0_f32;
                        ui.label(
                            RichText::new("Aladen")
                                .size(13.0_f32)
                                .strong()
                                .color(text_primary()),
                        );
                        ui.label(RichText::new("/").size(12.0_f32).color(border_strong()));
                        let active_label = self
                            .registry
                            .get(&self.state.active_module_id)
                            .map(|m| m.meta().name)
                            .unwrap_or("Hub");
                        ui.label(
                            RichText::new(active_label)
                                .size(12.5_f32)
                                .color(text_muted()),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0_f32;

                            if header_icon_pill(ui, "close", "Close", false, true, theme).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if header_icon_pill(ui, "minus", "Minimize", false, false, theme).clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                            }

                            // Vertical divider between window controls and HUD toggles
                            let (div_rect, _) = ui.allocate_exact_size(
                                Vec2::new(7.0_f32, 14.0_f32),
                                egui::Sense::hover(),
                            );
                            ui.painter().vline(
                                div_rect.center().x,
                                div_rect.top()..=div_rect.bottom(),
                                Stroke::new(1.0_f32, border_subtle()),
                            );

                            if header_icon_pill(
                                ui,
                                "mini",
                                "Collapse to Mini Bar",
                                false,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.toggle_mini_mode(ctx);
                            }

                            let is_settings = self.state.active_module_id == "settings";
                            if header_icon_pill(
                                ui,
                                "settings",
                                if is_settings { "Close Settings" } else { "Settings" },
                                is_settings,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.state.active_module_id = if is_settings {
                                    "launcher".to_string()
                                } else {
                                    "settings".to_string()
                                };
                            }

                            if header_icon_pill(
                                ui,
                                "eye",
                                "Toggle Always on Top",
                                self.state.always_on_top,
                                false,
                                theme,
                            )
                            .clicked()
                            {
                                self.state.always_on_top = !self.state.always_on_top;
                                let level = if self.state.always_on_top {
                                    egui::WindowLevel::AlwaysOnTop
                                } else {
                                    egui::WindowLevel::Normal
                                };
                                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                                self.state.save_settings();
                            }
                        });
                    });
                });
            });

        let dock_frame = egui::Frame::none()
            .fill(bg_chrome)
            .inner_margin(if self.state.dock_side.is_horizontal() {
                Margin::symmetric(10.0_f32, 6.0_f32)
            } else {
                Margin::symmetric(8.0_f32, 10.0_f32)
            });

        match self.state.dock_side {
            DockSide::Right => {
                egui::SidePanel::right("module_dock_right")
                    .exact_width(56.0_f32)
                    .resizable(false)
                    .frame(dock_frame)
                    .show(ctx, |ui| self.render_dock_contents(ui));
            }
            DockSide::Left => {
                egui::SidePanel::left("module_dock_left")
                    .exact_width(56.0_f32)
                    .resizable(false)
                    .frame(dock_frame)
                    .show(ctx, |ui| self.render_dock_contents(ui));
            }
            DockSide::Top => {
                egui::TopBottomPanel::top("module_dock_top")
                    .exact_height(52.0_f32)
                    .resizable(false)
                    .frame(dock_frame)
                    .show(ctx, |ui| self.render_dock_contents(ui));
            }
            DockSide::Bottom => {
                egui::TopBottomPanel::bottom("module_dock_bottom")
                    .exact_height(52.0_f32)
                    .resizable(false)
                    .frame(dock_frame)
                    .show(ctx, |ui| self.render_dock_contents(ui));
            }
        }

        if self.state.active_module_id != self.last_module_id {
            self.last_module_id = self.state.active_module_id.clone();
            if self.state.reduce_motion || self.state.tab_anim_style == TabAnimStyle::None {
                self.module_switch_at = None;
            } else {
                self.module_switch_at = Some(Instant::now());
            }
        }

        let content_frame = egui::Frame::none()
            .fill(bg_primary)
            .inner_margin(Margin::same(14.0_f32));

        egui::CentralPanel::default()
            .frame(content_frame)
            .show(ctx, |ui| {
                let mut anim_alpha = 1.0_f32;
                let mut offset = Vec2::ZERO;
                if let Some(started) = self.module_switch_at {
                    let dur = (0.18_f32 * self.state.anim_speed.multiplier()).max(0.01_f32);
                    let t = (started.elapsed().as_secs_f32() / dur).clamp(0.0_f32, 1.0_f32);
                    if t >= 1.0_f32 || self.state.reduce_motion || self.state.tab_anim_style == TabAnimStyle::None {
                        self.module_switch_at = None;
                    } else {
                        let eased = 1.0_f32 - (1.0_f32 - t).powi(3);
                        anim_alpha = eased;
                        let rem = 1.0_f32 - eased;
                        offset = match self.state.tab_anim_style {
                            TabAnimStyle::Lamp => match self.state.dock_side {
                                DockSide::Right => Vec2::new(rem * 18.0_f32, rem * 5.0_f32),
                                DockSide::Left => Vec2::new(-rem * 18.0_f32, rem * 5.0_f32),
                                DockSide::Top => Vec2::new(0.0_f32, -rem * 16.0_f32),
                                DockSide::Bottom => Vec2::new(0.0_f32, rem * 16.0_f32),
                            },
                            TabAnimStyle::Slide => match self.state.dock_side {
                                DockSide::Right => Vec2::new(rem * 28.0_f32, 0.0_f32),
                                DockSide::Left => Vec2::new(-rem * 28.0_f32, 0.0_f32),
                                DockSide::Top => Vec2::new(0.0_f32, -rem * 24.0_f32),
                                DockSide::Bottom => Vec2::new(0.0_f32, rem * 24.0_f32),
                            },
                            TabAnimStyle::Fade | TabAnimStyle::None => Vec2::ZERO,
                        };
                        ctx.request_repaint();
                    }
                }

                if let Some(module) = self.registry.get(&self.state.active_module_id) {
                    if offset != Vec2::ZERO || anim_alpha < 1.0_f32 {
                        let shifted = ui.available_rect_before_wrap().translate(offset);
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(shifted)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        child.multiply_opacity(anim_alpha);
                        module.render(&mut child, ctx, &mut self.state);
                    } else {
                        module.render(ui, ctx, &mut self.state);
                    }
                }
            });

        self.render_command_palette(ctx);
        self.render_floating_toast(ctx);
    }
}
