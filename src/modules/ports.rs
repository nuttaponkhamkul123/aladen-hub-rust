use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, secondary_button};
use crate::ui_kit::{input_shell, pill_badge, surface_card, active_accent, bg_elevated, text_muted};
use egui::{Context, RichText, Ui};

pub struct PortsModule;

impl HubModule for PortsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "ports",
            name: "Ports",
            description: "Inspect listening TCP ports and kill processes",
            icon: "🔌",
            category: ModuleCategory::System,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let mut force = false;
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 95.0_f32).max(160.0_f32);
            ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ports_filter)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Filter port or process..."),
                    );
                });
            });
            if secondary_button(ui, "↻ Refresh").clicked() {
                force = true;
            }
        });
        ui.add_space(8.0);

        let ports = state.ports.list(force);
        let q = state.ports_filter.trim().to_lowercase();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in ports.into_iter().filter(|item| {
                q.is_empty()
                    || item.port.to_string().contains(&q)
                    || item.process_name.to_lowercase().contains(&q)
            }) {
                surface_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        pill_badge(ui, &format!(":{}", p.port), bg_elevated(), active_accent());
                        ui.label(RichText::new(&p.process_name).strong());
                        ui.label(
                            RichText::new(format!("PID {} · {}", p.pid, p.address))
                                .size(11.5)
                                .color(text_muted()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "Kill").clicked() {
                                match state.ports.kill_pid(p.pid) {
                                    Ok(_) => state.notify(&format!("Killed PID {}", p.pid)),
                                    Err(e) => state.notify(&format!("Kill failed: {e}")),
                                }
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        });
    }
}
