use super::{color_with_opacity, AladenHubApp, DockSide, ModuleConfig};
use crate::icons;
use crate::module_api::ModuleBadge;
use crate::ui_kit::{
    active_accent, active_accent_bg, active_accent_border, badge_colors, bg_chrome, bg_hover,
    border_subtle, text_muted, text_primary, AccentTheme, STATUS_DANGER, STATUS_DANGER_BG,
};
use eframe::egui::{self, Color32, Rect, RichText, Rounding, Stroke, Vec2};

pub(super) fn header_icon_pill(
    ui: &mut egui::Ui,
    icon_id: &str,
    tooltip: &str,
    active: bool,
    danger: bool,
    _theme: AccentTheme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0_f32, 26.0_f32), egui::Sense::click());
    let bg = if active {
        active_accent_bg()
    } else if resp.hovered() {
        if danger {
            STATUS_DANGER_BG
        } else {
            bg_hover()
        }
    } else {
        Color32::TRANSPARENT
    };
    let border = if active {
        Stroke::new(1.0_f32, active_accent_border())
    } else if resp.hovered() {
        Stroke::new(1.0_f32, if danger { STATUS_DANGER } else { border_subtle() })
    } else {
        Stroke::NONE
    };
    let fg = if active {
        active_accent()
    } else if resp.hovered() {
        if danger {
            STATUS_DANGER
        } else {
            text_primary()
        }
    } else {
        text_muted()
    };

    ui.painter().rect(rect, Rounding::same(6.0_f32), bg, border);
    icons::draw_icon(ui.painter(), rect.center(), icon_id, 13.5_f32, fg);
    resp.on_hover_text(tooltip)
}

pub(super) fn paint_edge_fade_indicators(
    ui: &egui::Ui,
    inner_rect: Rect,
    content_h: f32,
    offset_y: f32,
    bg_color: Color32,
) {
    let view_h = inner_rect.height();
    if content_h <= view_h + 2.0_f32 || view_h < 32.0_f32 {
        return;
    }

    let fade_h = 22.0_f32;
    let steps = 8;
    let step_h = fade_h / steps as f32;
    let painter = ui.painter();

    // Top fade + subtle chevron when scrolled down
    if offset_y > 2.0_f32 {
        for s in 0..steps {
            let t = 1.0_f32 - (s as f32 / steps as f32);
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(inner_rect.left(), inner_rect.top() + s as f32 * step_h),
                Vec2::new(inner_rect.width(), step_h + 0.5_f32),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.center().x;
        let cy = inner_rect.top() + 7.0_f32;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 4.0_f32, cy + 2.0_f32), egui::pos2(cx, cy - 2.0_f32)], st);
        painter.line_segment([egui::pos2(cx, cy - 2.0_f32), egui::pos2(cx + 4.0_f32, cy + 2.0_f32)], st);
    }

    // Bottom fade + subtle chevron when more icons exist below
    if offset_y + view_h < content_h - 2.0_f32 {
        for s in 0..steps {
            let t = (s as f32 + 1.0_f32) / steps as f32;
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(
                    inner_rect.left(),
                    inner_rect.bottom() - fade_h + s as f32 * step_h,
                ),
                Vec2::new(inner_rect.width(), step_h + 0.5_f32),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.center().x;
        let cy = inner_rect.bottom() - 7.0_f32;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 4.0_f32, cy - 2.0_f32), egui::pos2(cx, cy + 2.0_f32)], st);
        painter.line_segment([egui::pos2(cx, cy + 2.0_f32), egui::pos2(cx + 4.0_f32, cy - 2.0_f32)], st);
    }
}

