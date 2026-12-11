use crate::app::HubState;
use crate::model::types::LaunchAction;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    active_accent, bg_elevated, border_strong, input_shell, pill_badge, segmented_tab,
    surface_card, text_muted, text_primary,
};
use egui::{Align2, Color32, Context, Margin, RichText, Rounding, Stroke, Ui, Vec2};

pub struct LauncherModule;

impl HubModule for LauncherModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "launcher",
            name: "Launcher",
            description: "Quickly open apps, folders, URLs, and system tools",
            icon: "🚀",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 175.0_f32).max(140.0_f32);
            ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.launcher_search)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Search actions..."),
                    );
                });
            });
            if segmented_tab(ui, !state.launcher_grid, "List").clicked() {
                state.launcher_grid = false;
            }
            if segmented_tab(ui, state.launcher_grid, "Grid").clicked() {
                state.launcher_grid = true;
            }
            if primary_action(ui, "+ Add", true).clicked() {
                state.launcher_show_add = true;
            }
        });

        ui.add_space(8.0);
        let all_actions = state.launcher.list_actions(false);
        let mut categories: Vec<(String, usize)> = Vec::new();
        for a in &all_actions {
            let k = if a.kind.trim().is_empty() {
                "Other".to_string()
            } else {
                a.kind.trim().to_string()
            };
            if let Some(entry) = categories.iter_mut().find(|(name, _)| name == &k) {
                entry.1 += 1;
            } else {
                categories.push((k, 1));
            }
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0_f32, 6.0_f32);
            if segmented_tab(
                ui,
                state.launcher_category_filter.is_none(),
                &format!("All ({})", all_actions.len()),
            )
            .clicked()
            {
                state.launcher_category_filter = None;
            }
            for (cat, count) in &categories {
                let active = state.launcher_category_filter.as_deref() == Some(cat.as_str());
                if segmented_tab(ui, active, &format!("{cat} ({count})")).clicked() {
                    state.launcher_category_filter = if active { None } else { Some(cat.clone()) };
                }
            }
        });

        ui.add_space(8.0);
        let q = state.launcher_search.trim().to_lowercase();
        let active_cat = state.launcher_category_filter.clone();
        let actions: Vec<LaunchAction> = all_actions
            .into_iter()
            .filter(|a| {
                let cat_ok = match &active_cat {
                    Some(cat) => a.kind.eq_ignore_ascii_case(cat),
                    None => true,
                };
                let text_ok = q.is_empty()
                    || a.name.to_lowercase().contains(&q)
                    || a.subtitle.to_lowercase().contains(&q)
                    || a.kind.to_lowercase().contains(&q);
                cat_ok && text_ok
            })
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            if state.launcher_grid {
                let gap = 8.0_f32;
                let avail_w = (ui.available_width() - 6.0_f32).max(180.0_f32);
                let min_outer_w = 196.0_f32;
                let cols = ((avail_w + gap) / (min_outer_w + gap))
                    .floor()
                    .max(1.0_f32) as usize;
                let outer_w = ((avail_w - gap * (cols as f32 - 1.0_f32)) / cols as f32)
                    .floor()
                    .max(140.0_f32);
                let inner_w = (outer_w - 24.0_f32).max(100.0_f32);
                let inner_h = 104.0_f32;

                for row in actions.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for action in row {
                            surface_card(ui, |ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(inner_w, inner_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(inner_w);
                                        ui.horizontal(|ui| {
                                            ui.set_min_height(22.0_f32);
                                            pill_badge(ui, &action.kind, bg_elevated(), active_accent());
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if !action.built_in
                                                        && danger_button(ui, "✕").clicked()
                                                    {
                                                        state.launcher.remove_custom(&action.id);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(4.0_f32);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&action.name)
                                                    .size(13.0_f32)
                                                    .strong(),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&action.subtitle)
                                                    .size(11.0_f32)
                                                    .color(text_muted()),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&action.subtitle);

                                        ui.with_layout(
                                            egui::Layout::bottom_up(egui::Align::Min),
                                            |ui| {
                                                if secondary_button(ui, "Run ↗").clicked() {
                                                    if let Err(e) = state.launcher.run(action) {
                                                        state.notify(&format!("Launch failed: {e}"));
                                                    }
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                        }
                    });
                    ui.add_space(gap);
                }
            } else {
                for action in actions {
                    surface_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&action.name).size(13.0).strong());
                                    pill_badge(ui, &action.kind, bg_elevated(), active_accent());
                                });
                                ui.label(
                                    RichText::new(&action.subtitle).size(11.5).color(text_muted()),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !action.built_in && danger_button(ui, "Delete").clicked() {
                                    state.launcher.remove_custom(&action.id);
                                }
                                if secondary_button(ui, "Run ↗").clicked() {
                                    if let Err(e) = state.launcher.run(&action) {
                                        state.notify(&format!("Launch failed: {e}"));
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(5.0);
                }
            }
        });

        if state.launcher_show_add {
            render_add_launcher_dialog(ctx, state);
        }
    }
}

