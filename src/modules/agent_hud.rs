use crate::app::{AgentThreadDrawer, HubState};
use crate::model::types::{AgentSession, AgentSource, AgentStatus};
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::service::agent_approvals::{narrow_rule_for_command, ApprovalDecision};
use crate::service::agent_git;
use crate::service::agent_hud::ReplyOptions;
use crate::service::agent_usage::format_tokens_short;
use crate::ui_kit::{
    code_block_frame, current_accent_theme, highlighted_card, input_shell, pill_badge,
    segmented_tab, surface_card, active_accent, bg_elevated, bg_hover, bg_surface, border_strong,
    border_subtle, STATUS_DANGER, STATUS_DANGER_BG, STATUS_SUCCESS, STATUS_WARNING, text_muted,
    text_primary,
};
use egui::{Color32, Context, Margin, RichText, Rounding, Stroke, Ui};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
}

#[cfg(windows)]
fn is_ctrl_v_rising_edge() -> bool {
    static WAS_DOWN: AtomicBool = AtomicBool::new(false);
    let ctrl = unsafe { (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 };
    let v = unsafe { (GetAsyncKeyState(0x56) as u16 & 0x8000) != 0 };
    let down = ctrl && v;
    let prev = WAS_DOWN.swap(down, Ordering::AcqRel);
    down && !prev
}

#[cfg(not(windows))]
fn is_ctrl_v_rising_edge() -> bool {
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
}

fn is_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn load_or_get_image_texture(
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

fn save_clipboard_image_to_temp() -> Option<String> {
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

fn build_reply_options(state: &HubState) -> ReplyOptions {
    ReplyOptions {
        model: if state.agent_model_override.is_empty() {
            None
        } else {
            Some(state.agent_model_override.clone())
        },
        effort: if state.agent_effort_override.is_empty() {
            None
        } else {
            Some(state.agent_effort_override.clone())
        },
        plan_mode: state.agent_plan_mode,
    }
}

fn export_session_to_file(state: &mut HubState, session: &AgentSession) {
    let md = state.agent_hud.export_session_markdown(session);
    let default_name = format!(
        "{}.md",
        session
            .project_name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            })
            .collect::<String>()
    );
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name(&default_name)
        .add_filter("Markdown", &["md"])
        .save_file()
    {
        if let Err(e) = std::fs::write(&path, md) {
            state.notify(&format!("Export failed: {e}"));
        } else {
            state.notify(&format!("Exported to {}", path.display()));
        }
    }
}

fn trigger_send_reply(state: &mut HubState, session: &AgentSession) {
    let trimmed = state.agent_reply_text.trim().to_string();
    // Built-in slash command dispatch
    if trimmed == "/handoff" {
        state.agent_reply_text.clear();
        if let Err(e) = state.agent_hud.handoff_session(session) {
            state.notify(&format!("Hand-off failed: {e}"));
        } else {
            state.notify("Drafting hand-off summary...");
        }
        return;
    }
    if trimmed == "/plan" {
        state.agent_reply_text.clear();
        state.agent_plan_mode = !state.agent_plan_mode;
        state.notify(if state.agent_plan_mode {
            "Plan mode enabled"
        } else {
            "Plan mode disabled"
        });
        return;
    }
    if trimmed == "/stop" {
        state.agent_reply_text.clear();
        match state.agent_hud.stop_session(session) {
            Ok(()) => state.notify("Stopped active agent reply"),
            Err(e) => state.notify(&e),
        }
        return;
    }
    if trimmed == "/export" {
        state.agent_reply_text.clear();
        export_session_to_file(state, session);
        return;
    }

    let prompt = std::mem::take(&mut state.agent_reply_text);
    let files = std::mem::take(&mut state.agent_attachments);
    let opts = build_reply_options(state);
    match state.agent_hud.reply_async(session, &prompt, &files, opts) {
        Err(e) => {
            state.agent_reply_text = prompt;
            state.agent_attachments = files;
            state.notify(&format!("Reply failed: {e}"));
        }
        Ok(true) => {
            state.notify("Queued reply (will send when current turn finishes)");
        }
        Ok(false) => {
            state.notify(&format!("Sending to {}...", session.project_name));
        }
    }
}

fn render_pending_approvals_banner(ui: &mut Ui, state: &mut HubState) {
    let pending = state.agent_hud.approvals.list_pending();
    if pending.is_empty() {
        return;
    }
    for req in pending {
        egui::Frame::none()
            .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 22))
            .stroke(Stroke::new(1.0_f32, STATUS_WARNING))
            .rounding(Rounding::same(8.0_f32))
            .inner_margin(Margin::symmetric(10.0_f32, 7.0_f32))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            pill_badge(ui, "Approval", bg_elevated(), STATUS_WARNING);
                            ui.label(
                                RichText::new(format!("{} · {}", req.source.label(), req.tool_name))
                                    .size(12.0)
                                    .strong()
                                    .color(text_primary()),
                            );
                        });
                        ui.label(
                            RichText::new(&req.command_or_detail)
                                .size(11.5)
                                .monospace()
                                .color(text_primary()),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, "Deny").clicked() {
                            let _ = state
                                .agent_hud
                                .approvals
                                .decide(&req.id, ApprovalDecision::Deny);
                        }
                        if let Some(pat) = narrow_rule_for_command(&req.command_or_detail) {
                            if secondary_button(ui, "Allow Always")
                                .on_hover_text(format!("Save safe rule: {pat}"))
                                .clicked()
                            {
                                let _ = state
                                    .agent_hud
                                    .approvals
                                    .decide(&req.id, ApprovalDecision::AllowAlways);
                                state.notify(&format!("Saved approval rule: {pat}"));
                            }
                        }
                        if primary_action(ui, "Allow", true).clicked() {
                            let _ = state
                                .agent_hud
                                .approvals
                                .decide(&req.id, ApprovalDecision::Allow);
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }
}

