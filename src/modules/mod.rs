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
pub mod quick_send;
pub mod registry;
pub mod settings;
pub mod snippets;
pub mod tasks;
pub mod timer;

use crate::ui_kit::{active_accent, bg_elevated, border_strong, text_secondary};
use egui::{Color32, RichText, Rounding, Stroke, Ui, Vec2};

pub fn primary_action(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| crate::ui_kit::primary_button(ui, label)).inner
}

pub fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(11.5_f32).color(text_secondary()))
        .fill(bg_elevated())
        .stroke(Stroke::new(1.0_f32, border_strong()))
        .rounding(Rounding::same(8.0_f32))
        .min_size(Vec2::new(0.0_f32, 25.0_f32));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(11.5_f32)
            .strong()
            .color(Color32::from_rgb(248, 113, 113)),
    )
    .fill(Color32::from_rgba_unmultiplied(248, 113, 113, 28))
    .stroke(Stroke::new(
        1.0_f32,
        Color32::from_rgba_unmultiplied(248, 113, 113, 105),
    ))
    .rounding(Rounding::same(8.0_f32))
    .min_size(Vec2::new(0.0_f32, 25.0_f32));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(dead_code)]
pub fn accent_color() -> Color32 {
    active_accent()
}