fn render_add_launcher_dialog(ctx: &Context, state: &mut HubState) {
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("launcher_add_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(150));
            if resp.clicked() {
                close = true;
            }
        });

    let modal_w = (screen.width() - 48.0_f32).clamp(280.0_f32, 460.0_f32);
    egui::Area::new(egui::Id::new("launcher_add_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let frame = egui::Frame::none()
                .fill(bg_elevated())
                .stroke(Stroke::new(1.0_f32, border_strong()))
                .rounding(Rounding::same(12.0_f32))
                .inner_margin(Margin::same(16.0_f32))
                .shadow(egui::epaint::Shadow {
                    offset: Vec2::new(0.0_f32, 10.0_f32),
                    blur: 24.0_f32,
                    spread: 0.0_f32,
                    color: Color32::from_black_alpha(180),
                });

            frame.show(ui, |ui| {
                ui.set_width(modal_w);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Add Launch Action")
                            .size(14.5_f32)
                            .strong()
                            .color(text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "✕").clicked() {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0_f32);
                ui.label(RichText::new("Name").size(12.0_f32).color(text_muted()));
                ui.add_space(3.0_f32);
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_action_name)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("e.g. Project Folder, GitHub, Postman"),
                    );
                });

                ui.add_space(8.0_f32);
                ui.label(
                    RichText::new("Target (path, command, or URL)")
                        .size(12.0_f32)
                        .color(text_muted()),
                );
                ui.add_space(3.0_f32);
                ui.horizontal(|ui| {
                    let target_w = (ui.available_width() - 80.0_f32).max(140.0_f32);
                    ui.allocate_ui(egui::vec2(target_w, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_action_target)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("C:\\... or https://..."),
                            );
                        });
                    });
                    if secondary_button(ui, "Browse").clicked() {
                        if let Some(file) = rfd::FileDialog::new().pick_file() {
                            state.new_action_target = file.to_string_lossy().to_string();
                            if state.new_action_name.trim().is_empty() {
                                if let Some(stem) = file.file_stem() {
                                    state.new_action_name = stem.to_string_lossy().to_string();
                                }
                            }
                        }
                    }
                });

                ui.add_space(8.0_f32);
                ui.label(RichText::new("Category").size(12.0_f32).color(text_muted()));
                ui.add_space(4.0_f32);
                ui.horizontal_wrapped(|ui| {
                    for preset in ["Path", "URL", "Terminal", "IDE", "System", "App"] {
                        if segmented_tab(ui, state.new_action_kind == preset, preset).clicked() {
                            state.new_action_kind = preset.to_string();
                        }
                    }
                    ui.allocate_ui(egui::vec2(100.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_action_kind)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Custom tag"),
                            );
                        });
                    });
                });

                ui.add_space(12.0_f32);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_save = !state.new_action_name.trim().is_empty()
                        && !state.new_action_target.trim().is_empty();
                    if primary_action(ui, "Save Action", can_save).clicked() {
                        let kind = if state.new_action_kind.trim().is_empty() {
                            "Path".to_string()
                        } else {
                            state.new_action_kind.trim().to_string()
                        };
                        state.launcher.add_custom(
                            state.new_action_name.trim().to_string(),
                            state.new_action_target.trim().to_string(),
                            kind,
                            state.new_action_target.trim().to_string(),
                        );
                        state.new_action_name.clear();
                        state.new_action_target.clear();
                        state.launcher_show_add = false;
                        state.notify("Added custom launch action");
                    }
                    if secondary_button(ui, "Cancel").clicked() {
                        close = true;
                    }
                });
            });
        });

    if close {
        state.launcher_show_add = false;
    }
}
