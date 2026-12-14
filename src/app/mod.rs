mod dock;
mod overlays;
mod settings_store;
mod window;

use crate::model::types::{AgentSource, AgentStatus};
use crate::module_api::ModuleMeta;
use crate::modules::bluetooth::BluetoothTab;
use crate::modules::diff_regex::DiffRegexTab;
use crate::modules::registry::ModuleRegistry;
use crate::modules::snippets::SnippetItem;
use crate::service::{
    agent_hud::AgentHudService, ai_ask::AiAskService, api_tester::ApiTesterService,
    bluetooth::BluetoothService, clipboard::ClipboardService, file_drop::FileDropService,
    launcher::LauncherService, monitor::MonitorService, ports::PortsService,
    quick_send::QuickSendService,
    task_runner::TaskRunnerService,
};
use crate::ui_kit::{
    active_accent, active_accent_border, apply_hud_style, apply_hud_style_with_theme, bg_chrome,
    bg_primary, border_strong, border_subtle, set_accent_theme, set_custom_accent, set_theme_bg,
    text_muted, text_primary, AccentTheme,
};
use dock::{
    dock_icon_button, header_icon_pill, paint_edge_fade_indicators,
    paint_horizontal_edge_fade_indicators,
};
use eframe::egui::{self, Color32, Margin, Rect, RichText, Rounding, Stroke, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use window::{apply_native_window_shadow, configure_system_fonts, WindowAnim};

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
#[serde(default)]
pub struct ModuleConfig {
    pub enabled: bool,
    pub pinned: bool,
    pub mini_pinned: bool,
    pub group: String,
}

impl Default for ModuleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pinned: true,
            mini_pinned: false,
            group: String::new(),
        }
    }
}

impl ModuleConfig {
    pub fn default_for(default_pinned: bool) -> Self {
        Self {
            enabled: true,
            pinned: true,
            mini_pinned: default_pinned,
            group: String::new(),
        }
    }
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
    pub dock_side_locked: bool,
    pub settings_tab: SettingsTab,
    pub settings_modules_filter: String,
    pub dragging_module_id: Option<String>,
    pub dock_grouped: bool,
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
    pub task_runner: TaskRunnerService,
    pub api_tester: ApiTesterService,
    pub file_drop: FileDropService,
    pub quick_send: QuickSendService,

    // Module UI states
    pub launcher_search: String,
    pub launcher_category_filter: Option<String>,
    pub launcher_grid: bool,
    pub launcher_show_add: bool,
    pub new_action_name: String,
    pub new_action_target: String,
    pub new_action_kind: String,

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
    pub ai_apply_detected: bool,
    pub ai_show_config: bool,
    pub ai_app_context: bool,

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

    // New utility modules state
    pub snippets_loaded: bool,
    pub snippets_list: Vec<SnippetItem>,
    pub snippets_search: String,
    pub snippets_cat_filter: Option<String>,
    pub snippets_show_add: bool,
    pub new_snippet_title: String,
    pub new_snippet_category: String,
    pub new_snippet_body: String,

    pub tasks_show_add: bool,
    pub new_task_name: String,
    pub new_task_cmd: String,
    pub new_task_cwd: String,

    pub api_method: String,
    pub api_url: String,
    pub api_headers: String,
    pub api_body: String,
    pub api_last_status: Option<(u16, u128)>,
    pub api_response_body: String,

    pub keep_awake: bool,
    pub touchpad_enabled: Option<bool>,

    pub diff_regex_tab: DiffRegexTab,
    pub regex_pattern: String,
    pub regex_input: String,
    pub regex_case_i: bool,
    pub regex_multiline: bool,
    pub diff_left: String,
    pub diff_right: String,

