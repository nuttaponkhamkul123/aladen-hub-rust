use crate::app::HubState;
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    bg_elevated, code_block_frame, input_shell, pill_badge, surface_card, text_muted, text_primary,
    STATUS_DANGER, STATUS_SUCCESS, STATUS_WARNING,
};
use egui::{Color32, Context, RichText, Ui};
use std::time::Duration;

pub struct TasksModule;

impl HubModule for TasksModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "tasks",
            name: "Task Runner",
            description: "Run saved project commands with live streaming output",
            icon: "▶",
            category: ModuleCategory::Tools,
            default_pinned: false,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        if state.task_runner.is_running() {
            Some(ModuleBadge {
                text: "RUN".into(),
                tone: BadgeTone::Warning,
            })
        } else {
            None
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        let running = state.task_runner.is_running();
        if running {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Task Runner").size(14.5).strong().color(text_primary()));
            if running {
                ui.spinner();
                pill_badge(ui, "Running", bg_elevated(), STATUS_WARNING);
            } else if let Some(code) = state.task_runner.last_exit_code() {
                pill_badge(
                    ui,
                    &format!("Exit {code}"),
                    bg_elevated(),
                    if code == 0 { STATUS_SUCCESS } else { STATUS_DANGER },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if running && danger_button(ui, "■ Stop").clicked() {
                    state.task_runner.stop();
                    state.notify("Stopped task");
                }
                if primary_action(ui, "+ Add Task", true).clicked() {
                    state.tasks_show_add = !state.tasks_show_add;
                }
            });
        });

        if state.tasks_show_add {
            ui.add_space(6.0);
            surface_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.allocate_ui(egui::vec2(140.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_task_name)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Task name"),
                            );
                        });
                    });
                    ui.allocate_ui(egui::vec2(220.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_task_cmd)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Command (e.g. cargo test)"),
                            );
                        });
                    });
                    if primary_action(
                        ui,
                        "Save",
                        !state.new_task_name.trim().is_empty()
                            && !state.new_task_cmd.trim().is_empty(),
                    )
                    .clicked()
                    {
                        state.task_runner.add(
                            state.new_task_name.trim().to_string(),
                            state.new_task_cmd.trim().to_string(),
                            state.new_task_cwd.trim().to_string(),
                        );
                        state.new_task_name.clear();
                        state.new_task_cmd.clear();
                        state.tasks_show_add = false;
                        state.notify("Saved task");
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui(egui::vec2((ui.available_width() - 80.0).max(120.0), 0.0), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_task_cwd)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Working directory..."),
                            );
                        });
                    });
                    if secondary_button(ui, "Browse").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            state.new_task_cwd = dir.to_string_lossy().to_string();
                        }
                    }
                });
            });
        }

        ui.add_space(8.0);
        let tasks = state.task_runner.list();
        egui::ScrollArea::vertical()
            .id_salt("tasks_list_scroll")
            .max_height(180.0_f32)
            .show(ui, |ui| {
                for t in tasks {
                    surface_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&t.name).size(13.0).strong().color(text_primary()));
                                ui.label(
                                    RichText::new(format!("{}  ({})", t.command, t.cwd))
                                        .size(11.0)
                                        .monospace()
                                        .color(text_muted()),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if danger_button(ui, "✕").clicked() {
                                    state.task_runner.remove(&t.id);
                                }
                                if primary_action(ui, "Run ▶", !running).clicked() {
                                    state.task_runner.run(&t.command, &t.cwd);
                                    ctx.request_repaint_after(Duration::from_millis(80));
                                }
                            });
                        });
                    });
                    ui.add_space(5.0);
                }
            });

        ui.add_space(6.0);
        let out_txt = state.task_runner.output_text();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Output").size(12.0).strong().color(text_muted()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !out_txt.is_empty() && secondary_button(ui, "Clear").clicked() {
                    state.task_runner.clear_output();
                }
                if !out_txt.is_empty() && secondary_button(ui, "Copy").clicked() {
                    state.clipboard.write_text(&out_txt);
                    state.notify("Copied task output");
                }
            });
        });
        ui.add_space(4.0);
        code_block_frame(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("tasks_output_scroll")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(if out_txt.is_empty() {
                                "Click Run ▶ on any task to stream output..."
                            } else {
                                &out_txt
                            })
                            .size(11.5)
                            .monospace()
                            .color(Color32::from_rgb(203, 213, 225)),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                });
        });
    }
}
