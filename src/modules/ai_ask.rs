use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    bg_elevated, bg_input, border_subtle, input_shell, pill_badge, segmented_tab, surface_card,
    text_muted, text_primary, STATUS_SUCCESS, STATUS_WARNING,
};
use egui::{Context, Margin, RichText, Rounding, Stroke, Ui};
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
    PromptPreset {
        label: "App Help",
        instruction: "How do I do this in Aladen Hub? Be brief and include [OPEN:module-id] if relevant:",
    },
];

const TRANSLATE_TH_TO_EN: &str =
    "Translate the following Thai text to natural English. Output only the English translation:";
const TRANSLATE_EN_TO_TH: &str =
    "Translate the following text to natural Thai. Output only the Thai translation:";

fn has_thai(text: &str) -> bool {
    text.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
}

fn build_system_prompt_for_request(state: &HubState, prompt: &str) -> Option<String> {
    let trimmed = prompt.trim_start();
    if trimmed.starts_with(TRANSLATE_TH_TO_EN) || trimmed.starts_with(TRANSLATE_EN_TO_TH) {
        return Some(
            "You are a direct translator. Output only the translated text with no extra commentary."
                .to_string(),
        );
    }
    let is_general_preset = PROMPT_PRESETS
        .iter()
        .filter(|p| p.label != "App Help")
        .any(|p| trimmed.starts_with(p.instruction));
    if is_general_preset {
        return None;
    }
    build_app_system_prompt(state)
}

fn build_app_system_prompt(state: &HubState) -> Option<String> {
    if !state.ai_app_context {
        return None;
    }
    let mut s = String::from(
        "You are the built-in assistant for Aladen Hub, a fast native Rust always-on-top desktop HUD.\n\
         Shell features: drag near any screen edge (Left/Right/Top/Bottom) to snap into a Mini Bar; \
         click the Tuck icon on the Mini Bar to hide it into the edge (hover to peek, click to restore); \
         Ctrl+K opens the Command Palette; Alt+1..9 switches dock tabs.\n\
         The ONLY modules that exist in Aladen Hub are listed below (this list is exhaustive):\n",
    );
    for m in &state.registered_modules {
        s.push_str(&format!("- {} (id: {}): {}\n", m.name, m.id, m.description));
    }
    s.push_str(
        "STRICT GROUNDING RULES:\n\
         1. Only describe modules, features, and [OPEN:id] tags that appear in the list above.\n\
         2. If the user asks about a module or feature that is NOT in the list above, DO NOT guess, invent, or explain how it works—explicitly state that it does not exist in Aladen Hub, and only suggest a real module from the list if relevant.\n\
         3. Never fabricate settings, shortcuts, or capabilities. Be concise and factual.",
    );
    Some(s)
}

fn check_unknown_module_query(prompt: &str, modules: &[crate::module_api::ModuleMeta]) -> Option<String> {
    let lower = prompt.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|t| !t.is_empty())
        .collect();
    let mod_pos = tokens.iter().position(|&t| t == "module" || t == "modules")?;
    if mod_pos == 0 || tokens[mod_pos] == "modules" {
        return None;
    }

    const GENERIC: &[&str] = &[
        "a", "an", "the", "this", "that", "these", "those", "each", "every", "any", "which",
        "what", "all", "some", "new", "other", "another", "available", "existing", "current",
        "your", "my", "our", "its", "about", "know", "use", "open", "explain", "describe", "is",
        "for", "of", "in", "on", "to", "with", "from", "hub", "aladen",
    ];
    let mut start = mod_pos;
    while start > 0 && !GENERIC.contains(&tokens[start - 1]) {
        start -= 1;
    }
    if start == mod_pos {
        return None;
    }
    let candidate = tokens[start..mod_pos].join(" ");
    let norm = |s: &str| s.to_lowercase().replace(['-', '_', ' '], "");
    let cand_norm = norm(&candidate);
    let exists = modules.iter().any(|m| {
        let id_n = norm(m.id);
        let name_n = norm(m.name);
        id_n == cand_norm || name_n == cand_norm || name_n.contains(&cand_norm) || cand_norm.contains(&name_n)
    });
    if exists {
        return None;
    }

    let mut msg = format!("There is no \"{candidate}\" module in Aladen Hub.\n\nAvailable modules:\n");
    for m in modules {
        msg.push_str(&format!("- {} ({}): {}\n", m.name, m.id, m.description));
    }
    Some(msg)
}