pub(super) fn paint_horizontal_edge_fade_indicators(
    ui: &egui::Ui,
    inner_rect: Rect,
    content_w: f32,
    offset_x: f32,
    bg_color: Color32,
) {
    let view_w = inner_rect.width();
    if content_w <= view_w + 2.0_f32 || view_w < 32.0_f32 {
        return;
    }

    let fade_w = 22.0_f32;
    let steps = 8;
    let step_w = fade_w / steps as f32;
    let painter = ui.painter();

    // Left fade + subtle chevron when scrolled right
    if offset_x > 2.0_f32 {
        for s in 0..steps {
            let t = 1.0_f32 - (s as f32 / steps as f32);
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(inner_rect.left() + s as f32 * step_w, inner_rect.top()),
                Vec2::new(step_w + 0.5_f32, inner_rect.height()),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.left() + 7.0_f32;
        let cy = inner_rect.center().y;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx + 2.0_f32, cy - 4.0_f32), egui::pos2(cx - 2.0_f32, cy)], st);
        painter.line_segment([egui::pos2(cx - 2.0_f32, cy), egui::pos2(cx + 2.0_f32, cy + 4.0_f32)], st);
    }

    // Right fade + subtle chevron when more icons exist to the right
    if offset_x + view_w < content_w - 2.0_f32 {
        for s in 0..steps {
            let t = (s as f32 + 1.0_f32) / steps as f32;
            let alpha = (t * t * 235.0_f32) as u8;
            let strip = Rect::from_min_size(
                egui::pos2(
                    inner_rect.right() - fade_w + s as f32 * step_w,
                    inner_rect.top(),
                ),
                Vec2::new(step_w + 0.5_f32, inner_rect.height()),
            );
            painter.rect_filled(
                strip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), alpha),
            );
        }
        let cx = inner_rect.right() - 7.0_f32;
        let cy = inner_rect.center().y;
        let st = Stroke::new(1.4_f32, text_muted());
        painter.line_segment([egui::pos2(cx - 2.0_f32, cy - 4.0_f32), egui::pos2(cx + 2.0_f32, cy)], st);
        painter.line_segment([egui::pos2(cx + 2.0_f32, cy), egui::pos2(cx - 2.0_f32, cy + 4.0_f32)], st);
    }
}

pub(super) fn dock_icon_button(
    ui: &mut egui::Ui,
    module_id: &str,
    label: &str,
    badge: Option<&ModuleBadge>,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0_f32, 38.0_f32), egui::Sense::click());

    let accent = active_accent();
    let bg = if selected {
        active_accent_bg()
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::TRANSPARENT
    };
    let border = if selected {
        Stroke::new(1.1_f32, active_accent_border())
    } else {
        Stroke::NONE
    };
    let fg = if selected {
        accent
    } else if resp.hovered() {
        text_primary()
    } else {
        text_muted()
    };

    if selected {
        ui.painter().rect_filled(
            rect.expand(2.0_f32),
            Rounding::same(11.0_f32),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 20),
        );
    }
    ui.painter().rect(rect, Rounding::same(9.0_f32), bg, border);
    icons::draw_icon(ui.painter(), rect.center(), module_id, 16.0_f32, fg);

    if let Some(b) = badge {
        let (_, dot_fg) = badge_colors(b.tone);
        let dot_pos = egui::pos2(rect.right() - 7.0_f32, rect.top() + 7.0_f32);
        let pulse = (0.5 + 0.5 * (ui.ctx().input(|i| i.time) * 3.5).sin()) as f32;
        ui.painter().circle_filled(
            dot_pos,
            4.2_f32 + 1.4_f32 * pulse,
            Color32::from_rgba_unmultiplied(dot_fg.r(), dot_fg.g(), dot_fg.b(), (65.0_f32 * (1.0_f32 - pulse * 0.5_f32)) as u8),
        );
        ui.painter().circle_filled(dot_pos, 2.8_f32, dot_fg);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }

    let tip = match badge {
        Some(b) => format!("{label} ({})", b.text),
        None => label.to_string(),
    };
    resp.on_hover_text(tip)
}