    pub quick_send_expiry_mins: u32,
    pub quick_send_stop_when_done: bool,
    pub quick_send_allow_upload: bool,
    pub quick_send_ip: Option<std::net::Ipv4Addr>,
    pub quick_send_qr: Option<(String, egui::TextureHandle)>,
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
            dock_side_locked: false,
            settings_tab: SettingsTab::General,
            settings_modules_filter: String::new(),
            dragging_module_id: None,
            dock_grouped: true,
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
            task_runner: TaskRunnerService::new(),
            api_tester: ApiTesterService::new(),
            file_drop: FileDropService::new(),
            quick_send: QuickSendService::new(),
            launcher_search: String::new(),
            launcher_category_filter: None,
            launcher_grid: true,
            launcher_show_add: false,
            new_action_name: String::new(),
            new_action_target: String::new(),
            new_action_kind: "Path".to_string(),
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
            ai_apply_detected: false,
            ai_show_config: false,
            ai_app_context: true,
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
            snippets_loaded: false,
            snippets_list: Vec::new(),
            snippets_search: String::new(),
            snippets_cat_filter: None,
            snippets_show_add: false,
            new_snippet_title: String::new(),
            new_snippet_category: String::new(),
            new_snippet_body: String::new(),
            tasks_show_add: false,
            new_task_name: String::new(),
            new_task_cmd: String::new(),
            new_task_cwd: std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            api_method: "GET".to_string(),
            api_url: String::new(),
            api_headers: String::new(),
            api_body: String::new(),
            api_last_status: None,
            api_response_body: String::new(),
            keep_awake: false,
            touchpad_enabled: None,
            diff_regex_tab: DiffRegexTab::Regex,
            regex_pattern: String::new(),
            regex_input: String::new(),
            regex_case_i: false,
            regex_multiline: false,
            diff_left: String::new(),
            diff_right: String::new(),
            quick_send_expiry_mins: 10,
            quick_send_stop_when_done: false,
            quick_send_allow_upload: true,
            quick_send_ip: None,
            quick_send_qr: None,
        }
    }

    pub fn notify(&mut self, msg: &str) {
        self.toast_message = Some((msg.to_string(), Instant::now() + Duration::from_secs(3)));
    }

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
    mini_side: Option<DockSide>,
    mini_peeking: bool,
    drag_grab_local: Option<Vec2>,
    drag_start_win_pos: Option<egui::Pos2>,
    mini_drag_start: Option<egui::Pos2>,
    window_anim: Option<WindowAnim>,
    last_module_id: String,
    module_switch_at: Option<Instant>,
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
            mini_side: None,
            mini_peeking: false,
            drag_grab_local: None,
            drag_start_win_pos: None,
            mini_drag_start: None,
            window_anim: None,
            last_module_id,
            module_switch_at: None,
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
        crate::service::hotkeys::ensure_started(ctx);
        for act in crate::service::hotkeys::take_actions() {
            use crate::service::hotkeys::GlobalHotkeyAction;
            match act {
                GlobalHotkeyAction::ToggleSummon => {
                    if self.state.mini_hidden {
                        self.show_mini_from_edge(ctx);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    } else if self.state.mini_mode {
                        self.toggle_mini_mode(ctx);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    } else {
                        self.hide_mini_to_edge(ctx);
                    }
                }
                GlobalHotkeyAction::OpenColorPicker => {
                    if self.state.mini_hidden {
                        self.show_mini_from_edge(ctx);
                    }
                    if self.state.mini_mode {
                        self.toggle_mini_mode(ctx);
                    }
                    self.state.active_module_id = "colorpicker".to_string();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                GlobalHotkeyAction::OpenOcr => {
                    if self.state.mini_hidden {
                        self.show_mini_from_edge(ctx);
                    }
                    if self.state.mini_mode {
                        self.toggle_mini_mode(ctx);
                    }
                    self.state.active_module_id = "ocr".to_string();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                GlobalHotkeyAction::OpenAiAsk => {
                    if self.state.mini_hidden {
                        self.show_mini_from_edge(ctx);
                    }
                    if self.state.mini_mode {
                        self.toggle_mini_mode(ctx);
                    }
                    self.state.active_module_id = "ai-ask".to_string();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }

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
                        let pill = match self.effective_mini_side() {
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

            let is_horiz = self.effective_mini_side().is_horizontal();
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
                let drag_rect = egui::Rect::from_min_max(
                    max_rect.min,
                    egui::pos2(
                        (max_rect.right() - 180.0_f32).max(max_rect.left() + 40.0_f32),
                        max_rect.bottom(),
                    ),
                );
                let drag_resp = ui.interact(
                    drag_rect,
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
                                "pin",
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