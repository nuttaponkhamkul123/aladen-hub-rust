use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, secondary_button};
use crate::ui_kit::{
    bg_elevated, bg_hover, bg_surface, border_subtle, current_accent_theme, input_shell,
    pill_badge, surface_card, text_muted, text_primary, STATUS_SUCCESS,
};
use egui::{Color32, Context, Margin, RichText, Rounding, Stroke, Ui};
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
    drawer_open: bool,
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
                        drawer_open: true,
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
            drawer_open: true,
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

        let mut switch_to: Option<String> = None;
        let mut add_new = false;
        let mut delete_current = false;
        let mut changed = false;

        let avail_h = ui.available_height().clamp(260.0_f32, 720.0_f32);
        let total_w = ui.available_width();
        let drawer_w = 160.0_f32;
        let gap = 8.0_f32;
        let right_w = if store.drawer_open {
            (total_w - drawer_w - gap).max(200.0_f32)
        } else {
            total_w
        };
        let theme = current_accent_theme();

        ui.horizontal_top(|ui| {
            if store.drawer_open {
                ui.allocate_ui_with_layout(
                    egui::vec2(drawer_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                    egui::Frame::none()
                        .fill(bg_surface())
                        .stroke(Stroke::new(1.0_f32, border_subtle()))
                        .rounding(Rounding::same(10.0_f32))
                        .inner_margin(Margin::same(8.0_f32))
                        .show(ui, |ui| {
                            ui.set_width((drawer_w - 18.0_f32).max(110.0_f32));
                            ui.set_min_height((avail_h - 18.0_f32).max(200.0_f32));
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Notes ({})", store.notes.len()))
                                        .size(12.0_f32)
                                        .strong()
                                        .color(text_primary()),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if secondary_button(ui, "+ New").clicked() {
                                        add_new = true;
                                    }
                                });
                            });
                            ui.add_space(6.0_f32);

                            egui::ScrollArea::vertical()
                                .id_salt("notes_drawer_scroll")
                                .max_height((avail_h - 56.0_f32).max(160.0_f32))
                                .show(ui, |ui| {
                                    let inner_w = (drawer_w - 22.0_f32).max(100.0_f32);
                                    ui.set_width(inner_w);
                                    for note in &store.notes {
                                        let is_active = note.id == store.active_id;
                                        let display_title = if note.title.trim().is_empty() {
                                            "Untitled".to_string()
                                        } else {
                                            note.title.chars().take(18).collect::<String>()
                                        };
                                        let preview = note
                                            .content
                                            .lines()
                                            .find(|l| !l.trim().is_empty())
                                            .map(|l| l.trim().chars().take(20).collect::<String>())
                                            .unwrap_or_else(|| "Empty note".to_string());

                                        let item_frame = egui::Frame::none()
                                            .fill(if is_active { theme.bg() } else { Color32::TRANSPARENT })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if is_active { theme.border_soft() } else { Color32::TRANSPARENT },
                                            ))
                                            .rounding(Rounding::same(7.0_f32))
                                            .inner_margin(Margin::symmetric(8.0_f32, 6.0_f32));

                                        let resp = item_frame
                                            .show(ui, |ui| {
                                                ui.set_width((inner_w - 18.0_f32).max(80.0_f32));
                                                ui.label(
                                                    RichText::new(display_title)
                                                        .size(12.0_f32)
                                                        .strong()
                                                        .color(if is_active { theme.accent() } else { text_primary() }),
                                                );
                                                ui.label(
                                                    RichText::new(preview)
                                                        .size(10.5_f32)
                                                        .color(text_muted()),
                                                );
                                            })
                                            .response
                                            .interact(egui::Sense::click());

                                        if resp.hovered() && !is_active {
                                            ui.painter().rect_stroke(
                                                resp.rect,
                                                Rounding::same(7.0_f32),
                                                Stroke::new(1.0_f32, bg_hover()),
                                            );
                                        }
                                        if resp.clicked() {
                                            switch_to = Some(note.id.clone());
                                        }
                                        ui.add_space(4.0_f32);
                                    }
                                });
                        });
                    },
                );
                ui.add_space(gap);
            }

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

            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                ui.set_width(right_w);
                let idx = store.active_index();

                // Title & action toolbar
                ui.horizontal(|ui| {
                    let toggle_lbl = if store.drawer_open { "◧" } else { "☰ Notes" };
                    let toggle_tip = if store.drawer_open {
                        "Hide notes drawer"
                    } else {
                        "Show notes drawer"
                    };
                    if secondary_button(ui, toggle_lbl).on_hover_text(toggle_tip).clicked() {
                        store.drawer_open = !store.drawer_open;
                    }
                    let title_w = (right_w - 190.0_f32).clamp(80.0_f32, 220.0_f32);
                    let title_resp = input_shell(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut store.notes[idx].title)
                                .frame(false)
                                .desired_width(title_w)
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
                        if secondary_button(ui, "Copy").clicked() {
                            state.clipboard.write_text(&store.notes[idx].content);
                            state.notify("Copied note");
                        }
                    });
                });

                if delete_current {
                    let had_multiple = store.notes.len() > 1;
                    store.delete_active();
                    state.notify(if had_multiple {
                        "Deleted note"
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
                        .max_height((avail_h - 108.0_f32).max(120.0_f32))
                        .show(ui, |ui| {
                            input_shell(ui, |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::multiline(&mut store.notes[idx].content)
                                        .frame(false)
                                        .desired_rows(14)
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
                            if let Some(ref ts) = store.last_saved {
                                pill_badge(ui, &format!("Saved {ts}"), bg_elevated(), STATUS_SUCCESS);
                            }
                            ui.label(
                                RichText::new(format!("{} note(s)", store.notes.len()))
                                    .size(11.0)
                                    .color(text_muted()),
                            );
                        });
                    });
                });
                },
            );
        });

        let idx = store.active_index();
        if changed {
            store.notes[idx].updated_at = chrono::Utc::now().to_rfc3339();
            store.save();
        }

        // Keep HubState.notes_text synced with active tab
        state.notes_text = store.notes[idx].content.clone();
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let words = count_words(&state.notes_text);
        ui.label(
            RichText::new(format!("{words}w"))
                .size(9.5_f32)
                .monospace()
                .color(text_muted()),
        );
    }
}