fn render_new_chat_panel(ui: &mut Ui, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("New Chat").size(12.5).strong().color(text_primary()));
            ui.add_space(6.0);
            if segmented_tab(ui, state.agent_new_chat_source == AgentSource::Claude, "Claude")
                .clicked()
            {
                state.agent_new_chat_source = AgentSource::Claude;
            }
            if segmented_tab(
                ui,
                state.agent_new_chat_source == AgentSource::OpenCode,
                "OpenCode",
            )
            .clicked()
            {
                state.agent_new_chat_source = AgentSource::OpenCode;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "Browse").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        state.agent_new_chat_cwd = dir.to_string_lossy().to_string();
                    }
                }
            });
        });
        ui.add_space(4.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.agent_new_chat_cwd)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text("Workspace folder path..."),
            );
        });
        ui.add_space(4.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut state.agent_new_chat_prompt)
                    .frame(false)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Initial prompt for the new session..."),
            );
        });
        ui.add_space(5.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_start = !state.agent_new_chat_prompt.trim().is_empty();
            if primary_action(ui, "Start Chat ↗", can_start).clicked() {
                let prompt = std::mem::take(&mut state.agent_new_chat_prompt);
                let opts = build_reply_options(state);
                match state.agent_hud.start_new_chat(
                    state.agent_new_chat_source,
                    &state.agent_new_chat_cwd,
                    &prompt,
                    opts,
                ) {
                    Ok(()) => {
                        state.agent_show_new_chat = false;
                        state.notify("Starting new agent chat...");
                    }
                    Err(e) => {
                        state.agent_new_chat_prompt = prompt;
                        state.notify(&format!("New chat failed: {e}"));
                    }
                }
            }
        });
    });
}

fn render_transcript_search_panel(ui: &mut Ui, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.label(
            RichText::new("Search Across All Transcripts")
                .size(12.5)
                .strong()
                .color(text_primary()),
        );
        ui.add_space(4.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.agent_search_query)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text("Type 2+ chars to search all chat logs..."),
            );
        });
        let hits = state
            .agent_hud
            .search_all_transcripts(&state.agent_search_query);
        if !state.agent_search_query.trim().is_empty() {
            ui.add_space(4.0);
            if hits.is_empty() {
                ui.label(RichText::new("No matching transcripts.").size(11.5).color(text_muted()));
            } else {
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for hit in hits {
                        ui.horizontal(|ui| {
                            if secondary_button(ui, "Open").clicked() {
                                state.agent_selected_id = Some(hit.session_id.clone());
                                state.agent_show_search = false;
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!("{} · {}", hit.project_name, hit.session_title))
                                        .size(11.5)
                                        .strong()
                                        .color(text_primary()),
                                );
                                ui.label(RichText::new(hit.snippet).size(10.5).color(text_muted()));
                            });
                        });
                        ui.add_space(3.0);
                    }
                });
            }
        }
    });
}

fn render_approval_rules_panel(ui: &mut Ui, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Tool Approval Rules")
                    .size(12.5)
                    .strong()
                    .color(text_primary()),
            );
            if let Some(port) = state.agent_hud.approvals.bridge_port() {
                pill_badge(
                    ui,
                    &format!("Bridge :{}", port),
                    bg_elevated(),
                    STATUS_SUCCESS,
                );
            }
        });
        ui.label(
            RichText::new(
                "Dangerous, chained, delete, kill, download, and git push/reset commands are always blocked from auto-allow.",
            )
            .size(11.0)
            .color(text_muted()),
        );
        ui.add_space(4.0);
        let rules = state.agent_hud.approvals.list_rules();
        if rules.is_empty() {
            ui.label(RichText::new("No saved approval rules yet.").size(11.5).color(text_muted()));
        } else {
            for r in rules {
                ui.horizontal(|ui| {
                    pill_badge(ui, &r.pattern, bg_elevated(), active_accent());
                    if let Some(scope) = r.cwd_scope {
                        ui.label(RichText::new(scope).size(10.5).color(text_muted()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, "✕").clicked() {
                            state.agent_hud.approvals.remove_rule(&r.id);
                        }
                    });
                });
                ui.add_space(2.0);
            }
        }
    });
}

