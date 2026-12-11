use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, secondary_button};
use crate::ui_kit::{
    input_shell, pill_badge, segmented_tab, surface_card, bg_elevated, STATUS_SUCCESS, text_muted,
};
use egui::{Context, RichText, Ui};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Serialize, Deserialize)]
struct NoteTab {
    id: String,
    title: String,
    content: String,
    updated_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct NotesDiskData {
    active_id: String,
    notes: Vec<NoteTab>,
}

struct NotesStore {
    path: PathBuf,
    active_id: String,
    notes: Vec<NoteTab>,
    next_seq: usize,
    last_saved: Option<String>,
}

impl NotesStore {
    fn storage_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("aladen-hub-rust")
            .join("notes.json")
    }

    fn load() -> Self {
        let path = Self::storage_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut disk) = serde_json::from_str::<NotesDiskData>(&raw) {
                if !disk.notes.is_empty() {
                    if !disk.notes.iter().any(|n| n.id == disk.active_id) {
                        disk.active_id = disk.notes[0].id.clone();
                    }
                    let next_seq = disk.notes.len() + 1;
                    return Self {
                        path,
                        active_id: disk.active_id,
                        notes: disk.notes,
                        next_seq,
                        last_saved: None,
                    };
                }
            }
        }

        let first = NoteTab {
            id: format!("note-{}", chrono::Utc::now().timestamp_millis()),
            title: "Note 1".to_string(),
            content: String::new(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        let active_id = first.id.clone();
        Self {
            path,
            active_id,
            notes: vec![first],
            next_seq: 2,
            last_saved: None,
        }
    }

    fn save(&mut self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let disk = NotesDiskData {
            active_id: self.active_id.clone(),
            notes: self.notes.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&disk) {
            if fs::write(&self.path, json).is_ok() {
                self.last_saved = Some(chrono::Local::now().format("%H:%M:%S").to_string());
            }
        }
    }

    fn active_index(&self) -> usize {
        self.notes
            .iter()
            .position(|n| n.id == self.active_id)
            .unwrap_or(0)
    }

    fn add_note(&mut self) {
        let title = format!("Note {}", self.next_seq);
        self.next_seq += 1;
        let id = format!("note-{}-{}", chrono::Utc::now().timestamp_millis(), self.next_seq);
        self.notes.push(NoteTab {
            id: id.clone(),
            title,
            content: String::new(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        });
        self.active_id = id;
        self.save();
    }

    fn delete_active(&mut self) {
        let idx = self.active_index();
        if self.notes.len() <= 1 {
            if let Some(only) = self.notes.first_mut() {
                only.content.clear();
                only.title = "Note 1".to_string();
                only.updated_at = chrono::Utc::now().to_rfc3339();
            }
        } else {
            self.notes.remove(idx);
            let next_idx = idx.min(self.notes.len() - 1);
            self.active_id = self.notes[next_idx].id.clone();
        }
        self.save();
    }
}

fn notes_store() -> &'static Mutex<NotesStore> {
    static STORE: OnceLock<Mutex<NotesStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(NotesStore::load()))
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

pub struct NotesModule;

impl HubModule for NotesModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "notes",
            name: "Notes",
            description: "Persistent multi-tab scratchpad notes",
            icon: "📝",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let Ok(mut store) = notes_store().lock() else {
            return;
        };

        // Top tab bar with + New and delete
        let mut switch_to: Option<String> = None;
        let mut add_new = false;
        let mut delete_current = false;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for note in &store.notes {
                let is_active = note.id == store.active_id;
                let display_title = if note.title.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    note.title.chars().take(18).collect::<String>()
                };
                if segmented_tab(ui, is_active, &display_title).clicked() {
                    switch_to = Some(note.id.clone());
                }
            }
            if secondary_button(ui, "+ New").clicked() {
                add_new = true;
            }
        });

        if let Some(id) = switch_to {
            if store.active_id != id {
                store.active_id = id;
                store.save();
            }
        }
        if add_new {
            store.add_note();
            state.notify("Created new note");
        }

        ui.add_space(6.0);

        let idx = store.active_index();
        let mut changed = false;

        // Title & action toolbar
        ui.horizontal(|ui| {
            ui.label(RichText::new("Title").size(12.0).color(text_muted()));
            let title_resp = input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut store.notes[idx].title)
                        .frame(false)
                        .desired_width(170.0)
                        .hint_text("Note title..."),
                )
            })
            .inner;
            if title_resp.changed() {
                changed = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let delete_label = if store.notes.len() > 1 { "Delete" } else { "Clear" };
                if danger_button(ui, delete_label).clicked() {
                    delete_current = true;
                }
                if secondary_button(ui, "Copy All").clicked() {
                    state.clipboard.write_text(&store.notes[idx].content);
                    state.notify("Copied note");
                }
                if let Some(ref ts) = store.last_saved {
                    pill_badge(ui, &format!("Saved {ts}"), bg_elevated(), STATUS_SUCCESS);
                }
            });
        });

        if delete_current {
            let had_multiple = store.notes.len() > 1;
            store.delete_active();
            state.notify(if had_multiple {
                "Deleted note tab"
            } else {
                "Cleared note"
            });
        }

        let idx = store.active_index();
        ui.add_space(6.0);

        // Main editor
        surface_card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("notes_editor_scroll")
                .show(ui, |ui| {
                    input_shell(ui, |ui| {
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut store.notes[idx].content)
                                .frame(false)
                                .desired_rows(16)
                                .desired_width(f32::INFINITY)
                                .hint_text("Type your scratchpad notes here... (auto-saved)"),
                        );
                        if resp.changed() {
                            changed = true;
                        }
                    });
                });

            ui.add_space(6.0);
            let content = &store.notes[idx].content;
            let words = count_words(content);
            let chars = content.chars().count();
            let lines = if content.is_empty() {
                0
            } else {
                content.lines().count()
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{words} words  ·  {chars} chars  ·  {lines} lines"))
                        .size(11.5)
                        .color(text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} tab(s)", store.notes.len()))
                            .size(11.0)
                            .color(text_muted()),
                    );
                });
            });
        });

        if changed {
            store.notes[idx].updated_at = chrono::Utc::now().to_rfc3339();
            store.save();
        }

        // Keep HubState.notes_text synced with active tab
        state.notes_text = store.notes[idx].content.clone();
    }
}
