use crate::app::HubState;
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::service::file_drop::format_bytes;
use crate::ui_kit::{
    bg_elevated, pill_badge, surface_card, text_muted, text_primary, STATUS_SUCCESS,
};
use egui::{Context, RichText, Ui};

pub struct FileDropModule;

impl HubModule for FileDropModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "file-drop",
            name: "File Drop",
            description: "Drag-and-drop file shelf with 1-click LAN HTTP sharing",
            icon: "📦",
            category: ModuleCategory::Productivity,
            default_pinned: false,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        let n = state.file_drop.list().len();
        if state.file_drop.is_sharing() {
            Some(ModuleBadge {
                text: "LIVE".into(),
                tone: BadgeTone::Success,
            })
        } else if n > 0 {
            Some(ModuleBadge {
                text: n.to_string(),
                tone: BadgeTone::Accent,
            })
        } else {
            None
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        let dropped: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            state.file_drop.add_path(&p);
        }

        let sharing = state.file_drop.is_sharing();
        ui.horizontal(|ui| {
            ui.label(RichText::new("File Drop & LAN Share").size(14.5).strong().color(text_primary()));
            if sharing {
                pill_badge(ui, "LAN Live", bg_elevated(), STATUS_SUCCESS);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if sharing {
                    if danger_button(ui, "Stop Share").clicked() {
                        state.file_drop.stop_share();
                        state.notify("Stopped LAN file share");
                    }
                } else if primary_action(ui, "Start LAN Share", !state.file_drop.list().is_empty())
                    .clicked()
                {
                    match state.file_drop.start_share() {
                        Ok(url) => {
                            state.clipboard.write_text(&url);
                            state.notify(&format!("Sharing at {url} (copied)"));
                        }
                        Err(e) => state.notify(&format!("Share failed: {e}")),
                    }
                }
                if secondary_button(ui, "+ Add Files").clicked() {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        for f in files {
                            state.file_drop.add_path(&f);
                        }
                    }
                }
                if !state.file_drop.list().is_empty() && danger_button(ui, "Clear").clicked() {
                    state.file_drop.clear();
                }
            });
        });

        if let Some(url) = state.file_drop.share_url() {
            ui.add_space(6.0);
            surface_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("LAN URL:").size(12.0).color(text_muted()));
                    ui.label(RichText::new(&url).size(12.0).monospace().color(STATUS_SUCCESS));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "Copy URL").clicked() {
                            state.clipboard.write_text(&url);
                            state.notify("Copied LAN share URL");
                        }
                    });
                });
            });
        }

        ui.add_space(8.0);
        let files = state.file_drop.list();
        if files.is_empty() {
            surface_card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        RichText::new("Drag & drop files anywhere onto this window, or click + Add Files")
                            .size(12.5)
                            .color(text_muted()),
                    );
                    ui.add_space(24.0);
                });
            });
            return;
        }

        let mut remove_idx = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, f) in files.iter().enumerate() {
                surface_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&f.name).size(13.0).strong().color(text_primary()));
                            ui.label(
                                RichText::new(format!("{} · {}", format_bytes(f.size_bytes), f.path))
                                    .size(11.0)
                                    .color(text_muted()),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "✕").clicked() {
                                remove_idx = Some(idx);
                            }
                            if secondary_button(ui, "Copy Path").clicked() {
                                state.clipboard.write_text(&f.path);
                                state.notify("Copied file path");
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        });
        if let Some(i) = remove_idx {
            state.file_drop.remove(i);
        }
    }
}
