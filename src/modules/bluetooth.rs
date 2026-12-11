use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{
    highlighted_card, pill_badge, segmented_tab, bg_elevated, STATUS_DANGER,
    STATUS_SUCCESS, text_muted,
};
use egui::{Context, RichText, Ui};

pub struct BluetoothModule;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BluetoothTab {
    All,
    Connected,
    Paired,
}

impl HubModule for BluetoothModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "bluetooth",
            name: "Bluetooth",
            description: "Manage paired Bluetooth devices and toggle radio",
            icon: "ᛒ",
            category: ModuleCategory::System,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let mut force_refresh = false;
        let snap = state.bluetooth.get_state(false);
        let connected_cnt = snap.devices.iter().filter(|d| d.connected).count();

        ui.horizontal(|ui| {
            ui.label(RichText::new("Bluetooth Devices").size(14.0).strong());
            if let Some(on) = snap.radio_enabled {
                pill_badge(
                    ui,
                    if on { "Radio On" } else { "Radio Off" },
                    bg_elevated(),
                    if on { STATUS_SUCCESS } else { text_muted() },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "↻ Refresh").clicked() {
                    force_refresh = true;
                }
                if secondary_button(ui, "Pair / Manage ↗").clicked() {
                    state.bluetooth.open_settings();
                }
                if let Some(on) = snap.radio_enabled {
                    let lbl = if on { "Turn Off" } else { "Turn On" };
                    if primary_action(ui, lbl, true).clicked() {
                        match state.bluetooth.set_radio(!on) {
                            Ok(_) => {
                                state.notify("Toggled Bluetooth radio");
                                force_refresh = true;
                            }
                            Err(e) => state.notify(&format!("Bluetooth error: {e}")),
                        }
                    }
                }
            });
        });

        let snap = if force_refresh {
            state.bluetooth.get_state(true)
        } else {
            snap
        };

        ui.add_space(6.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 30.0_f32),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0_f32;
                let tabs = [
                    (BluetoothTab::All, format!("All ({})", snap.devices.len())),
                    (BluetoothTab::Connected, format!("Connected ({connected_cnt})")),
                    (
                        BluetoothTab::Paired,
                        format!("Paired ({})", snap.devices.len().saturating_sub(connected_cnt)),
                    ),
                ];
                for (tab, label) in tabs {
                    ui.allocate_ui_with_layout(
                        egui::vec2(0.0_f32, 28.0_f32),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.style_mut().spacing.button_padding = egui::vec2(10.0_f32, 6.0_f32);
                            if segmented_tab(ui, state.bluetooth_tab == tab, &label).clicked() {
                                state.bluetooth_tab = tab;
                            }
                        },
                    );
                }

                let filter_w = ui.available_width().max(130.0_f32);
                ui.allocate_ui_with_layout(
                    egui::vec2(filter_w, 28.0_f32),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::none()
                            .fill(crate::ui_kit::bg_input())
                            .stroke(egui::Stroke::new(1.0_f32, crate::ui_kit::border_subtle()))
                            .rounding(egui::Rounding::same(7.0_f32))
                            .inner_margin(egui::Margin::symmetric(10.0_f32, 5.0_f32))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.bluetooth_filter)
                                        .frame(false)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("Filter Bluetooth devices..."),
                                );
                            });
                    },
                );
            },
        );

        if let Some(err) = &snap.error {
            ui.add_space(4.0);
            ui.label(RichText::new(err).size(11.5).color(STATUS_DANGER));
        }

        ui.add_space(8.0);
        let q = state.bluetooth_filter.trim().to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for dev in snap.devices.into_iter().filter(|d| {
                let tab_ok = match state.bluetooth_tab {
                    BluetoothTab::All => true,
                    BluetoothTab::Connected => d.connected,
                    BluetoothTab::Paired => !d.connected,
                };
                tab_ok && (q.is_empty() || d.name.to_lowercase().contains(&q))
            }) {
                highlighted_card(ui, dev.connected, |ui| {
                    ui.horizontal(|ui| {
                        let icon = match dev.category.as_str() {
                            "audio" => "🎧",
                            "input" => "🖱",
                            "phone" => "📱",
                            _ => "ᛒ",
                        };
                        ui.label(RichText::new(format!("{icon}  {}", dev.name)).strong());
                        pill_badge(
                            ui,
                            if dev.connected { "Connected" } else { "Paired" },
                            bg_elevated(),
                            if dev.connected { STATUS_SUCCESS } else { text_muted() },
                        );
                        if let Some(b) = dev.battery_percent {
                            ui.label(RichText::new(format!("🔋 {b}%")).size(11.0).color(text_muted()));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, if dev.connected { "Manage" } else { "Connect" }).clicked() {
                                state.bluetooth.open_settings();
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }
}
