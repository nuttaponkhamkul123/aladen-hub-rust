use crate::app::HubState;
use crate::model::types::LaunchAction;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{input_shell, pill_badge, segmented_tab, surface_card, active_accent, bg_elevated, text_muted};
use egui::{Context, RichText, Ui};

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

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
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
                state.launcher_show_add = !state.launcher_show_add;
            }
        });

        if state.launcher_show_add {
            ui.add_space(6.0);
            surface_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Name").size(12.0).color(text_muted()));
                    ui.allocate_ui(egui::vec2(140.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_action_name)
                                    .frame(false)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                    ui.label(RichText::new("Target").size(12.0).color(text_muted()));
                    ui.allocate_ui(egui::vec2(220.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_action_target)
                                    .frame(false)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                    if primary_action(ui, "Save", !state.new_action_name.trim().is_empty()).clicked()
                    {
                        state.launcher.add_custom(
                            state.new_action_name.trim().to_string(),
                            state.new_action_target.trim().to_string(),
                            "Path".to_string(),
                            state.new_action_target.trim().to_string(),
                        );
                        state.new_action_name.clear();
                        state.new_action_target.clear();
                        state.launcher_show_add = false;
                        state.notify("Added custom launch action");
                    }
                });
            });
        }

        ui.add_space(8.0);
        let q = state.launcher_search.trim().to_lowercase();
        let actions: Vec<LaunchAction> = state
            .launcher
            .list_actions(false)
            .into_iter()
            .filter(|a| {
                q.is_empty()
                    || a.name.to_lowercase().contains(&q)
                    || a.subtitle.to_lowercase().contains(&q)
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
    }
}