fn render_git_drawer(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
    if state.agent_git_cwd_loaded != session.cwd {
        state.agent_git_summary = agent_git::repo_status(&session.cwd);
        state.agent_git_cwd_loaded = session.cwd.clone();
        state.agent_git_selected_files.clear();
        state.agent_git_active_diff_file = None;
        state.agent_git_diff_text.clear();
    }

    surface_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Git Review ({})",
                    if state.agent_git_summary.branch.is_empty() {
                        "not a repo"
                    } else {
                        &state.agent_git_summary.branch
                    }
                ))
                .size(12.5)
                .strong()
                .color(text_primary()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "↻").clicked() {
                    state.agent_git_summary = agent_git::repo_status(&session.cwd);
                }
                if secondary_button(ui, "Undo Discard").clicked() {
                    match agent_git::undo_last_discard(&session.cwd) {
                        Ok(msg) => {
                            state.agent_git_summary = agent_git::repo_status(&session.cwd);
                            state.notify(&msg);
                        }
                        Err(e) => state.notify(&e),
                    }
                }
            });
        });

        if !state.agent_git_summary.is_repo || state.agent_git_summary.files.is_empty() {
            ui.label(
                RichText::new("Working tree is clean (or folder is not a git repo).")
                    .size(11.5)
                    .color(text_muted()),
            );
            return;
        }

        ui.add_space(4.0);
        let files_snap = state.agent_git_summary.files.clone();
        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
            for f in &files_snap {
                ui.horizontal(|ui| {
                    let mut checked = state.agent_git_selected_files.contains(&f.path);
                    if ui.checkbox(&mut checked, "").changed() {
                        if checked {
                            state.agent_git_selected_files.insert(f.path.clone());
                        } else {
                            state.agent_git_selected_files.remove(&f.path);
                        }
                    }
                    pill_badge(ui, &f.status, bg_elevated(), STATUS_WARNING);
                    let is_active = state.agent_git_active_diff_file.as_deref() == Some(f.path.as_str());
                    if ui
                        .selectable_label(is_active, RichText::new(&f.path).size(11.5).monospace())
                        .clicked()
                    {
                        state.agent_git_active_diff_file = Some(f.path.clone());
                        state.agent_git_diff_text =
                            agent_git::file_diff(&session.cwd, &f.path, f.untracked);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "Explain").clicked() {
                            state.agent_reply_text =
                                format!("Explain the current git changes in `{}`.", f.path);
                        }
                    });
                });
            }
        });

        if !state.agent_git_diff_text.is_empty() {
            ui.add_space(4.0);
            code_block_frame(ui, |ui| {
                egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                    for line in state.agent_git_diff_text.lines().take(120) {
                        let col = if line.starts_with('+') && !line.starts_with("+++") {
                            STATUS_SUCCESS
                        } else if line.starts_with('-') && !line.starts_with("---") {
                            STATUS_DANGER
                        } else if line.starts_with("@@") {
                            active_accent()
                        } else {
                            text_muted()
                        };
                        ui.label(RichText::new(line).size(10.5).monospace().color(col));
                    }
                });
            });
            if let Some(ref f) = state.agent_git_active_diff_file {
                if secondary_button(ui, "+ Add diff to chat").clicked() {
                    let snippet: String = state.agent_git_diff_text.chars().take(1500).collect();
                    state.agent_reply_text.push_str(&format!("\n```diff\n# {f}\n{snippet}\n```\n"));
                    state.notify("Added diff snippet to reply");
                }
            }
        }

        ui.add_space(5.0);
        ui.horizontal(|ui| {
            let sel: Vec<String> = if state.agent_git_selected_files.is_empty() {
                files_snap.iter().map(|f| f.path.clone()).collect()
            } else {
                state.agent_git_selected_files.iter().cloned().collect()
            };
            ui.allocate_ui(egui::vec2((ui.available_width() - 250.0).max(120.0), 0.0), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.agent_git_commit_msg)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Commit message..."),
                    );
                });
            });
            if secondary_button(ui, "Draft").on_hover_text("Draft commit message with Claude Haiku").clicked() {
                match agent_git::draft_commit_message(&session.cwd, &sel) {
                    Ok(msg) => state.agent_git_commit_msg = msg,
                    Err(e) => state.notify(&format!("Draft failed: {e}")),
                }
            }
            ui.checkbox(&mut state.agent_git_push_after, "Push");
            if primary_action(ui, "Commit", !state.agent_git_commit_msg.trim().is_empty()).clicked()
            {
                match agent_git::commit_files(
                    &session.cwd,
                    &sel,
                    &state.agent_git_commit_msg,
                    state.agent_git_push_after,
                ) {
                    Ok(msg) => {
                        state.agent_git_commit_msg.clear();
                        state.agent_git_selected_files.clear();
                        state.agent_git_summary = agent_git::repo_status(&session.cwd);
                        state.notify(&msg);
                    }
                    Err(e) => state.notify(&format!("Commit failed: {e}")),
                }
            }
            if danger_button(ui, "Discard").clicked() {
                let pairs: Vec<(String, bool)> = files_snap
                    .iter()
                    .filter(|f| sel.contains(&f.path))
                    .map(|f| (f.path.clone(), f.untracked))
                    .collect();
                match agent_git::discard_files(&session.cwd, &pairs) {
                    Ok(msg) => {
                        state.agent_git_selected_files.clear();
                        state.agent_git_diff_text.clear();
                        state.agent_git_summary = agent_git::repo_status(&session.cwd);
                        state.notify(&msg);
                    }
                    Err(e) => state.notify(&format!("Discard failed: {e}")),
                }
            }
        });
    });
}

fn render_notes_drawer(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
    surface_card(ui, |ui| {
        ui.label(
            RichText::new("Pinned Session Notes")
                .size(12.5)
                .strong()
                .color(text_primary()),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2((ui.available_width() - 64.0).max(120.0), 0.0), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.agent_note_draft)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Pin a note for this chat..."),
                    );
                });
            });
            if primary_action(ui, "Pin", !state.agent_note_draft.trim().is_empty()).clicked() {
                let txt = std::mem::take(&mut state.agent_note_draft);
                state.agent_hud.add_note(&session.id, txt);
            }
        });
        let notes = state.agent_hud.list_notes(&session.id);
        for (idx, n) in notes.iter().enumerate() {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("• {n}")).size(11.5).color(text_primary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if danger_button(ui, "✕").clicked() {
                        state.agent_hud.remove_note(&session.id, idx);
                    }
                });
            });
        }
    });
}

