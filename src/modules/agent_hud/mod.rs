pub(crate) mod markdown;
mod panels;
mod thread;

use crate::app::HubState;
use crate::model::types::{AgentSession, AgentSource, AgentStatus};
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::service::agent_usage::format_tokens_short;
use panels::{render_approval_rules_panel, render_new_chat_panel, render_pending_approvals_banner, render_transcript_search_panel};
use thread::render_session_thread;
use crate::ui_kit::{bg_elevated, border_strong, current_accent_theme, highlighted_card, input_shell, pill_badge, segmented_tab, text_muted, text_primary, STATUS_SUCCESS, STATUS_WARNING};
use egui::{Color32, Context, RichText, Rounding, Stroke, Ui};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
}

#[cfg(windows)]
pub(super) fn is_ctrl_v_rising_edge() -> bool {
    static WAS_DOWN: AtomicBool = AtomicBool::new(false);
    let ctrl = unsafe { (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 };
    let v = unsafe { (GetAsyncKeyState(0x56) as u16 & 0x8000) != 0 };
    let down = ctrl && v;
    let prev = WAS_DOWN.swap(down, Ordering::AcqRel);
    down && !prev
}

#[cfg(not(windows))]
pub(super) fn is_ctrl_v_rising_edge() -> bool {
    false
}

fn format_age_ms(updated_ms: i64) -> String {
    let now = chrono::Utc::now().timestamp_millis();
    let diff_sec = ((now - updated_ms) / 1000).max(0);
    if diff_sec < 60 {
        format!("{diff_sec}s")
    } else if diff_sec < 3600 {
        format!("{}m", diff_sec / 60)
    } else if diff_sec < 86400 {
        format!("{}h", diff_sec / 3600)
    } else {
        format!("{}d", diff_sec / 86400)
    }
}

pub struct AgentHudModule;

impl HubModule for AgentHudModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "agent-hud",
            name: "Agent HUD",
            description: "Watch Claude Code, Antigravity & OpenCode sessions and reply inline",
            icon: "🤖",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        let sessions = state.agent_hud.list_sessions(false);
        let needs = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::NeedsInput)
            .count();
        if needs > 0 {
            return Some(ModuleBadge {
                text: needs.to_string(),
                tone: BadgeTone::Warning,
            });
        }
        let running = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::Running)
            .count();
        if running > 0 {
            return Some(ModuleBadge {
                text: running.to_string(),
                tone: BadgeTone::Accent,
            });
        }
        None
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        if let Some(err) = state.agent_hud.take_last_error() {
            state.notify(&format!("Agent HUD error: {err}"));
        }
        if let Some(alert) = state.agent_hud.take_alert() {
            state.notify(&alert);
        }

        // Render pending tool approvals banner above everything when present
        render_pending_approvals_banner(ui, state);

        // If a session is open, render the full-height conversation view cleanly (no duplicate header)
        if let Some(selected_id) = state.agent_selected_id.clone() {
            let sessions = state.agent_hud.list_sessions(false);
            if let Some(session) = sessions.iter().find(|s| s.id == selected_id).cloned() {
                render_session_thread(ui, state, &session);
                return;
            }
            state.agent_selected_id = None;
        }

        let daily = state.agent_hud.get_daily_usage();
        let mut force_refresh = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Agent HUD").size(14.0).strong().color(text_primary()));
                    if daily.today_tokens > 0 {
                        pill_badge(
                            ui,
                            &format!(
                                "Today: {} · ${:.2}",
                                format_tokens_short(daily.today_tokens),
                                daily.today_cost_usd
                            ),
                            bg_elevated(),
                            text_muted(),
                        );
                    }
                });
                ui.label(
                    RichText::new("Claude Code · Antigravity · OpenCode")
                        .size(11.0)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "↻").on_hover_text("Refresh sessions").clicked() {
                    force_refresh = true;
                }
                if segmented_tab(ui, state.agent_show_rules, "Rules").clicked() {
                    state.agent_show_rules = !state.agent_show_rules;
                    if state.agent_show_rules {
                        state.agent_show_new_chat = false;
                        state.agent_show_search = false;
                    }
                }
                if segmented_tab(ui, state.agent_show_search, "Search").clicked() {
                    state.agent_show_search = !state.agent_show_search;
                    if state.agent_show_search {
                        state.agent_show_new_chat = false;
                        state.agent_show_rules = false;
                    }
                }
                if primary_action(ui, "+ New", true).clicked() {
                    state.agent_show_new_chat = !state.agent_show_new_chat;
                    if state.agent_show_new_chat {
                        state.agent_show_search = false;
                        state.agent_show_rules = false;
                    }
                }
            });
        });

        if state.agent_show_new_chat {
            ui.add_space(6.0);
            render_new_chat_panel(ui, state);
        }
        if state.agent_show_search {
            ui.add_space(6.0);
            render_transcript_search_panel(ui, state);
        }
        if state.agent_show_rules {
            ui.add_space(6.0);
            render_approval_rules_panel(ui, state);
        }

        let sessions = state.agent_hud.list_sessions(force_refresh);

        let running_cnt = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::Running)
            .count();
        let needs_cnt = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::NeedsInput)
            .count();
        let idle_cnt = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::Idle)
            .count();

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if segmented_tab(
                ui,
                state.agent_status_filter.is_none(),
                &format!("All ({})", sessions.len()),
            )
            .clicked()
            {
                state.agent_status_filter = None;
            }
            if segmented_tab(
                ui,
                state.agent_status_filter == Some(AgentStatus::NeedsInput),
                &format!("Needs Input ({needs_cnt})"),
            )
            .clicked()
            {
                state.agent_status_filter = Some(AgentStatus::NeedsInput);
            }
            if segmented_tab(
                ui,
                state.agent_status_filter == Some(AgentStatus::Running),
                &format!("Running ({running_cnt})"),
            )
            .clicked()
            {
                state.agent_status_filter = Some(AgentStatus::Running);
            }
            if segmented_tab(
                ui,
                state.agent_status_filter == Some(AgentStatus::Idle),
                &format!("Idle ({idle_cnt})"),
            )
            .clicked()
            {
                state.agent_status_filter = Some(AgentStatus::Idle);
            }
        });

        ui.add_space(6.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.agent_filter)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text("Filter sessions by project or prompt..."),
            );
        });
        ui.add_space(8.0);

        let q = state.agent_filter.trim().to_lowercase();
        let filtered: Vec<AgentSession> = sessions
            .into_iter()
            .filter(|s| {
                if let Some(f) = state.agent_status_filter {
                    if s.status != f {
                        return false;
                    }
                }
                q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || s.project_name.to_lowercase().contains(&q)
                    || s.detail.to_lowercase().contains(&q)
            })
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            if filtered.is_empty() {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No active sessions in the last 48 hours.")
                            .size(12.5)
                            .color(text_muted()),
                    );
                });
                return;
            }

            for s in filtered {
                let card_resp = highlighted_card(ui, s.status == AgentStatus::NeedsInput, |ui| {
                    ui.horizontal(|ui| {
                        let src_color = match s.source {
                            AgentSource::Claude => Color32::from_rgb(251, 146, 60),
                            AgentSource::Antigravity => current_accent_theme().accent(),
                            AgentSource::OpenCode => STATUS_SUCCESS,
                        };
                        let status_color = match s.status {
                            AgentStatus::Running => Color32::from_rgb(56, 189, 248),
                            AgentStatus::NeedsInput => STATUS_WARNING,
                            AgentStatus::Idle => text_muted(),
                        };
                        pill_badge(ui, s.source.label(), bg_elevated(), src_color);
                        pill_badge(ui, s.status.label(), bg_elevated(), status_color);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_age_ms(s.updated_ms))
                                    .size(10.5)
                                    .monospace()
                                    .color(text_muted()),
                            );
                        });
                    });
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(&s.title)
                            .size(13.0)
                            .strong()
                            .color(text_primary()),
                    );
                    let snippet: String = s.detail.chars().take(130).collect();
                    ui.label(RichText::new(snippet).size(11.5).color(text_muted()));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&s.project_name).size(10.5).color(text_muted()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(&s.model)
                                    .size(10.5)
                                    .monospace()
                                    .color(text_muted()),
                            );
                        });
                    });
                })
                .response
                .interact(egui::Sense::click());

                if card_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_stroke(
                        card_resp.rect,
                        Rounding::same(10.0_f32),
                        Stroke::new(1.0_f32, border_strong()),
                    );
                }
                if card_resp.clicked() {
                    state.agent_selected_id = Some(s.id.clone());
                }
                ui.add_space(6.0);
            }
        });
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let sessions = state.agent_hud.list_sessions(false);
        let running = sessions.iter().filter(|s| s.status == AgentStatus::Running).count();
        let needs = sessions.iter().filter(|s| s.status == AgentStatus::NeedsInput).count();
        let (text, col) = if needs > 0 {
            (format!("{needs} ask"), STATUS_WARNING)
        } else if running > 0 {
            (format!("{running} run"), Color32::from_rgb(56, 189, 248))
        } else {
            (format!("{} ses", sessions.len()), text_muted())
        };
        ui.label(RichText::new(text).size(9.5_f32).monospace().color(col));
    }
}

pub(super) fn is_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

pub(super) fn load_or_get_image_texture(
    ctx: &egui::Context,
    state: &mut HubState,
    path: &str,
) -> Option<egui::TextureHandle> {
    if let Some(cached) = state.image_textures.get(path) {
        return cached.clone();
    }
    let loaded = std::fs::read(path)
        .ok()
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
        .map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture(format!("att_{path}"), color_image, egui::TextureOptions::LINEAR)
        });
    state.image_textures.insert(path.to_string(), loaded.clone());
    loaded
}

pub(super) fn save_clipboard_image_to_temp() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let img_data = cb.get_image().ok()?;
    let w = img_data.width as u32;
    let h = img_data.height as u32;
    let rgba = image::RgbaImage::from_raw(w, h, img_data.bytes.into_owned())?;
    let path = std::env::temp_dir().join(format!(
        "aladen-hud-paste-{}.png",
        chrono::Utc::now().timestamp_millis()
    ));
    rgba.save_with_format(&path, image::ImageFormat::Png).ok()?;
    Some(path.to_string_lossy().to_string())
}
