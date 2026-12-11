use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{
    bg_elevated, code_block_frame, input_shell, pill_badge, segmented_tab, surface_card,
    text_muted, text_primary, STATUS_DANGER, STATUS_SUCCESS, STATUS_WARNING,
};
use egui::{Color32, Context, RichText, Ui};
use std::time::Duration;

pub struct ApiTesterModule;

impl HubModule for ApiTesterModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "api-tester",
            name: "API Tester",
            description: "Quick HTTP GET/POST/PUT/DELETE client with JSON formatting",
            icon: "🌐",
            category: ModuleCategory::Tools,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        if let Some(res) = state.api_tester.take_result() {
            match res {
                Ok(r) => {
                    state.api_last_status = Some((r.status, r.elapsed_ms));
                    state.api_response_body = r.body;
                }
                Err(e) => {
                    state.api_last_status = None;
                    state.api_response_body = format!("Request error: {e}");
                }
            }
        }

        let busy = state.api_tester.is_busy();
        if busy {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        ui.horizontal(|ui| {
            for m in ["GET", "POST", "PUT", "DELETE", "PATCH"] {
                if segmented_tab(ui, state.api_method == m, m).clicked() {
                    state.api_method = m.to_string();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_action(ui, if busy { "Sending..." } else { "Send ↗" }, !busy).clicked()
                {
                    state.api_tester.send_async(
                        &state.api_method,
                        &state.api_url,
                        &state.api_headers,
                        &state.api_body,
                    );
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            });
        });

        ui.add_space(6.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.api_url)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text("https://httpbin.org/get"),
            );
        });

        ui.add_space(6.0);
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() * 0.45).max(160.0));
                    ui.label(RichText::new("Headers (Key: Value)").size(11.5).color(text_muted()));
                    input_shell(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.api_headers)
                                .frame(false)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("Authorization: Bearer ..."),
                        );
                    });
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new("JSON Body").size(11.5).color(text_muted()));
                    input_shell(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.api_body)
                                .frame(false)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("{\"hello\": \"world\"}"),
                        );
                    });
                });
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Response").size(12.5).strong().color(text_primary()));
            if let Some((code, ms)) = state.api_last_status {
                let col = if code < 300 {
                    STATUS_SUCCESS
                } else if code < 400 {
                    STATUS_WARNING
                } else {
                    STATUS_DANGER
                };
                pill_badge(ui, &format!("{code} · {ms} ms"), bg_elevated(), col);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !state.api_response_body.is_empty() && secondary_button(ui, "Copy").clicked() {
                    state.clipboard.write_text(&state.api_response_body);
                    state.notify("Copied HTTP response");
                }
            });
        });

        ui.add_space(4.0);
        code_block_frame(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("api_resp_scroll")
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(if state.api_response_body.is_empty() {
                                "Response body will appear here..."
                            } else {
                                &state.api_response_body
                            })
                            .size(11.5)
                            .monospace()
                            .color(Color32::from_rgb(203, 213, 225)),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                });
        });
    }
}
