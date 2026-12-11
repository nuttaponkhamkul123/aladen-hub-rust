use super::thread::build_reply_options;
use crate::app::HubState;
use crate::model::types::{AgentSession, AgentSource};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::service::agent_approvals::{narrow_rule_for_command, ApprovalDecision};
use crate::service::agent_git;
use crate::ui_kit::{
    active_accent, bg_elevated, code_block_frame, input_shell, pill_badge, segmented_tab,
    surface_card, STATUS_DANGER, STATUS_SUCCESS, STATUS_WARNING, text_muted, text_primary,
};
use egui::{Color32, Margin, RichText, Rounding, Stroke, Ui};

pub(super) fn render_pending_approvals_banner(ui: &mut Ui, state: &mut HubState) {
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

pub(super) fn render_new_chat_panel(ui: &mut Ui, state: &mut HubState) {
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

pub(super) fn render_transcript_search_panel(ui: &mut Ui, state: &mut HubState) {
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

pub(super) fn render_approval_rules_panel(ui: &mut Ui, state: &mut HubState) {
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

pub(super) fn render_git_drawer(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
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

pub(super) fn render_notes_drawer(ui: &mut Ui, state: &mut HubState, session: &AgentSession) {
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