impl AladenHubApp {
    pub(super) fn render_dock_contents(&mut self, ui: &mut egui::Ui) {
        let max_rect = ui.max_rect();
        let bg_chrome = color_with_opacity(bg_chrome(), self.state.window_opacity);
        let mut entries: Vec<_> = self
            .state
            .module_order
            .iter()
            .filter_map(|id| {
                let m = self.registry.get(id)?;
                let meta = m.meta();
                if meta.id == "settings" {
                    return None;
                }
                let cfg = self
                    .state
                    .module_configs
                    .get(meta.id)
                    .cloned()
                    .unwrap_or_else(|| ModuleConfig::default_for(meta.default_pinned));
                if cfg.enabled && cfg.pinned {
                    Some((meta, m.badge(&self.state), cfg.group))
                } else {
                    None
                }
            })
            .collect();

        if self.state.dock_grouped {
            let mut group_order: Vec<String> = Vec::new();
            for (_, _, g) in &entries {
                if !g.is_empty() && !group_order.iter().any(|x| x == g) {
                    group_order.push(g.clone());
                }
            }
            if !group_order.is_empty() {
                let mut clustered = Vec::with_capacity(entries.len());
                for gname in &group_order {
                    for item in entries.iter().filter(|(_, _, g)| g == gname) {
                        clustered.push(item.clone());
                    }
                }
                for item in entries.into_iter().filter(|(_, _, g)| g.is_empty()) {
                    clustered.push(item);
                }
                entries = clustered;
            }
        }

        if self.state.dock_side.is_horizontal() {
            let divider_y = match self.state.dock_side {
                DockSide::Top => max_rect.bottom() + 6.0_f32,
                DockSide::Bottom => max_rect.top() - 6.0_f32,
                _ => max_rect.bottom(),
            };
            ui.painter().hline(
                (max_rect.left() - 10.0_f32)..=(max_rect.right() + 10.0_f32),
                divider_y,
                Stroke::new(1.0_f32, border_subtle()),
            );
            let show_dividers = self.state.dock_grouped;
            let scroll_out = egui::ScrollArea::horizontal()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let mut prev_group: Option<String> = None;
                        for (meta, badge, grp) in entries {
                            if show_dividers {
                                let changed = prev_group.as_deref() != Some(grp.as_str());
                                if changed {
                                    if prev_group.is_some() {
                                        let (sep_r, _) = ui.allocate_exact_size(
                                            Vec2::new(7.0_f32, 22.0_f32),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().vline(
                                            sep_r.center().x,
                                            sep_r.top()..=sep_r.bottom(),
                                            Stroke::new(1.0_f32, border_subtle()),
                                        );
                                    }
                                    if !grp.is_empty() {
                                        ui.label(
                                            RichText::new(grp.to_uppercase())
                                                .size(9.0_f32)
                                                .strong()
                                                .color(text_muted()),
                                        );
                                    }
                                    prev_group = Some(grp.clone());
                                }
                            }
                            let tip_name = if grp.is_empty() {
                                meta.name.to_string()
                            } else {
                                format!("[{grp}] {}", meta.name)
                            };
                            let selected = self.state.active_module_id == meta.id;
                            if dock_icon_button(ui, meta.id, &tip_name, badge.as_ref(), selected)
                                .clicked()
                            {
                                self.state.active_module_id = meta.id.to_string();
                            }
                            ui.add_space(4.0_f32);
                        }
                    });
                });
            paint_horizontal_edge_fade_indicators(
                ui,
                scroll_out.inner_rect,
                scroll_out.content_size.x,
                scroll_out.state.offset.x,
                bg_chrome,
            );
        } else {
            let divider_x = match self.state.dock_side {
                DockSide::Right => max_rect.left() - 8.0_f32,
                DockSide::Left => max_rect.right() + 8.0_f32,
                _ => max_rect.left(),
            };
            ui.painter().vline(
                divider_x,
                (max_rect.top() - 10.0_f32)..=(max_rect.bottom() + 10.0_f32),
                Stroke::new(1.0_f32, border_subtle()),
            );
            let show_dividers = self.state.dock_grouped;
            let scroll_out = egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let mut prev_group: Option<String> = None;
                        for (meta, badge, grp) in entries {
                            if show_dividers {
                                let changed = prev_group.as_deref() != Some(grp.as_str());
                                if changed {
                                    if prev_group.is_some() {
                                        let (sep_r, _) = ui.allocate_exact_size(
                                            Vec2::new(26.0_f32, 6.0_f32),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().hline(
                                            sep_r.left()..=sep_r.right(),
                                            sep_r.center().y,
                                            Stroke::new(1.0_f32, border_subtle()),
                                        );
                                    }
                                    let lbl = if grp.is_empty() {
                                        if prev_group.is_some() { "OTHER" } else { "" }
                                    } else {
                                        &grp.to_uppercase()
                                    };
                                    if !lbl.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(lbl)
                                                    .size(8.5_f32)
                                                    .strong()
                                                    .color(text_muted()),
                                            )
                                            .truncate(),
                                        );
                                    }
                                    prev_group = Some(grp.clone());
                                }
                            }
                            let tip_name = if grp.is_empty() {
                                meta.name.to_string()
                            } else {
                                format!("[{grp}] {}", meta.name)
                            };
                            let selected = self.state.active_module_id == meta.id;
                            if dock_icon_button(ui, meta.id, &tip_name, badge.as_ref(), selected)
                                .clicked()
                            {
                                self.state.active_module_id = meta.id.to_string();
                            }
                            ui.add_space(4.0_f32);
                        }
                    });
                });
            paint_edge_fade_indicators(
                ui,
                scroll_out.inner_rect,
                scroll_out.content_size.y,
                scroll_out.state.offset.y,
                bg_chrome,
            );
        }
    }
}

