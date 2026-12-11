pub mod agent_hud;
pub mod ai_ask;
pub mod api_tester;
pub mod bluetooth;
pub mod calculator;
pub mod clipboard;
pub mod colorpicker;
pub mod dev_scratch;
pub mod diff_regex;
pub mod file_drop;
pub mod launcher;
pub mod media;
pub mod monitor;
pub mod notes;
pub mod ocr;
pub mod ports;
pub mod quick_actions;
pub mod registry;
pub mod settings;
pub mod snippets;
pub mod tasks;
pub mod timer;

use crate::ui_kit::{active_accent, bg_surface, border_subtle, text_muted};
use egui::{Color32, RichText, Rounding, Stroke, Ui};

pub fn primary_action(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| crate::ui_kit::primary_button(ui, label)).inner
}

pub fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).color(text_muted()))
        .fill(bg_surface())
        .stroke(Stroke::new(1.0_f32, border_subtle()))
        .rounding(Rounding::same(8.0_f32));
    ui.add(btn)
}

pub fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(11.5)
            .color(Color32::from_rgb(248, 113, 113)),
    )
    .fill(Color32::from_rgba_unmultiplied(248, 113, 113, 24))
    .stroke(Stroke::new(
        1.0_f32,
        Color32::from_rgba_unmultiplied(248, 113, 113, 85),
    ))
    .rounding(Rounding::same(7.0_f32));
    ui.add(btn)
}

#[allow(dead_code)]
pub fn accent_color() -> Color32 {
    active_accent()
}