fn render_session_thread(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
    let mut force_msgs = false;
    let is_replying = state.agent_hud.is_replying(&session.id);

    let dropped: Vec<String> = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.as_ref().map(|p| p.to_string_lossy().to_string()))
            .collect()
    });
    for p in dropped {
        if !state.agent_attachments.contains(&p) {
            state.agent_attachments.push(p);
        }
    }

    let usage = state.agent_hud.get_session_usage(session);
    let queued_cnt = state.agent_hud.queued_count(&session.id);

    // Compact clean thread header (matching JS agent-hud/index.tsx + ovly-claude controls)
    ui.horizontal(|ui| {
        if secondary_button(ui, "←").on_hover_text("Back to sessions").clicked() {
            state.agent_selected_id = None;
            state.agent_thread_drawer = AgentThreadDrawer::None;
            return;
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let src_color = match session.source {
                    AgentSource::Claude => Color32::from_rgb(251, 146, 60),
                    AgentSource::Antigravity => current_accent_theme().accent(),
                    AgentSource::OpenCode => STATUS_SUCCESS,
                };
                pill_badge(ui, session.source.label(), bg_elevated(), src_color);
                if is_replying {
                    pill_badge(ui, "Replying…", bg_elevated(), Color32::from_rgb(56, 189, 248));
                } else {
                    let st_color = match session.status {
                        AgentStatus::Running => Color32::from_rgb(56, 189, 248),
                        AgentStatus::NeedsInput => STATUS_WARNING,
                        AgentStatus::Idle => text_muted(),
                    };
                    pill_badge(ui, session.status.label(), bg_elevated(), st_color);
                }
                if usage.context_tokens > 0 {
                    let ctx_pct = usage.context_pct();
                    let ctx_col = if ctx_pct >= 80.0 {
                        STATUS_DANGER
                    } else if ctx_pct >= 55.0 {
                        STATUS_WARNING
                    } else {
                        text_muted()
                    };
                    pill_badge(
                        ui,
                        &format!("ctx {:.0}% · ${:.2}", ctx_pct, usage.cost_usd),
                        bg_elevated(),
                        ctx_col,
                    );
                }
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(&session.title)
                    .size(13.0)
                    .strong()
                    .color(text_primary()),
            );
            let mut meta_line = format!("{} · {}", session.project_name, session.model);
            if !usage.edited_files.is_empty() {
                meta_line.push_str(&format!(" · {} edited", usage.edited_files.len()));
            }
            ui.label(RichText::new(meta_line).size(11.0).color(text_muted()));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_button(ui, "↻").on_hover_text("Refresh transcript").clicked() {
                force_msgs = true;
            }
            if secondary_button(ui, "Folder").on_hover_text("Open workspace folder").clicked() {
                state.agent_hud.open_folder(&session.cwd);
            }
            if secondary_button(ui, "Export").on_hover_text("Export chat to Markdown").clicked() {
                export_session_to_file(state, session);
            }
            if session.source == AgentSource::Claude
                && secondary_button(ui, "Hand off")
                    .on_hover_text("Summarize chat & start a fresh session (/handoff)")
                    .clicked()
            {
                if let Err(e) = state.agent_hud.handoff_session(session) {
                    state.notify(&format!("Hand-off failed: {e}"));
                } else {
                    state.notify("Drafting hand-off summary...");
                }
            }
            let notes_open = state.agent_thread_drawer == AgentThreadDrawer::Notes;
            if segmented_tab(ui, notes_open, "Notes").clicked() {
                state.agent_thread_drawer = if notes_open {
                    AgentThreadDrawer::None
                } else {
                    AgentThreadDrawer::Notes
                };
            }
            let git_open = state.agent_thread_drawer == AgentThreadDrawer::Git;
            if segmented_tab(ui, git_open, "Git").clicked() {
                state.agent_thread_drawer = if git_open {
                    AgentThreadDrawer::None
                } else {
                    state.agent_git_cwd_loaded.clear();
                    AgentThreadDrawer::Git
                };
            }
        });
    });

    if state.agent_thread_drawer == AgentThreadDrawer::Git {
        ui.add_space(6.0);
        render_git_drawer(ui, state, session);
    } else if state.agent_thread_drawer == AgentThreadDrawer::Notes {
        ui.add_space(6.0);
        render_notes_drawer(ui, state, session);
    }

    ui.add_space(6.0);
    let h_rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        h_rect.left()..=h_rect.right(),
        h_rect.top(),
        Stroke::new(1.0_f32, border_subtle()),
    );
    ui.add_space(6.0);

    if is_replying {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }

    let messages = state.agent_hud.get_messages(session, force_msgs);
    let has_img_att = state.agent_attachments.iter().any(|p| is_image_path(p));
    let attach_h = if state.agent_attachments.is_empty() {
        0.0_f32
    } else if has_img_att {
        66.0_f32
    } else {
        34.0_f32
    };
    let composer_h = 104.0_f32 + attach_h;
    let avail_h = (ui.available_height() - composer_h).max(140.0_f32);
    let avail_w = ui.available_width();
    let user_bubble_w = (avail_w * 0.78_f32).clamp(220.0_f32, 620.0_f32);

    egui::ScrollArea::vertical()
        .max_height(avail_h)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.set_width(avail_w - 6.0_f32);
            if messages.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    ui.label(RichText::new("No conversation messages found.").color(text_muted()));
                });
            }
            for msg in &messages {
                let (body, attachments) = extract_attachments(&msg.text);
                if msg.is_user {
                    let left_pad = (avail_w - user_bubble_w - 10.0_f32).max(0.0_f32);
                    ui.horizontal(|ui| {
                        ui.add_space(left_pad);
                        ui.allocate_ui(egui::vec2(user_bubble_w, 0.0_f32), |ui| {
                            render_chat_bubble(ui, state, &msg.id, "You", &body, &attachments, &msg.text, true);
                        });
                    });
                } else {
                    ui.allocate_ui(egui::vec2(avail_w - 10.0_f32, 0.0_f32), |ui| {
                        render_chat_bubble(
                            ui,
                            state,
                            &msg.id,
                            session.source.label(),
                            &body,
                            &attachments,
                            &msg.text,
                            false,
                        );
                    });
                }
                ui.add_space(8.0);
            }
        });

    ui.add_space(6.0);
    let sep = ui.available_rect_before_wrap();
    ui.painter().hline(
        sep.left()..=sep.right(),
        sep.top(),
        Stroke::new(1.0_f32, border_subtle()),
    );
    ui.add_space(6.0);

    if !state.agent_attachments.is_empty() {
        let paths_snapshot = state.agent_attachments.clone();
        let mut remove_idx: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0_f32, 6.0_f32);
            for (idx, path) in paths_snapshot.iter().enumerate() {
                let name = Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.clone());

                if is_image_path(path) {
                    if let Some(tex) = load_or_get_image_texture(ui.ctx(), state, path) {
                        egui::Frame::none()
                            .fill(bg_hover())
                            .stroke(Stroke::new(1.0_f32, border_subtle()))
                            .rounding(Rounding::same(8.0_f32))
                            .inner_margin(Margin::same(4.0_f32))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let sz = tex.size_vec2();
                                    let h = 44.0_f32;
                                    let w = ((sz.x / sz.y.max(1.0_f32)) * h).clamp(32.0_f32, 84.0_f32);
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(egui::vec2(w, h))
                                            .rounding(Rounding::same(5.0_f32)),
                                    )
                                    .on_hover_text(path);
                                    let x_btn = egui::Button::new(
                                        RichText::new("✕").size(11.0_f32).color(text_muted()),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE);
                                    if ui.add(x_btn).on_hover_text(format!("Remove {name}")).clicked() {
                                        remove_idx = Some(idx);
                                    }
                                });
                            });
                        continue;
                    }
                }

                let chip = egui::Button::new(
                    RichText::new(format!("{name}  ✕"))
                        .size(11.0)
                        .color(text_primary()),
                )
                .fill(bg_hover())
                .stroke(Stroke::new(1.0_f32, border_subtle()))
                .rounding(Rounding::same(6.0_f32));
                if ui.add(chip).on_hover_text(path).clicked() {
                    remove_idx = Some(idx);
                }
            }
        });
        if let Some(i) = remove_idx {
            state.agent_attachments.remove(i);
        }
        ui.add_space(5.0);
    }

    let can_reply = session.source != AgentSource::Antigravity;
    if !can_reply {
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Antigravity sessions are read-only in Agent HUD — click Folder to open workspace.")
                    .size(11.5)
                    .color(text_muted()),
            );
        });
        return;
    }

    let mut enter_send = false;
    let mut paste_image_clicked = false;
    let input_id = ui.id().with("agent_reply_input").with(&session.id);

    // egui-winit swallows Ctrl+V (emitting nothing or empty Event::Paste("") for images).
    // Detect Ctrl+V via both egui events and Win32 rising-edge key state.
    let mut had_nonempty_egui_paste = false;
    let mut ctrl_v_pressed = false;
    ui.input(|i| {
        for ev in &i.events {
            match ev {
                egui::Event::Paste(s) if !s.is_empty() => had_nonempty_egui_paste = true,
                egui::Event::Key {
                    key: egui::Key::V,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl || modifiers.command => {
                    ctrl_v_pressed = true;
                }
                _ => {}
            }
        }
        if !ctrl_v_pressed && (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::V) {
            ctrl_v_pressed = true;
        }
    });

    if is_ctrl_v_rising_edge() {
        ctrl_v_pressed = true;
    }

    if ctrl_v_pressed && !had_nonempty_egui_paste {
        if let Some(img_path) = save_clipboard_image_to_temp() {
            state.agent_attachments.push(img_path);
            state.notify("Attached clipboard image");
        } else if ui.memory(|m| m.has_focus(input_id)) {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if let Ok(clip_text) = cb.get_text() {
                    if !clip_text.is_empty() {
                        state.agent_reply_text.push_str(&clip_text);
                    }
                }
            }
        }
    }

    // Slash command / skill autocomplete popup when typing `/...`
    if state.agent_reply_text.starts_with('/') && !state.agent_reply_text.contains(' ') {
        let prefix = state.agent_reply_text.to_lowercase();
        let skills: Vec<_> = state
            .agent_hud
            .list_skills(&session.cwd)
            .into_iter()
            .filter(|s| s.trigger.to_lowercase().starts_with(&prefix))
            .take(6)
            .collect();
        if !skills.is_empty() {
            egui::Frame::none()
                .fill(bg_elevated())
                .stroke(Stroke::new(1.0_f32, border_strong()))
                .rounding(Rounding::same(8.0_f32))
                .inner_margin(Margin::symmetric(8.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    for sk in skills {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(
                                    false,
                                    RichText::new(&sk.trigger).size(11.5).monospace().color(active_accent()),
                                )
                                .clicked()
                            {
                                state.agent_reply_text = if sk.is_builtin {
                                    sk.trigger.clone()
                                } else {
                                    format!("{} ", sk.trigger)
                                };
                            }
                            ui.label(RichText::new(&sk.description).size(11.0).color(text_muted()));
                        });
                    }
                });
            ui.add_space(4.0);
        }
    }

    // Unified modern chat composer box: full-width input on top, aligned action bar on bottom
    egui::Frame::none()
        .fill(crate::ui_kit::bg_input())
        .stroke(Stroke::new(1.0_f32, border_subtle()))
        .rounding(Rounding::same(10.0_f32))
        .inner_margin(Margin::symmetric(10.0_f32, 8.0_f32))
        .show(ui, |ui| {
            let resp = ui.add(
                egui::TextEdit::multiline(&mut state.agent_reply_text)
                    .id(input_id)
                    .frame(false)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(format!(
                        "Reply to {}... (Enter to send, / for skills, Shift+Enter newline)",
                        session.source.label()
                    )),
            );
            if resp.has_focus() {
                ui.input(|i| {
                    if i.key_pressed(egui::Key::Enter) && !i.modifiers.shift {
                        enter_send = true;
                    }
                });
            }

            ui.add_space(6.0_f32);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0_f32;
                let ghost = |ui: &mut Ui, text: &str, tip: &str, active: bool| {
                    let btn = egui::Button::new(
                        RichText::new(text).size(11.0_f32).color(if active {
                            current_accent_theme().accent()
                        } else {
                            text_muted()
                        }),
                    )
                    .fill(if active {
                        current_accent_theme().bg()
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if active {
                            current_accent_theme().border_soft()
                        } else {
                            border_subtle()
                        },
                    ))
                    .rounding(Rounding::same(6.0_f32));
                    ui.add_sized(egui::vec2(0.0_f32, 26.0_f32), btn).on_hover_text(tip)
                };

                if ghost(ui, "+ File", "Attach file(s) or drop onto window", false).clicked() {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        for f in files {
                            state.agent_attachments.push(f.to_string_lossy().to_string());
                        }
                    }
                }
                if ghost(ui, "+ Image", "Paste screenshot from clipboard (or Ctrl+V)", false).clicked()
                {
                    paste_image_clicked = true;
                }
                if session.source == AgentSource::Claude {
                    let m_lbl = if state.agent_model_override.is_empty() {
                        "Model: Auto".to_string()
                    } else {
                        format!("Model: {}", state.agent_model_override)
                    };
                    if ghost(ui, &m_lbl, "Cycle model override (Auto → haiku → sonnet → opus)", !state.agent_model_override.is_empty()).clicked() {
                        state.agent_model_override = match state.agent_model_override.as_str() {
                            "" => "haiku".into(),
                            "haiku" => "sonnet".into(),
                            "sonnet" => "opus".into(),
                            _ => String::new(),
                        };
                    }
                    let e_lbl = if state.agent_effort_override.is_empty() {
                        "Effort".to_string()
                    } else {
                        format!("Effort: {}", state.agent_effort_override)
                    };
                    if ghost(ui, &e_lbl, "Cycle effort level (Auto → low → medium → high)", !state.agent_effort_override.is_empty()).clicked() {
                        state.agent_effort_override = match state.agent_effort_override.as_str() {
                            "" => "low".into(),
                            "low" => "medium".into(),
                            "medium" => "high".into(),
                            _ => String::new(),
                        };
                    }
                    if ghost(ui, "Plan", "Toggle Plan Mode (--permission-mode plan)", state.agent_plan_mode).clicked() {
                        state.agent_plan_mode = !state.agent_plan_mode;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_send = !state.agent_reply_text.trim().is_empty()
                        || !state.agent_attachments.is_empty();
                    let send_label = if is_replying { "Queue ↗" } else { "Send ↗" };
                    let send_clicked = ui
                        .add_enabled_ui(can_send, |ui| {
                            let btn = egui::Button::new(
                                RichText::new(send_label)
                                    .size(12.0_f32)
                                    .strong()
                                    .color(crate::ui_kit::BTN_PRIMARY_TEXT),
                            )
                            .fill(crate::ui_kit::BTN_PRIMARY_BG)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(6.0_f32));
                            ui.add_sized(egui::vec2(70.0_f32, 26.0_f32), btn)
                        })
                        .inner
                        .clicked();

                    if is_replying {
                        let stop_btn = egui::Button::new(
                            RichText::new("■ Stop").size(11.5_f32).color(STATUS_DANGER),
                        )
                        .fill(STATUS_DANGER_BG)
                        .stroke(Stroke::new(1.0_f32, STATUS_DANGER))
                        .rounding(Rounding::same(6.0_f32));
                        if ui.add_sized(egui::vec2(62.0_f32, 26.0_f32), stop_btn).clicked() {
                            match state.agent_hud.stop_session(session) {
                                Ok(()) => state.notify("Stopped running reply"),
                                Err(e) => state.notify(&e),
                            }
                        }
                    }

                    if queued_cnt > 0 {
                        if secondary_button(ui, &format!("Q:{queued_cnt} ✕"))
                            .on_hover_text("Click to clear queued messages")
                            .clicked()
                        {
                            state.agent_hud.clear_queue(&session.id);
                            state.notify("Cleared message queue");
                        }
                    }

                    if (send_clicked || enter_send) && can_send {
                        if enter_send {
                            while state.agent_reply_text.ends_with('\n')
                                || state.agent_reply_text.ends_with('\r')
                            {
                                state.agent_reply_text.pop();
                            }
                        }
                        trigger_send_reply(state, session);
                    }
                });
            });
        });

    if paste_image_clicked {
        if let Some(img_path) = save_clipboard_image_to_temp() {
            state.agent_attachments.push(img_path);
            state.notify("Attached clipboard image");
        }
    }
}

