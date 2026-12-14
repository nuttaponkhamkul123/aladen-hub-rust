use super::{AladenHubApp, DockSide};
use crate::model::types::LaunchAction;
use crate::ui_kit::{
    active_accent_bg, active_accent_border, bg_elevated, bg_hover, bg_input, bg_primary,
    border_strong, border_subtle, text_muted, text_primary, STATUS_DANGER, STATUS_SUCCESS,
};
use eframe::egui::{self, Align2, Color32, FontId, Margin, Rect, RichText, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

enum PaletteEntry {
    Module {
        id: &'static str,
        name: &'static str,
        description: &'static str,
        icon: &'static str,
    },
    Action(LaunchAction),
}


impl AladenHubApp {
    pub(super) fn open_command_palette(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode {
            self.toggle_mini_mode(ctx);
        }
        self.state.cmd_palette_open = true;
        self.state.cmd_palette_query.clear();
        self.state.cmd_palette_selected = 0;
        self.state.cmd_palette_just_opened = true;
    }

    fn execute_palette_entry(&mut self, entry: PaletteEntry) {
        match entry {
            PaletteEntry::Module { id, .. } => {
                self.state.active_module_id = id.to_string();
            }
            PaletteEntry::Action(action) => {
                let name = action.name.clone();
                if let Err(e) = self.state.launcher.run(&action) {
                    self.state.notify(&format!("Launch failed: {e}"));
                } else {
                    self.state.notify(&format!("Launched {name}"));
                }
            }
        }
        self.state.cmd_palette_open = false;
        self.state.cmd_palette_query.clear();
        self.state.cmd_palette_selected = 0;
    }

    pub(super) fn render_floating_toast(&mut self, ctx: &egui::Context) {
        let Some((ref msg, expires)) = self.state.toast_message else {
            return;
        };
        let now = Instant::now();
        if now >= expires {
            self.state.toast_message = None;
            return;
        }
        let remaining = (expires - now).as_secs_f32();
        let alpha = (remaining / 0.4_f32).clamp(0.0_f32, 1.0_f32);
        let progress = (remaining / 2.6_f32).clamp(0.0_f32, 1.0_f32);
        let slide_y = (1.0_f32 - alpha) * 8.0_f32;
        let msg_text = msg.clone();
        let is_err = {
            let lower = msg_text.to_lowercase();
            lower.contains("error") || lower.contains("failed")
        };
        let dot_color = if is_err { STATUS_DANGER } else { STATUS_SUCCESS };
        let bottom_offset = if self.state.dock_side == DockSide::Bottom {
            -68.0_f32
        } else {
            -18.0_f32
        };

        let screen = ctx.screen_rect();
        let fg = text_primary();
        let galley = ctx.fonts(|f| {
            f.layout_no_wrap(msg_text.clone(), FontId::proportional(12.0_f32), fg)
        });
        let toast_w = (galley.size().x + 48.0_f32).min((screen.width() - 32.0_f32).max(120.0_f32));
        let toast_h = 32.0_f32;
        let toast_pos = egui::pos2(
            (screen.center().x - toast_w * 0.5_f32).round(),
            (screen.bottom() + bottom_offset - toast_h + slide_y).round(),
        );

        egui::Area::new(egui::Id::new("floating_toast"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(toast_pos)
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                let frame = egui::Frame::none()
                    .fill(bg_elevated())
                    .stroke(Stroke::new(1.0_f32, border_strong()))
                    .rounding(Rounding::same(99.0_f32))
                    .inner_margin(Margin::symmetric(14.0_f32, 7.0_f32))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0_f32, 6.0_f32),
                        blur: 16.0_f32,
                        spread: 0.0_f32,
                        color: Color32::from_black_alpha(150),
                    });
                let resp = frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0_f32;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(8.0_f32), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.5_f32, dot_color);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&msg_text).size(12.0_f32).color(fg),
                            )
                            .truncate(),
                        );
                    });
                });
                let r = resp.response.rect;
                let bar_left = r.left() + 14.0_f32;
                let bar_w = (r.width() - 28.0_f32).max(0.0_f32) * progress;
                if bar_w > 1.0_f32 {
                    ui.painter().line_segment(
                        [
                            egui::pos2(bar_left, r.bottom() - 2.0_f32),
                            egui::pos2(bar_left + bar_w, r.bottom() - 2.0_f32),
                        ],
                        Stroke::new(1.8_f32, dot_color),
                    );
                }
            });
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    pub(super) fn render_command_palette(&mut self, ctx: &egui::Context) {
        if !self.state.cmd_palette_open {
            return;
        }

        let theme = self.state.accent_theme;
        let q = self.state.cmd_palette_query.trim().to_lowercase();

        let mut entries: Vec<PaletteEntry> = Vec::new();
        for m in self.registry.all() {
            let meta = m.meta();
            if q.is_empty()
                || meta.name.to_lowercase().contains(&q)
                || meta.id.to_lowercase().contains(&q)
                || meta.description.to_lowercase().contains(&q)
            {
                entries.push(PaletteEntry::Module {
                    id: meta.id,
                    name: meta.name,
                    description: meta.description,
                    icon: meta.icon,
                });
            }
        }
        for action in self.state.launcher.list_actions(false) {
            if q.is_empty()
                || action.name.to_lowercase().contains(&q)
                || action.subtitle.to_lowercase().contains(&q)
                || action.kind.to_lowercase().contains(&q)
            {
                entries.push(PaletteEntry::Action(action));
            }
        }

        if entries.is_empty() {
            self.state.cmd_palette_selected = 0;
        } else if self.state.cmd_palette_selected >= entries.len() {
            self.state.cmd_palette_selected = entries.len() - 1;
        }

        let mut close_requested = false;
        let mut run_index: Option<usize> = None;

        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                close_requested = true;
            }
            if !entries.is_empty() {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    self.state.cmd_palette_selected =
                        (self.state.cmd_palette_selected + 1) % entries.len();
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    self.state.cmd_palette_selected = if self.state.cmd_palette_selected == 0 {
                        entries.len() - 1
                    } else {
                        self.state.cmd_palette_selected - 1
                    };
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    run_index = Some(self.state.cmd_palette_selected);
                }
            }
        });

        // Dim backdrop
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("cmd_palette_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(150));
                if resp.clicked() {
                    close_requested = true;
                }
            });

        // Floating palette dialog
        let modal_w = (screen.width() - 36.0_f32).clamp(280.0_f32, 500.0_f32);
        egui::Area::new(egui::Id::new("cmd_palette_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0_f32, 68.0_f32))
            .show(ctx, |ui| {
                let frame = egui::Frame::none()
                    .fill(bg_elevated())
                    .stroke(Stroke::new(1.0_f32, border_strong()))
                    .rounding(Rounding::same(12.0_f32))
                    .inner_margin(Margin::same(12.0_f32))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0_f32, 10.0_f32),
                        blur: 24.0_f32,
                        spread: 0.0_f32,
                        color: Color32::from_black_alpha(180),
                    });

                frame.show(ui, |ui| {
                    ui.set_width(modal_w);

                    // Search input row
                    egui::Frame::none()
                        .fill(bg_input())
                        .stroke(Stroke::new(1.0_f32, active_accent_border()))
                        .rounding(Rounding::same(8.0_f32))
                        .inner_margin(Margin::symmetric(10.0_f32, 8.0_f32))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("🔍").size(13.0_f32).color(theme.accent()));
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.state.cmd_palette_query)
                                        .frame(false)
                                        .desired_width(ui.available_width() - 38.0_f32)
                                        .hint_text("Switch module or run launcher action..."),
                                );
                                if self.state.cmd_palette_just_opened {
                                    resp.request_focus();
                                    self.state.cmd_palette_just_opened = false;
                                }
                                if resp.changed() {
                                    self.state.cmd_palette_selected = 0;
                                }
                                ui.label(
                                    RichText::new("ESC")
                                        .size(10.0_f32)
                                        .monospace()
                                        .color(text_muted()),
                                );
                            });
                        });

                    ui.add_space(8.0_f32);

                    egui::ScrollArea::vertical()
                        .max_height(300.0_f32)
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.add_space(16.0_f32);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("No matching modules or launcher actions")
                                            .size(12.5_f32)
                                            .color(text_muted()),
                                    );
                                });
                                ui.add_space(16.0_f32);
                            } else {
                                for (idx, entry) in entries.iter().enumerate() {
                                    let is_sel = idx == self.state.cmd_palette_selected;
                                    let (icon, title, subtitle, tag) = match entry {
                                        PaletteEntry::Module {
                                            icon,
                                            name,
                                            description,
                                            ..
                                        } => (*icon, *name, *description, "Module"),
                                        PaletteEntry::Action(a) => {
                                            ("⚡", a.name.as_str(), a.subtitle.as_str(), a.kind.as_str())
                                        }
                                    };

                                    let row_w = ui.available_width();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 42.0_f32),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        self.state.cmd_palette_selected = idx;
                                    }

                                    let bg = if is_sel {
                                        active_accent_bg()
                                    } else if resp.hovered() {
                                        bg_hover()
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let border = if is_sel {
                                        Stroke::new(1.0_f32, active_accent_border())
                                    } else {
                                        Stroke::NONE
                                    };
                                    ui.painter().rect(rect, Rounding::same(8.0_f32), bg, border);

                                    if is_sel {
                                        let bar = Rect::from_min_size(
                                            rect.left_top() + Vec2::new(2.0_f32, 7.0_f32),
                                            Vec2::new(3.0_f32, rect.height() - 14.0_f32),
                                        );
                                        ui.painter().rect_filled(
                                            bar,
                                            Rounding::same(2.0_f32),
                                            theme.accent(),
                                        );
                                    }

                                    ui.painter().text(
                                        egui::pos2(rect.left() + 14.0_f32, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        icon,
                                        FontId::proportional(15.0_f32),
                                        if is_sel { theme.accent() } else { text_primary() },
                                    );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 40.0_f32, rect.top() + 13.0_f32),
                                        Align2::LEFT_CENTER,
                                        title,
                                        FontId::proportional(13.0_f32),
                                        if is_sel { Color32::WHITE } else { text_primary() },
                                    );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 40.0_f32, rect.bottom() - 11.0_f32),
                                        Align2::LEFT_CENTER,
                                        subtitle,
                                        FontId::proportional(11.0_f32),
                                        text_muted(),
                                    );

                                    // Right-aligned tag pill
                                    let tag_galley = ui.painter().layout_no_wrap(
                                        tag.to_string(),
                                        FontId::monospace(10.0_f32),
                                        if is_sel { theme.hover() } else { text_muted() },
                                    );
                                    let tag_w = tag_galley.size().x + 12.0_f32;
                                    let tag_rect = Rect::from_min_size(
                                        egui::pos2(
                                            rect.right() - tag_w - 8.0_f32,
                                            rect.center().y - 9.0_f32,
                                        ),
                                        Vec2::new(tag_w, 18.0_f32),
                                    );
                                    ui.painter().rect_filled(
                                        tag_rect,
                                        Rounding::same(99.0_f32),
                                        if is_sel { bg_primary() } else { bg_input() },
                                    );
                                    ui.painter().galley(
                                        egui::pos2(
                                            tag_rect.center().x - tag_galley.size().x * 0.5_f32,
                                            tag_rect.center().y - tag_galley.size().y * 0.5_f32,
                                        ),
                                        tag_galley,
                                        if is_sel { theme.hover() } else { text_muted() },
                                    );

                                    if resp.clicked() {
                                        run_index = Some(idx);
                                    }
                                    ui.add_space(2.0_f32);
                                }
                            }
                        });

                    ui.add_space(6.0_f32);
                    let footer_rect = ui.available_rect_before_wrap();
                    ui.painter().hline(
                        footer_rect.left()..=footer_rect.right(),
                        footer_rect.top(),
                        Stroke::new(1.0_f32, border_subtle()),
                    );
                    ui.add_space(6.0_f32);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("↑↓ Navigate   ·   ↵ Open / Run   ·   Esc Close")
                                .size(11.0_f32)
                                .color(text_muted()),
                        );
                    });
                });
            });

        if let Some(idx) = run_index {
            if idx < entries.len() {
                let selected = entries.swap_remove(idx);
                self.execute_palette_entry(selected);
            }
        } else if close_requested {
            self.state.cmd_palette_open = false;
        }
    }

}