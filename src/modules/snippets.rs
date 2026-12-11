use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action};
use crate::ui_kit::{
    active_accent, bg_elevated, input_shell, pill_badge, segmented_tab, surface_card, text_muted,
    text_primary,
};
use egui::{Context, RichText, Ui};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnippetItem {
    pub id: String,
    pub title: String,
    pub category: String,
    pub body: String,
}

fn snippets_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("aladen-hub-rust")
        .join("snippets.json")
}

pub fn load_snippets() -> Vec<SnippetItem> {
    let path = snippets_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<SnippetItem>>(&raw) {
            return list;
        }
    }
    vec![
        SnippetItem {
            id: "snp_git_amend".into(),
            title: "Git Commit & Push".into(),
            category: "Git".into(),
            body: "git add -A && git commit -m \"chore: update ({{date}})\" && git push".into(),
        },
        SnippetItem {
            id: "snp_sql_recent".into(),
            title: "SQL Top 100 Rows".into(),
            category: "SQL".into(),
            body: "SELECT TOP 100 * FROM {{clipboard}} ORDER BY 1 DESC;".into(),
        },
        SnippetItem {
            id: "snp_prompt_review".into(),
            title: "Code Review Prompt".into(),
            category: "Prompt".into(),
            body: "Review this code for bugs, edge cases, and performance issues:\n\n{{clipboard}}".into(),
        },
    ]
}

fn save_snippets(list: &[SnippetItem]) {
    let path = snippets_path();
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    if let Ok(j) = serde_json::to_string_pretty(list) {
        let _ = fs::write(path, j);
    }
}

pub fn expand_snippet_vars(body: &str, clipboard_text: &str) -> String {
    let now = chrono::Local::now();
    body.replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M:%S").to_string())
        .replace("{{clipboard}}", clipboard_text)
}

pub struct SnippetsModule;

impl HubModule for SnippetsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "snippets",
            name: "Snippets",
            description: "Reusable code/SQL/prompt templates with {{date}} & {{clipboard}} vars",
            icon: "✂",
            category: ModuleCategory::Productivity,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        if state.snippets_list.is_empty() && !state.snippets_loaded {
            state.snippets_list = load_snippets();
            state.snippets_loaded = true;
        }

        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 80.0_f32).max(120.0_f32);
            ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.snippets_search)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Search snippets... ({{date}}, {{time}}, {{clipboard}})"),
                    );
                });
            });
            if primary_action(ui, "+ New", true).clicked() {
                state.snippets_show_add = !state.snippets_show_add;
            }
        });

        if state.snippets_show_add {
            ui.add_space(6.0);
            surface_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.allocate_ui(egui::vec2(160.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_snippet_title)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Title"),
                            );
                        });
                    });
                    ui.allocate_ui(egui::vec2(100.0_f32, 0.0_f32), |ui| {
                        input_shell(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_snippet_category)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Tag (Git/SQL)"),
                            );
                        });
                    });
                    if primary_action(
                        ui,
                        "Save",
                        !state.new_snippet_title.trim().is_empty()
                            && !state.new_snippet_body.trim().is_empty(),
                    )
                    .clicked()
                    {
                        let cat = if state.new_snippet_category.trim().is_empty() {
                            "General".into()
                        } else {
                            state.new_snippet_category.trim().to_string()
                        };
                        state.snippets_list.insert(
                            0,
                            SnippetItem {
                                id: format!("snp_{}", chrono::Utc::now().timestamp_millis()),
                                title: state.new_snippet_title.trim().to_string(),
                                category: cat,
                                body: state.new_snippet_body.trim().to_string(),
                            },
                        );
                        save_snippets(&state.snippets_list);
                        state.new_snippet_title.clear();
                        state.new_snippet_body.clear();
                        state.snippets_show_add = false;
                        state.notify("Saved snippet");
                    }
                });
                ui.add_space(4.0);
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut state.new_snippet_body)
                            .frame(false)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .hint_text("Template body... supports {{date}}, {{time}}, {{clipboard}}"),
                    );
                });
            });
        }

        ui.add_space(6.0);
        let mut cats: Vec<String> = Vec::new();
        for s in &state.snippets_list {
            if !cats.iter().any(|c| c == &s.category) {
                cats.push(s.category.clone());
            }
        }
        ui.horizontal_wrapped(|ui| {
            if segmented_tab(ui, state.snippets_cat_filter.is_none(), "All").clicked() {
                state.snippets_cat_filter = None;
            }
            for c in &cats {
                let active = state.snippets_cat_filter.as_deref() == Some(c.as_str());
                if segmented_tab(ui, active, c).clicked() {
                    state.snippets_cat_filter = if active { None } else { Some(c.clone()) };
                }
            }
        });

        ui.add_space(8.0);
        let q = state.snippets_search.trim().to_lowercase();
        let cat_filter = state.snippets_cat_filter.clone();
        let items = state.snippets_list.clone();
        let mut delete_id: Option<String> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            for s in items.iter().filter(|s| {
                let cat_ok = cat_filter.as_deref().map(|c| c == s.category).unwrap_or(true);
                let q_ok = q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || s.body.to_lowercase().contains(&q)
                    || s.category.to_lowercase().contains(&q);
                cat_ok && q_ok
            }) {
                surface_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&s.title).size(13.0).strong().color(text_primary()));
                        pill_badge(ui, &s.category, bg_elevated(), active_accent());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "✕").clicked() {
                                delete_id = Some(s.id.clone());
                            }
                            if primary_action(ui, "Copy", true).clicked() {
                                let clip = arboard::Clipboard::new()
                                    .ok()
                                    .and_then(|mut c| c.get_text().ok())
                                    .unwrap_or_default();
                                let expanded = expand_snippet_vars(&s.body, &clip);
                                state.clipboard.write_text(&expanded);
                                state.notify(&format!("Copied snippet: {}", s.title));
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(&s.body).size(11.5).monospace().color(text_muted()));
                });
                ui.add_space(6.0);
            }
        });

        if let Some(id) = delete_id {
            state.snippets_list.retain(|s| s.id != id);
            save_snippets(&state.snippets_list);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_clipboard_and_date() {
        let out = expand_snippet_vars("SELECT * FROM {{clipboard}} -- {{date}}", "users");
        assert!(out.starts_with("SELECT * FROM users -- "));
        assert!(!out.contains("{{date}}"));
    }
}
