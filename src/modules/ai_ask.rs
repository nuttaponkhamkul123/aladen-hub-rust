use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    input_shell, pill_badge, surface_card, bg_elevated, STATUS_SUCCESS, STATUS_WARNING, text_muted,
};
use egui::{Context, RichText, Ui};
use std::time::Duration;

struct PromptPreset {
    label: &'static str,
    instruction: &'static str,
}

const PROMPT_PRESETS: &[PromptPreset] = &[
    PromptPreset {
        label: "Polish",
        instruction: "Rewrite this message to be clear, polite, and professional. Output only the rewritten message:",
    },
    PromptPreset {
        label: "Translate EN↔TH",
        instruction: "If the text is in Thai, translate it to natural English. If it is in English or another language, translate it to natural Thai. Output only the translation:",
    },
    PromptPreset {
        label: "Summarize",
        instruction: "Summarize the following text concisely into key bullet points:",
    },
    PromptPreset {
        label: "Explain Code",
        instruction: "Explain what this code or error means and how to fix it concisely:",
    },
    PromptPreset {
        label: "Fix Grammar",
        instruction: "Fix all grammar, spelling, and punctuation errors in the following text while keeping the original meaning. Output only the corrected text:",
    },
    PromptPreset {
        label: "SQL / Regex",
        instruction: "Write a clean, readable SQL query or regular expression (with a brief usage note) for the following request:",
    },
];

fn apply_preset(prompt: &mut String, instruction: &str) {
    // Strip any previously applied preset prefix so switching presets doesn't stack them
    let mut body = prompt.trim().to_string();
    for preset in PROMPT_PRESETS {
        if let Some(rest) = body.strip_prefix(preset.instruction) {
            body = rest.trim_start().to_string();
            break;
        }
    }

    if body.is_empty() {
        *prompt = format!("{instruction}\n\n");
    } else {
        *prompt = format!("{instruction}\n\n{body}");
    }
}

pub struct AiAskModule;

impl HubModule for AiAskModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "ai-ask",
            name: "AI Ask",
            description: "Quick local Ollama/LM Studio & OpenAI-compatible prompt assistant",
            icon: "✨",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        // Poll background AI worker result
        if let Some(res) = state.ai_ask.take_result() {
            match res {
                Ok(ans) => {
                    state.ai_response = ans;
                    state.notify("AI response ready");
                }
                Err(e) => {
                    state.ai_response = format!("Error: {e}");
                }
            }
        }

        let is_busy = state.ai_ask.is_busy();
        if is_busy {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        let mut force_detect = false;
        ui.horizontal(|ui| {
            if secondary_button(ui, "Detect Local AI").clicked() {
                force_detect = true;
            }
            if let Some(rt) = state.ai_ask.detect_local(force_detect) {
                pill_badge(
                    ui,
                    &format!("{} ({} models)", rt.runtime, rt.models.len()),
                    bg_elevated(),
                    STATUS_SUCCESS,
                );
                if state.ai_endpoint.is_empty() {
                    state.ai_endpoint = rt.endpoint;
                }
                if state.ai_model.is_empty() {
                    if let Some(m) = rt.models.first() {
                        state.ai_model = m.clone();
                    }
                }
            } else {
                ui.label(
                    RichText::new("No local runtime detected")
                        .size(11.5)
                        .color(text_muted()),
                );
            }
        });

        ui.add_space(6.0);
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Endpoint").size(12.0).color(text_muted()));
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_endpoint)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("http://127.0.0.1:11434/v1/chat/completions"),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Model   ").size(12.0).color(text_muted()));
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_model)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("llama3.2 / gpt-4o-mini"),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("API Key ").size(12.0).color(text_muted()));
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_api_key)
                            .password(true)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Optional Bearer token"),
                    );
                });
            });
        });

        ui.add_space(6.0);
        // 1-click Prompt Presets
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.label(RichText::new("Presets:").size(11.5).strong().color(text_muted()));
            for preset in PROMPT_PRESETS {
                if secondary_button(ui, preset.label).clicked() {
                    apply_preset(&mut state.ai_prompt, preset.instruction);
                    state.notify(&format!("Preset: {}", preset.label));
                }
            }
        });

        ui.add_space(6.0);
        let mut submit_requested = false;
        input_shell(ui, |ui| {
            let resp = ui.add(
                egui::TextEdit::multiline(&mut state.ai_prompt)
                    .frame(false)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Ask anything... (Ctrl+Enter to send)"),
            );
            if resp.has_focus()
                && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))
            {
                submit_requested = true;
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let can_ask = !is_busy && !state.ai_prompt.trim().is_empty();
            let ask_label = if is_busy { "Thinking..." } else { "Ask AI" };
            if primary_action(ui, ask_label, can_ask).clicked() || (submit_requested && can_ask) {
                state.ai_ask.ask_async(
                    &state.ai_endpoint,
                    &state.ai_model,
                    &state.ai_api_key,
                    &state.ai_prompt,
                );
                ctx.request_repaint_after(Duration::from_millis(80));
            }

            if is_busy {
                ui.spinner();
                pill_badge(ui, "Thinking...", bg_elevated(), STATUS_WARNING);
            }

            if secondary_button(ui, "Copy Reply").clicked() && !state.ai_response.is_empty() {
                state.clipboard.write_text(&state.ai_response);
                state.notify("Copied AI response");
            }

            if danger_button(ui, "Clear").clicked() {
                state.ai_prompt.clear();
                state.ai_response.clear();
            }
        });

        ui.add_space(6.0);
        surface_card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ai_ask_response_scroll")
                .show(ui, |ui| {
                    if is_busy && state.ai_response.is_empty() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Thinking...")
                                    .size(12.5)
                                    .color(STATUS_WARNING),
                            );
                        });
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new(if state.ai_response.is_empty() {
                                    "AI response will appear here..."
                                } else {
                                    &state.ai_response
                                })
                                .size(12.5)
                                .color(if state.ai_response.is_empty() {
                                    text_muted()
                                } else {
                                    egui::Color32::from_rgb(226, 232, 240)
                                }),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    }
                });
        });
    }
}
