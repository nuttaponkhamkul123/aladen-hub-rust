use super::markdown::render_basic_markdown;
use super::panels::{render_git_drawer, render_notes_drawer};
use super::{is_ctrl_v_rising_edge, is_image_path, load_or_get_image_texture, save_clipboard_image_to_temp};
use crate::app::{AgentThreadDrawer, HubState};
use crate::model::types::{AgentSession, AgentSource, AgentStatus};
use crate::modules::secondary_button;
use crate::service::agent_hud::ReplyOptions;
use crate::ui_kit::{
    active_accent, bg_elevated, bg_hover, bg_surface, border_strong, border_subtle,
    current_accent_theme, pill_badge, segmented_tab, text_muted, text_primary, STATUS_DANGER,
    STATUS_DANGER_BG, STATUS_SUCCESS, STATUS_WARNING,
};
use egui::{Color32, Margin, RichText, Rounding, Stroke, Ui};
use std::path::Path;

pub(super) fn build_reply_options(state: &HubState) -> ReplyOptions {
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


pub(super) fn render_session_thread(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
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
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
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
    let loading_h = if is_replying { 24.0_f32 } else { 0.0_f32 };
    let composer_h = 104.0_f32 + attach_h + loading_h;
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
    let composer_stroke = if is_replying {
        pulsing_reply_stroke(ui)
    } else {
        Stroke::new(1.0_f32, border_subtle())
    };
    egui::Frame::none()
        .fill(crate::ui_kit::bg_input())
        .stroke(composer_stroke)
        .rounding(Rounding::same(10.0_f32))
        .inner_margin(Margin::symmetric(10.0_f32, 8.0_f32))
        .show(ui, |ui| {
            if is_replying {
                render_chatbox_loading_bar(ui, session.source.label(), queued_cnt);
                ui.add_space(5.0_f32);
            }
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
                        "Model: Auto ▾".to_string()
                    } else {
                        format!("Model: {} ▾", state.agent_model_override)
                    };
                    render_ghost_dropdown(
                        ui,
                        "agent_model_dropdown",
                        &m_lbl,
                        "Select model override",
                        &mut state.agent_model_override,
                        &[("", "Auto"), ("haiku", "haiku"), ("sonnet", "sonnet"), ("opus", "opus")],
                    );

                    let e_lbl = if state.agent_effort_override.is_empty() {
                        "Effort ▾".to_string()
                    } else {
                        format!("Effort: {} ▾", state.agent_effort_override)
                    };
                    render_ghost_dropdown(
                        ui,
                        "agent_effort_dropdown",
                        &e_lbl,
                        "Select effort level",
                        &mut state.agent_effort_override,
                        &[("", "Auto"), ("low", "low"), ("medium", "medium"), ("high", "high")],
                    );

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

fn pulsing_reply_stroke(ui: &Ui) -> Stroke {
    let t = ui.ctx().input(|i| i.time);
    let pulse = (0.5 + 0.5 * (t * 3.6).sin()) as f32;
    let theme = current_accent_theme();
    let base = theme.border_soft();
    let glow = theme.accent();
    let lerp = |a: u8, b: u8| -> u8 { ((a as f32) + ((b as f32) - (a as f32)) * pulse).round() as u8 };
    let color = Color32::from_rgb(lerp(base.r(), glow.r()), lerp(base.g(), glow.g()), lerp(base.b(), glow.b()));
    Stroke::new(1.2_f32 + 0.6_f32 * pulse, color)
}

fn render_chatbox_loading_bar(ui: &mut Ui, source_label: &str, queued_cnt: usize) {
    let accent = current_accent_theme().accent();
    let t = ui.ctx().input(|i| i.time);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0_f32;
        ui.add(egui::Spinner::new().size(13.0_f32).color(accent));
        ui.label(
            RichText::new(format!("{source_label} is thinking"))
                .size(11.5_f32)
                .strong()
                .color(accent),
        );

        let (dots_rect, _) = ui.allocate_exact_size(egui::vec2(26.0_f32, 14.0_f32), egui::Sense::hover());
        let painter = ui.painter();
        for k in 0..3 {
            let wave = (t * 5.2 - (k as f64) * 0.7).sin() as f32;
            let lift = wave.max(0.0_f32) * 2.5_f32;
            let alpha = (110.0_f32 + 145.0_f32 * (0.5_f32 + 0.5_f32 * wave)).round() as u8;
            let cx = dots_rect.left() + 4.0_f32 + (k as f32) * 8.0_f32;
            let cy = dots_rect.center().y + 1.0_f32 - lift;
            painter.circle_filled(
                egui::pos2(cx, cy),
                2.1_f32,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let hint = if queued_cnt > 0 {
                format!("{queued_cnt} queued")
            } else {
                "Waiting for reply".to_string()
            };
            ui.label(RichText::new(hint).size(10.5_f32).color(text_muted()));
        });
    });
}

fn render_ghost_dropdown(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    tip: &str,
    current: &mut String,
    options: &[(&str, &str)],
) {
    let active = !current.is_empty();
    let btn = egui::Button::new(
        RichText::new(label).size(11.0_f32).color(if active {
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
            crate::ui_kit::border_subtle()
        },
    ))
    .rounding(Rounding::same(6.0_f32));

    let resp = ui.add_sized(egui::vec2(0.0_f32, 26.0_f32), btn).on_hover_text(tip);
    let popup_id = ui.make_persistent_id(id_salt);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(110.0_f32);
            for (val, text) in options {
                let selected = current == val;
                let item = RichText::new(*text).size(11.5_f32).color(if selected {
                    current_accent_theme().accent()
                } else {
                    text_primary()
                });
                if ui.selectable_label(selected, item).clicked() {
                    *current = (*val).to_string();
                }
            }
        },
    );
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