fn render_chat_bubble(
    ui: &mut Ui,
    state: &mut HubState,
    msg_id: &str,
    sender: &str,
    body: &str,
    attachments: &[String],
    raw_text: &str,
    is_user: bool,
) {
    let theme = current_accent_theme();
    let fill = if is_user {
        theme.accent_bg()
    } else {
        bg_surface()
    };
    let stroke_color = if is_user {
        theme.accent_border()
    } else {
        border_subtle()
    };
    let sender_color = if is_user {
        theme.accent()
    } else {
        text_muted()
    };

    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke_color))
        .rounding(Rounding::same(12.0_f32))
        .inner_margin(Margin::symmetric(12.0_f32, 9.0_f32))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(sender).size(11.0).strong().color(sender_color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let copy_btn =
                            egui::Button::new(RichText::new("Copy").size(10.5).color(text_muted()))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE);
                        if ui.add(copy_btn).clicked() {
                            state.clipboard.write_text(raw_text);
                            state.notify("Copied message");
                        }
                    });
                });

                if !body.is_empty() {
                    ui.add_space(3.0);
                    render_basic_markdown(ui, msg_id, body);
                }

                if !attachments.is_empty() {
                    ui.add_space(5.0);
                    ui.horizontal_wrapped(|ui| {
                        for path in attachments {
                            if is_image_path(path) {
                                if let Some(tex) = load_or_get_image_texture(ui.ctx(), state, path) {
                                    let max_w = 220.0_f32;
                                    let size = tex.size_vec2();
                                    let scale = if size.x > max_w { max_w / size.x } else { 1.0_f32 };
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(size * scale)
                                            .rounding(Rounding::same(6.0_f32)),
                                    )
                                    .on_hover_text(path);
                                    continue;
                                }
                            }
                            let name = Path::new(path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.clone());
                            pill_badge(
                                ui,
                                &format!("📎 {name}"),
                                bg_elevated(),
                                text_primary(),
                            );
                        }
                    });
                }
            });
        });
}

