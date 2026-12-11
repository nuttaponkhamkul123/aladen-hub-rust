use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{input_shell, surface_card, text_muted};
use egui::{Context, RichText, Ui};
use std::process::Command;

pub struct OcrModule;

impl HubModule for OcrModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "ocr",
            name: "OCR",
            description: "Capture screen text and clean with AI",
            icon: "📷",
            category: ModuleCategory::Productivity,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let has_text = !state.ocr_text.trim().is_empty();

        ui.horizontal_wrapped(|ui| {
            if primary_action(ui, "Snip Screen (Win+Shift+S)", true).clicked() {
                let _ = Command::new("cmd")
                    .args(["/C", "start", "", "ms-screenclip:"])
                    .spawn();
                state.notify("Opened Windows Screen Snip");
            }
            if secondary_button(ui, "Paste Clipboard Text").clicked() {
                if let Some(first) = state.clipboard.poll().first() {
                    state.ocr_text = first.text.clone();
                    state.notify("Pasted clipboard text");
                } else {
                    state.notify("No text found in clipboard");
                }
            }
            if ui
                .add_enabled_ui(has_text, |ui| secondary_button(ui, "Copy"))
                .inner
                .clicked()
            {
                state.clipboard.write_text(&state.ocr_text);
                state.notify("Copied OCR text");
            }
            if ui
                .add_enabled_ui(has_text, |ui| secondary_button(ui, "✨ AI Clean"))
                .inner
                .clicked()
            {
                state.ai_prompt = format!(
                    "Clean up, fix OCR errors, and format this extracted text cleanly. Output only the cleaned text:\n\n{}",
                    state.ocr_text.trim()
                );
                state.active_module_id = "ai-ask".to_string();
                state.notify("Piped OCR text to AI Ask");
            }
            if ui
                .add_enabled_ui(!state.ocr_text.is_empty(), |ui| danger_button(ui, "Clear"))
                .inner
                .clicked()
            {
                state.ocr_text.clear();
                state.notify("Cleared OCR text");
            }
        });

        ui.add_space(6.0);
        surface_card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ocr_text_scroll")
                .show(ui, |ui| {
                    input_shell(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.ocr_text)
                                .frame(false)
                                .desired_rows(16)
                                .desired_width(f32::INFINITY)
                                .hint_text("OCR / extracted text appears here..."),
                        );
                    });
                });

            ui.add_space(6.0);
            let chars = state.ocr_text.chars().count();
            let lines = if state.ocr_text.is_empty() {
                0
            } else {
                state.ocr_text.lines().count()
            };
            ui.label(
                RichText::new(format!("{lines} lines  ·  {chars} chars"))
                    .size(11.5)
                    .color(text_muted()),
            );
        });
    }
}
