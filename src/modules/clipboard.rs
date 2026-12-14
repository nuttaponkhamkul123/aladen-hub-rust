use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, secondary_button};
use crate::ui_kit::{highlighted_card, input_shell, text_muted};
use egui::{Context, RichText, Ui};

pub struct ClipboardModule;

impl HubModule for ClipboardModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "clipboard",
            name: "Clipboard",
            description: "Searchable clipboard history with pinned entries",
            icon: "📋",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let entries = state.clipboard.poll();
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 120.0_f32).max(160.0_f32);
            ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.clipboard_search)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Filter clipboard history..."),
                    );
                });
            });
            if danger_button(ui, "Clear Unpinned").clicked() {
                state.clipboard.clear_unpinned();
            }
        });
        ui.add_space(8.0);

        let q = state.clipboard_search.trim().to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in entries
                .into_iter()
                .filter(|e| q.is_empty() || e.text.to_lowercase().contains(&q))
            {
                highlighted_card(ui, entry.pinned, |ui| {
                    ui.horizontal(|ui| {
                        let preview: String = entry.text.chars().take(120).collect();
                        ui.add(egui::Label::new(RichText::new(preview).size(12.5)).selectable(true).wrap());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "✕").clicked() {
                                state.clipboard.remove(&entry.id);
                            }
                            if secondary_button(ui, if entry.pinned { "★" } else { "☆" }).clicked() {
                                state.clipboard.toggle_pin(&entry.id);
                            }
                            if secondary_button(ui, "Copy").clicked() && state.clipboard.write_text(&entry.text) {
                                state.notify("Copied to clipboard");
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        });
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let count = state.clipboard.poll().len();
        ui.label(
            RichText::new(format!("{count} clip"))
                .size(9.5_f32)
                .monospace()
                .color(text_muted()),
        );
    }
}