fn extract_attachments(text: &str) -> (String, Vec<String>) {
    let mut body_lines: Vec<&str> = Vec::new();
    let mut attachments: Vec<String> = Vec::new();
    let mut in_attach_block = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.to_lowercase().starts_with("[attached file") {
            in_attach_block = true;
            continue;
        }
        if in_attach_block {
            if trimmed.is_empty() {
                in_attach_block = false;
                continue;
            }
            let cleaned = trimmed.strip_prefix("- ").unwrap_or(trimmed).trim();
            if !cleaned.is_empty() {
                attachments.push(cleaned.to_string());
            }
        } else {
            body_lines.push(line);
        }
    }

    (body_lines.join("\n").trim().to_string(), attachments)
}

fn append_inline_markdown(
    job: &mut egui::text::LayoutJob,
    line: &str,
    base_size: f32,
    base_color: Color32,
    bold_base: bool,
) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    let normal_font = egui::FontId::proportional(base_size);
    let mono_font = egui::FontId::monospace((base_size - 1.0_f32).max(10.0_f32));

    let push_plain = |job: &mut egui::text::LayoutJob, s: &str| {
        if s.is_empty() {
            return;
        }
        job.append(
            s,
            0.0_f32,
            egui::TextFormat {
                font_id: normal_font.clone(),
                color: if bold_base { text_primary() } else { base_color },
                ..Default::default()
            },
        );
    };

    let mut plain_start = 0;
    while i < len {
        // Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(end_rel) = line[i + 1..].find('`') {
                push_plain(job, &line[plain_start..i]);
                let code = &line[i + 1..i + 1 + end_rel];
                job.append(
                    &format!(" {code} "),
                    0.0_f32,
                    egui::TextFormat {
                        font_id: mono_font.clone(),
                        color: text_primary(),
                        background: Color32::from_rgba_unmultiplied(148, 163, 184, 42),
                        ..Default::default()
                    },
                );
                i = i + 1 + end_rel + 1;
                plain_start = i;
                continue;
            }
        }

        // Bold: **...** or __...__
        if i + 1 < len && ((bytes[i] == b'*' && bytes[i + 1] == b'*') || (bytes[i] == b'_' && bytes[i + 1] == b'_')) {
            let delim = &line[i..i + 2];
            if let Some(end_rel) = line[i + 2..].find(delim) {
                push_plain(job, &line[plain_start..i]);
                let inner = &line[i + 2..i + 2 + end_rel];
                job.append(
                    inner,
                    0.0_f32,
                    egui::TextFormat {
                        font_id: normal_font.clone(),
                        color: text_primary(),
                        ..Default::default()
                    },
                );
                i = i + 2 + end_rel + 2;
                plain_start = i;
                continue;
            }
        }

        // Strikethrough: ~~...~~
        if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            if let Some(end_rel) = line[i + 2..].find("~~") {
                push_plain(job, &line[plain_start..i]);
                let inner = &line[i + 2..i + 2 + end_rel];
                job.append(
                    inner,
                    0.0_f32,
                    egui::TextFormat {
                        font_id: normal_font.clone(),
                        color: text_muted(),
                        strikethrough: Stroke::new(1.0_f32, text_muted()),
                        ..Default::default()
                    },
                );
                i = i + 2 + end_rel + 2;
                plain_start = i;
                continue;
            }
        }

        // Italic: *...*
        if bytes[i] == b'*' {
            if let Some(end_rel) = line[i + 1..].find('*') {
                if end_rel > 0 {
                    push_plain(job, &line[plain_start..i]);
                    let inner = &line[i + 1..i + 1 + end_rel];
                    job.append(
                        inner,
                        0.0_f32,
                        egui::TextFormat {
                            font_id: normal_font.clone(),
                            color: base_color,
                            italics: true,
                            ..Default::default()
                        },
                    );
                    i = i + 1 + end_rel + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Markdown link: [label](url)
        if bytes[i] == b'[' {
            if let Some(close_bracket) = line[i + 1..].find("](") {
                let after_open = i + 1 + close_bracket + 2;
                if let Some(close_paren) = line[after_open..].find(')') {
                    let label = &line[i + 1..i + 1 + close_bracket];
                    push_plain(job, &line[plain_start..i]);
                    job.append(
                        label,
                        0.0_f32,
                        egui::TextFormat {
                            font_id: normal_font.clone(),
                            color: Color32::from_rgb(129, 140, 248),
                            underline: Stroke::new(1.0_f32, Color32::from_rgb(129, 140, 248)),
                            ..Default::default()
                        },
                    );
                    i = after_open + close_paren + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Advance safely by UTF-8 char boundary
        let ch_len = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }

    push_plain(job, &line[plain_start..]);
}

fn render_inline_line(ui: &mut Ui, line: &str, size: f32, color: Color32, bold_base: bool) {
    let mut job = egui::text::LayoutJob::default();
    append_inline_markdown(&mut job, line, size, color, bold_base);
    ui.add(egui::Label::new(job).selectable(true).wrap());
}

fn render_inline_cell(ui: &mut Ui, line: &str, size: f32, color: Color32, bold_base: bool) {
    let mut job = egui::text::LayoutJob::default();
    append_inline_markdown(&mut job, line, size, color, bold_base);
    ui.add(
        egui::Label::new(job)
            .selectable(true)
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}

fn parse_ordered_item(trimmed: &str) -> Option<(&str, &str)> {
    let dot_idx = trimmed.find(". ")?;
    let num = &trimmed[..dot_idx];
    if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
        Some((num, &trimmed[dot_idx + 2..]))
    } else {
        None
    }
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return false;
    }
    let cells = split_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty() && s.chars().all(|ch| ch == '-' || ch == ':') && s.contains('-')
        })
}

fn split_table_row(line: &str) -> Vec<&str> {
    let mut trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('|') {
        trimmed = rest;
    }
    if let Some(rest) = trimmed.strip_suffix('|') {
        trimmed = rest;
    }
    trimmed.split('|').map(|c| c.trim()).collect()
}

fn render_markdown_table(
    ui: &mut Ui,
    msg_id: &str,
    id_seed: usize,
    headers: &[&str],
    rows: &[Vec<&str>],
) {
    let text_color = Color32::from_rgb(226, 232, 240);
    ui.add_space(5.0);
    code_block_frame(ui, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt(("md_table_scroll", msg_id, id_seed))
            .show(ui, |ui| {
                egui::Grid::new(("md_table_grid", msg_id, id_seed))
                    .striped(true)
                    .min_col_width(48.0_f32)
                    .spacing([18.0_f32, 7.0_f32])
                    .show(ui, |ui| {
                        for h in headers {
                            render_inline_cell(ui, h, 12.0_f32, Color32::WHITE, true);
                        }
                        ui.end_row();

                        for row in rows {
                            for col_idx in 0..headers.len() {
                                let cell = row.get(col_idx).copied().unwrap_or("");
                                render_inline_cell(ui, cell, 12.0_f32, text_color, false);
                            }
                            ui.end_row();
                        }
                    });
            });
    });
    ui.add_space(5.0);
}