fn extract_open_actions(text: &str, state: &HubState) -> (String, Vec<(String, String)>) {
    let mut cleaned = text.to_string();
    let mut actions: Vec<(String, String)> = Vec::new();
    for m in &state.registered_modules {
        let tag = format!("[OPEN:{}]", m.id);
        if cleaned.contains(&tag) {
            cleaned = cleaned.replace(&tag, "").trim().to_string();
            actions.push((m.id.to_string(), m.name.to_string()));
        }
    }
    (cleaned, actions)
}

fn apply_preset(prompt: &mut String, preset: &PromptPreset) {
    // Strip any previously applied preset prefix so switching presets doesn't stack them
    let mut body = prompt.trim().to_string();
    for prefix in [TRANSLATE_TH_TO_EN, TRANSLATE_EN_TO_TH]
        .into_iter()
        .chain(PROMPT_PRESETS.iter().map(|p| p.instruction))
    {
        if let Some(rest) = body.strip_prefix(prefix) {
            body = rest.trim_start().to_string();
            break;
        }
    }

    let instruction = if preset.label == "Translate EN↔TH" {
        if has_thai(&body) {
            TRANSLATE_TH_TO_EN
        } else {
            TRANSLATE_EN_TO_TH
        }
    } else {
        preset.instruction
    };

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
        let is_detecting = state.ai_ask.is_detecting();
        if is_detecting {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let detect_btn_lbl = if is_detecting {
            "Scanning..."
        } else {
            "Detect Local AI"
        };
        let detected = state.ai_ask.detect_local(false);
        let just_finished = state.ai_ask.take_detect_finished();

        if just_finished {
            if let Some(ref rt) = detected {
                if state.ai_apply_detected || state.ai_endpoint.is_empty() {
                    state.ai_endpoint = rt.endpoint.clone();
                }
                if state.ai_apply_detected || state.ai_model.is_empty() {
                    if let Some(m) = rt.models.first() {
                        state.ai_model = m.clone();
                    }
                }
                if state.ai_apply_detected {
                    state.notify(&format!("Detected {} ({} models)", rt.runtime, rt.models.len()));
                }
            } else if state.ai_apply_detected {
                state.notify("No local AI server found (Ollama :11434, LM Studio :1234, llama.cpp :8080, Jan :1337)");
            }
            state.ai_apply_detected = false;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("AI Ask").size(14.5).strong().color(text_primary()));
            if let Some(ref rt) = detected {
                pill_badge(ui, &rt.runtime, bg_elevated(), STATUS_SUCCESS);
                if state.ai_endpoint.is_empty() {
                    state.ai_endpoint = rt.endpoint.clone();
                }
                if state.ai_model.is_empty() {
                    if let Some(m) = rt.models.first() {
                        state.ai_model = m.clone();
                    }
                }
            } else if !is_detecting {
                pill_badge(ui, "No local AI", bg_elevated(), text_muted());
            }
            if !state.ai_model.is_empty() {
                let short_model = state
                    .ai_model
                    .rsplit('/')
                    .next()
                    .unwrap_or(&state.ai_model);
                pill_badge(ui, short_model, bg_elevated(), text_muted());
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ep_lbl = if state.ai_show_config {
                    "▾ Endpoint"
                } else {
                    "▸ Endpoint"
                };
                if segmented_tab(ui, state.ai_show_config, ep_lbl).clicked() {
                    state.ai_show_config = !state.ai_show_config;
                }
                if secondary_button(ui, detect_btn_lbl).clicked() && !is_detecting {
                    force_detect = true;
                    state.ai_apply_detected = true;
                }
            });
        });

        if force_detect {
            let _ = state.ai_ask.detect_local(true);
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        if state.ai_show_config {
            ui.add_space(6.0);
            surface_card(ui, |ui| {
                if let Some(ref rt) = detected {
                    if !rt.models.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Detected:").size(11.5).color(text_muted()));
                            for m in rt.models.iter().take(6) {
                                if segmented_tab(ui, state.ai_model == *m, m).clicked() {
                                    state.ai_endpoint = rt.endpoint.clone();
                                    state.ai_model = m.clone();
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                for (lbl, val, hint, is_pw) in [
                    (
                        "Endpoint",
                        &mut state.ai_endpoint,
                        "http://127.0.0.1:11434/v1/chat/completions",
                        false,
                    ),
                    ("Model", &mut state.ai_model, "llama3.2 / gpt-4o-mini", false),
                    ("API Key", &mut state.ai_api_key, "Optional Bearer token", true),
                ] {
                    ui.horizontal(|ui| {
                        ui.allocate_ui(egui::vec2(62.0_f32, 0.0_f32), |ui| {
                            ui.label(RichText::new(lbl).size(11.5).color(text_muted()));
                        });
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(val)
                                    .password(is_pw)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(hint),
                            );
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        }

        ui.add_space(8.0);
        // Response card fills space cleanly above the composer
        let composer_reserve = 160.0_f32;
        let resp_h = (ui.available_height() - composer_reserve).max(130.0_f32);
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Response").size(12.0).strong().color(text_muted()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !state.ai_response.is_empty() || !state.ai_prompt.is_empty() {
                        if danger_button(ui, "Clear").clicked() {
                            state.ai_prompt.clear();
                            state.ai_response.clear();
                        }
                    }
                    if !state.ai_response.is_empty() && secondary_button(ui, "Copy").clicked() {
                        state.clipboard.write_text(&state.ai_response);
                        state.notify("Copied AI response");
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("ai_ask_response_scroll")
                .max_height((resp_h - 46.0_f32).max(80.0_f32))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if is_busy && state.ai_response.is_empty() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Thinking...")
                                    .size(12.5)
                                    .color(STATUS_WARNING),
                            );
                        });
                    } else if state.ai_response.is_empty() {
                        ui.label(
                            RichText::new("Ask a question or pick a preset below...")
                                .size(12.5)
                                .color(text_muted()),
                        );
                    } else {
                        let (clean_reply, open_actions) = extract_open_actions(&state.ai_response, state);
                        crate::modules::agent_hud::markdown::render_basic_markdown(
                            ui,
                            "ai_ask_resp",
                            &clean_reply,
                        );
                        if !open_actions.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for (mod_id, mod_name) in open_actions {
                                    if primary_action(ui, &format!("Open {mod_name} ↗"), true).clicked() {
                                        state.active_module_id = mod_id;
                                    }
                                }
                            });
                        }
                    }
                });
        });

        ui.add_space(8.0);
        // 1-click Prompt Presets
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0_f32, 5.0_f32);
            for preset in PROMPT_PRESETS {
                if secondary_button(ui, preset.label).clicked() {
                    apply_preset(&mut state.ai_prompt, preset);
                    state.notify(&format!("Preset: {}", preset.label));
                }
            }
        });

        ui.add_space(6.0);
        // Unified modern composer box
        let mut submit_requested = false;
        egui::Frame::none()
            .fill(bg_input())
            .stroke(Stroke::new(1.0_f32, border_subtle()))
            .rounding(Rounding::same(10.0_f32))
            .inner_margin(Margin::symmetric(10.0_f32, 8.0_f32))
            .show(ui, |ui| {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut state.ai_prompt)
                        .frame(false)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Ask anything... (Ctrl+Enter to send)"),
                );
                if resp.has_focus()
                    && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))
                {
                    submit_requested = true;
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if segmented_tab(ui, state.ai_app_context, "App Context")
                        .on_hover_text("Give the AI knowledge of Aladen Hub's modules & shortcuts")
                        .clicked()
                    {
                        state.ai_app_context = !state.ai_app_context;
                    }
                    if is_busy {
                        ui.spinner();
                        ui.label(
                            RichText::new("Running local inference...")
                                .size(11.5)
                                .color(STATUS_WARNING),
                        );
                    } else {
                        ui.label(
                            RichText::new("Ctrl + Enter to send")
                                .size(11.0)
                                .color(text_muted()),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_ask = !is_busy && !state.ai_prompt.trim().is_empty();
                        let ask_label = if is_busy { "Thinking..." } else { "Ask AI ↗" };
                        if primary_action(ui, ask_label, can_ask).clicked()
                            || (submit_requested && can_ask)
                        {
                            if let Some(msg) = state
                                .ai_app_context
                                .then(|| check_unknown_module_query(&state.ai_prompt, &state.registered_modules))
                                .flatten()
                            {
                                state.ai_response = msg;
                            } else {
                                let sys = build_system_prompt_for_request(state, &state.ai_prompt);
                                state.ai_ask.ask_async(
                                    &state.ai_endpoint,
                                    &state.ai_model,
                                    &state.ai_api_key,
                                    sys,
                                    &state.ai_prompt,
                                );
                                ctx.request_repaint_after(Duration::from_millis(80));
                            }
                        }
                    });
                });
            });
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        if state.ai_ask.is_busy() {
            ui.spinner();
            ui.label(
                RichText::new("AI…")
                    .size(9.5_f32)
                    .color(STATUS_WARNING),
            );
        } else {
            ui.label(
                RichText::new("Ready")
                    .size(9.5_f32)
                    .color(text_muted()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_modules() -> Vec<ModuleMeta> {
        vec![
            ModuleMeta {
                id: "notes",
                name: "Notes",
                description: "Persistent multi-tab scratchpad notes",
                icon: "📝",
                category: ModuleCategory::Productivity,
                default_pinned: true,
            },
            ModuleMeta {
                id: "ai-ask",
                name: "AI Ask",
                description: "Quick local prompt assistant",
                icon: "✨",
                category: ModuleCategory::Productivity,
                default_pinned: true,
            },
        ]
    }

    #[test]
    fn has_thai_detects_thai_script() {
        assert!(has_thai("แมวดำ"));
        assert!(has_thai("hello แมว world"));
        assert!(!has_thai("black cat"));
        assert!(!has_thai(""));
    }

    #[test]
    fn apply_preset_translate_picks_direction_and_does_not_stack() {
        let translate = PROMPT_PRESETS
            .iter()
            .find(|p| p.label == "Translate EN↔TH")
            .unwrap();
        let polish = PROMPT_PRESETS.iter().find(|p| p.label == "Polish").unwrap();

        let mut p = "แมวดำ".to_string();
        apply_preset(&mut p, translate);
        assert!(p.starts_with(TRANSLATE_TH_TO_EN));
        assert!(p.ends_with("แมวดำ"));

        // Switching from Translate EN->TH to Polish strips old prefix cleanly
        apply_preset(&mut p, polish);
        assert!(p.starts_with(polish.instruction));
        assert!(!p.contains(TRANSLATE_TH_TO_EN));
        assert!(p.ends_with("แมวดำ"));

        // English text chooses EN -> TH
        let mut en = "black cat".to_string();
        apply_preset(&mut en, translate);
        assert!(en.starts_with(TRANSLATE_EN_TO_TH));
        assert!(en.ends_with("black cat"));
    }

    #[test]
    fn check_unknown_module_query_catches_fake_and_allows_real_modules() {
        let mods = sample_modules();

        let fake = check_unknown_module_query("I want to know the flying pan module", &mods);
        assert!(fake.is_some());
        let msg = fake.unwrap();
        assert!(msg.contains("There is no \"flying pan\" module in Aladen Hub."));
        assert!(msg.contains("Notes (notes)"));

        assert!(check_unknown_module_query("How do I use the notes module?", &mods).is_none());
        assert!(check_unknown_module_query("Tell me about AI Ask module", &mods).is_none());
        assert!(check_unknown_module_query("What modules are available?", &mods).is_none());
        assert!(check_unknown_module_query("Explain this module", &mods).is_none());
    }

    #[test]
    fn build_system_prompt_for_request_isolates_utility_presets_from_app_context() {
        let mut state = HubState::new();
        state.registered_modules = sample_modules();
        state.ai_app_context = true;

        let th_prompt = format!("{TRANSLATE_TH_TO_EN}\n\nแมวดำ");
        let sys_tr = build_system_prompt_for_request(&state, &th_prompt).unwrap();
        assert!(sys_tr.contains("direct translator"));
        assert!(!sys_tr.contains("Aladen Hub"));

        let polish = PROMPT_PRESETS.iter().find(|p| p.label == "Polish").unwrap();
        let polish_prompt = format!("{}\n\nhello", polish.instruction);
        assert!(build_system_prompt_for_request(&state, &polish_prompt).is_none());

        let app_help = PROMPT_PRESETS.iter().find(|p| p.label == "App Help").unwrap();
        let help_prompt = format!("{}\n\nhow to open notes", app_help.instruction);
        let sys_help = build_system_prompt_for_request(&state, &help_prompt).unwrap();
        assert!(sys_help.contains("STRICT GROUNDING RULES"));
        assert!(sys_help.contains("Notes (id: notes)"));

        state.ai_app_context = false;
        assert!(build_system_prompt_for_request(&state, "normal question").is_none());
    }

    #[test]
    fn extract_open_actions_only_keeps_registered_modules() {
        let mut state = HubState::new();
        state.registered_modules = sample_modules();

        let (cleaned, actions) =
            extract_open_actions("Try [OPEN:notes] or [OPEN:flying-pan].", &state);
        assert_eq!(actions, vec![("notes".to_string(), "Notes".to_string())]);
        assert!(!cleaned.contains("[OPEN:notes]"));
        assert!(cleaned.contains("[OPEN:flying-pan]"));
    }
}
