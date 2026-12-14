use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, secondary_button};
use crate::service::file_drop::format_bytes;
use crate::ui_kit::{
    active_accent, bg_elevated, input_shell, pill_badge, surface_card, text_muted, text_primary,
};
use egui::{Context, RichText, Ui};
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub struct PortsModule;

fn format_uptime(secs: u64) -> String {
    if secs >= 86_400 {
        format!("{}d {}h", secs / 86_400, (secs % 86_400) / 3600)
    } else if secs >= 3600 {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}

fn open_folder_path(path: &str) {
    let mut cmd = Command::new("explorer");
    cmd.arg(path);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let _ = cmd.spawn();
}

impl HubModule for PortsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "ports",
            name: "Ports",
            description: "Inspect listening TCP ports, command lines, and kill processes",
            icon: "🔌",
            category: ModuleCategory::System,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let mut force = false;
        let ports = state.ports.list(false);
        let q = state.ports_filter.trim().to_lowercase();
        let filtered: Vec<_> = ports
            .into_iter()
            .filter(|item| {
                q.is_empty()
                    || item.port.to_string().contains(&q)
                    || item.pid.to_string().contains(&q)
                    || item.process_name.to_lowercase().contains(&q)
                    || item.address.to_lowercase().contains(&q)
                    || item.cmd_line.to_lowercase().contains(&q)
                    || item.cwd.to_lowercase().contains(&q)
                    || item.exe_path.to_lowercase().contains(&q)
            })
            .collect();

        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 180.0_f32).max(140.0_f32);
            ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ports_filter)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Filter port, PID, process, cmd, or folder..."),
                    );
                });
            });
            pill_badge(
                ui,
                &format!("{} listening", filtered.len()),
                bg_elevated(),
                text_muted(),
            );
            if secondary_button(ui, "↻ Refresh").clicked() {
                force = true;
            }
        });
        if force {
            let _ = state.ports.list(true);
        }
        ui.add_space(8.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in filtered {
                surface_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        pill_badge(ui, &p.port.to_string(), bg_elevated(), active_accent());
                        ui.label(RichText::new(&p.process_name).strong().color(text_primary()));
                        let mut meta = format!("PID {} · {}", p.pid, p.address);
                        if p.memory_bytes > 0 {
                            meta.push_str(&format!(" · {}", format_bytes(p.memory_bytes)));
                        }
                        if p.run_time_secs > 0 {
                            meta.push_str(&format!(" · {}", format_uptime(p.run_time_secs)));
                        }
                        ui.label(RichText::new(meta).size(11.5).color(text_muted()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "Kill").clicked() {
                                match state.ports.kill_pid(p.pid) {
                                    Ok(_) => state.notify(&format!("Killed PID {}", p.pid)),
                                    Err(e) => state.notify(&format!("Kill failed: {e}")),
                                }
                            }
                            let folder_target = if !p.cwd.is_empty() {
                                Some(p.cwd.clone())
                            } else if !p.exe_path.is_empty() {
                                Path::new(&p.exe_path)
                                    .parent()
                                    .map(|dir| dir.to_string_lossy().to_string())
                            } else {
                                None
                            };
                            if let Some(dir) = folder_target {
                                if secondary_button(ui, "Folder")
                                    .on_hover_text(&dir)
                                    .clicked()
                                {
                                    open_folder_path(&dir);
                                }
                            }
                            if secondary_button(ui, "Copy")
                                .on_hover_text(format!("Copy http://127.0.0.1:{}", p.port))
                                .clicked()
                            {
                                state
                                    .clipboard
                                    .write_text(&format!("http://127.0.0.1:{}", p.port));
                                state.notify(&format!("Copied http://127.0.0.1:{}", p.port));
                            }
                        });
                    });

                    let detail_cmd = if !p.cmd_line.is_empty() {
                        &p.cmd_line
                    } else {
                        &p.exe_path
                    };
                    if !detail_cmd.is_empty() || !p.cwd.is_empty() {
                        ui.add_space(4.0);
                    }
                    if !detail_cmd.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(detail_cmd)
                                    .size(11.0)
                                    .monospace()
                                    .color(text_muted()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(detail_cmd);
                    }
                    if !p.cwd.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("📁 {}", p.cwd))
                                    .size(11.0)
                                    .color(text_muted()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&p.cwd);
                    }
                });
                ui.add_space(5.0);
            }
        });
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let count = state.ports.list(false).len();
        ui.label(
            RichText::new(format!("{count} port"))
                .size(9.5_f32)
                .monospace()
                .color(text_muted()),
        );
    }
}