fn render_basic_markdown(ui: &mut Ui, msg_id: &str, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf: Vec<&str> = Vec::new();
    let text_color = text_primary();

    let mut idx = 0;
    let mut table_id = 0;
    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                render_code_block(ui, &code_lang, &code_buf.join("\n"));
                code_buf.clear();
                code_lang.clear();
                in_code = false;
            } else {
                in_code = true;
                code_lang = rest.trim().to_string();
            }
            idx += 1;
            continue;
        }

        if in_code {
            code_buf.push(line);
            idx += 1;
            continue;
        }

        // Markdown table: `| h1 | h2 |` followed by `| --- | --- |`
        if trimmed.contains('|') && idx + 1 < lines.len() && is_table_separator(lines[idx + 1]) {
            let headers = split_table_row(trimmed);
            let mut rows: Vec<Vec<&str>> = Vec::new();
            idx += 2;
            while idx < lines.len() {
                let row_line = lines[idx].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                rows.push(split_table_row(row_line));
                idx += 1;
            }
            render_markdown_table(ui, msg_id, table_id, &headers, &rows);
            table_id += 1;
            continue;
        }

        if trimmed == "---" || trimmed == "***" {
            let rect = ui.available_rect_before_wrap();
            ui.painter().hline(
                rect.left()..=rect.right(),
                rect.top() + 3.0_f32,
                Stroke::new(1.0_f32, border_subtle()),
            );
            ui.add_space(7.0_f32);
        } else if let Some(h) = trimmed.strip_prefix("#### ") {
            ui.add_space(2.0);
            render_inline_line(ui, h, 12.5, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("### ") {
            ui.add_space(2.0);
            render_inline_line(ui, h, 13.0, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            ui.add_space(3.0);
            render_inline_line(ui, h, 14.0, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            ui.add_space(4.0);
            render_inline_line(ui, h, 15.5, text_primary(), true);
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            egui::Frame::none()
                .stroke(Stroke::NONE)
                .inner_margin(Margin::symmetric(10.0_f32, 2.0_f32))
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().vline(
                        r.left() + 2.0_f32,
                        r.top()..=r.bottom(),
                        Stroke::new(2.0_f32, active_accent()),
                    );
                    render_inline_line(ui, q, 12.5, text_muted(), false);
                });
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("•").size(12.5).strong().color(active_accent()));
                render_inline_line(ui, item, 12.5, text_color, false);
            });
        } else if let Some((num, item)) = parse_ordered_item(trimmed) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{num}.")).size(12.5).strong().color(active_accent()));
                render_inline_line(ui, item, 12.5, text_color, false);
            });
        } else if trimmed.is_empty() {
            ui.add_space(4.0);
        } else {
            render_inline_line(ui, line, 12.5, text_color, false);
        }

        idx += 1;
    }

    if in_code && !code_buf.is_empty() {
        render_code_block(ui, &code_lang, &code_buf.join("\n"));
    }
}

fn render_code_block(ui: &mut Ui, lang: &str, code: &str) {
    ui.add_space(3.0);
    code_block_frame(ui, |ui| {
        if !lang.is_empty() {
            ui.label(
                RichText::new(lang)
                    .size(10.0)
                    .color(Color32::from_rgb(156, 163, 175))
                    .monospace(),
            );
            ui.add_space(2.0);
        }
        ui.add(
            egui::Label::new(
                RichText::new(code)
                    .size(11.5)
                    .monospace()
                    .color(Color32::from_rgb(203, 213, 225)),
            )
            .selectable(true)
            .wrap(),
        );
    });
    ui.add_space(3.0);
}
