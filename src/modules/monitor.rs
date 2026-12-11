use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::secondary_button;
use crate::ui_kit::{
    colored_progress, pill_badge, surface_card, bg_elevated, STATUS_SUCCESS, text_muted,
    text_primary, text_secondary,
};
use egui::{Color32, Context, RichText, Ui};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const LIMIT_1M: u64 = 1_000_000;
const LIMIT_2M: u64 = 2_000_000;

struct MonitorUiState {
    tokens_used_override: Option<u64>,
    token_limit_override: Option<u64>,
    last_raw_tokens: u64,
}

impl Default for MonitorUiState {
    fn default() -> Self {
        Self {
            tokens_used_override: None,
            token_limit_override: None,
            last_raw_tokens: 0,
        }
    }
}

fn monitor_ui_state() -> &'static Mutex<MonitorUiState> {
    static STATE: OnceLock<Mutex<MonitorUiState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(MonitorUiState::default()))
}

fn format_tokens(val: u64) -> String {
    if val >= 1_000_000 {
        format!("{:.2}M", val as f64 / 1_000_000.0)
    } else if val >= 1_000 {
        format!("{:.1}k", val as f64 / 1_000.0)
    } else {
        format_with_commas(val)
    }
}

fn format_with_commas(val: u64) -> String {
    let s = val.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub struct MonitorModule;

impl HubModule for MonitorModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "monitor",
            name: "Monitor",
            description: "Live CPU, memory, GPU, uptime, and Antigravity token telemetry",
            icon: "📈",
            category: ModuleCategory::System,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        ctx.request_repaint_after(Duration::from_secs(2));

        let mut force = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Hardware & System Telemetry")
                    .size(13.5)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "↻ Refresh").clicked() {
                    force = true;
                }
            });
        });

        let stats = state.monitor.get_stats(force);
        let agy = state.monitor.get_antigravity_tokens(force);
        ui.add_space(8.0);

        // Row 1: CPU & Memory
        ui.columns(2, |cols| {
            surface_card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CPU").size(12.0).color(text_secondary()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.1}%", stats.cpu_usage))
                                .strong()
                                .monospace()
                                .size(14.5),
                        );
                    });
                });
                ui.add_space(6.0);
                colored_progress(ui, stats.cpu_usage);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&stats.cpu_model).size(11.0).color(text_muted()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}c", stats.cpu_cores))
                                .size(11.0)
                                .monospace()
                                .color(text_muted()),
                        );
                    });
                });
            });

            surface_card(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Memory").size(12.0).color(text_secondary()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.1}%", stats.memory_usage_pct))
                                .strong()
                                .monospace()
                                .size(14.5),
                        );
                    });
                });
                ui.add_space(6.0);
                colored_progress(ui, stats.memory_usage_pct);
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{:.1} / {:.1} GB",
                        stats.used_memory_gb, stats.total_memory_gb
                    ))
                    .size(11.0)
                    .monospace()
                    .color(text_muted()),
                );
            });
        });

        ui.add_space(8.0);

        // Row 2: GPU & Uptime
        ui.columns(2, |cols| {
            surface_card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("GPU").size(12.0).color(text_secondary()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let gpu_text = match stats.gpu_usage {
                            Some(u) => format!("{:.0}%", u),
                            None => "--%".to_string(),
                        };
                        ui.label(RichText::new(gpu_text).strong().monospace().size(14.5));
                    });
                });
                ui.add_space(6.0);
                colored_progress(ui, stats.gpu_usage.unwrap_or(0.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let model = stats
                        .gpu_model
                        .as_deref()
                        .unwrap_or("No GPU telemetry");
                    ui.label(RichText::new(model).size(11.0).color(text_muted()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let (Some(used), Some(total)) =
                            (stats.gpu_memory_used_gb, stats.gpu_memory_total_gb)
                        {
                            if total > 0.0 {
                                ui.label(
                                    RichText::new(format!("{used:.1}/{total:.1}G"))
                                        .size(11.0)
                                        .monospace()
                                        .color(text_muted()),
                                );
                            }
                        }
                    });
                });
            });

            surface_card(&mut cols[1], |ui| {
                let hrs = stats.uptime_secs / 3600;
                let mins = (stats.uptime_secs % 3600) / 60;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Uptime").size(12.0).color(text_secondary()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{hrs}h {mins}m"))
                                .strong()
                                .monospace()
                                .size(14.5),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.add(
                    egui::ProgressBar::new(1.0)
                        .fill(Color32::from_rgba_unmultiplied(
                            STATUS_SUCCESS.r(),
                            STATUS_SUCCESS.g(),
                            STATUS_SUCCESS.b(),
                            180,
                        ))
                        .desired_height(6.0),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} · {}", stats.host_name, stats.os_name))
                            .size(11.0)
                            .color(text_muted()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Online").size(11.0).color(STATUS_SUCCESS));
                    });
                });
            });
        });

        ui.add_space(10.0);

        // Antigravity Context Token Counter Card
        let (tokens_used, token_limit, mut toggle_limit, mut reset_tokens) = {
            let mut ui_state = monitor_ui_state().lock().unwrap();
            if agy.tokens_used != ui_state.last_raw_tokens {
                ui_state.last_raw_tokens = agy.tokens_used;
                ui_state.tokens_used_override = None;
            }
            let used = ui_state.tokens_used_override.unwrap_or(agy.tokens_used);
            let limit = ui_state
                .token_limit_override
                .unwrap_or_else(|| if agy.token_limit > 0 { agy.token_limit } else { LIMIT_1M });
            (used, limit, false, false)
        };

        let token_pct = if token_limit > 0 {
            ((tokens_used as f64 / token_limit as f64) * 100.0).min(100.0) as f32
        } else {
            0.0
        };
        let remaining_tokens = token_limit.saturating_sub(tokens_used);

        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Antigravity Context")
                        .size(13.0)
                        .strong()
                        .color(text_primary()),
                );
                pill_badge(ui, &agy.model_name, bg_elevated(), text_secondary());

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "↻ Reset")
                        .on_hover_text("Reset session token counter")
                        .clicked()
                    {
                        reset_tokens = true;
                    }
                    let limit_label = format!("Limit {}", format_tokens(token_limit));
                    if secondary_button(ui, &limit_label)
                        .on_hover_text("Toggle 1M / 2M context limit")
                        .clicked()
                    {
                        toggle_limit = true;
                    }
                });
            });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format_with_commas(tokens_used))
                        .size(18.0)
                        .strong()
                        .monospace()
                        .color(text_primary()),
                );
                ui.label(
                    RichText::new(format!("/ {}", format_with_commas(token_limit)))
                        .size(12.0)
                        .monospace()
                        .color(text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", token_pct))
                            .size(12.5)
                            .monospace()
                            .color(text_secondary()),
                    );
                });
            });

            ui.add_space(6.0);
            colored_progress(ui, token_pct);
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.label(
                    RichText::new(format!("In {}", format_tokens(agy.prompt_tokens)))
                        .size(11.5)
                        .monospace()
                        .color(text_muted()),
                );
                ui.label(
                    RichText::new(format!("Cached {}", format_tokens(agy.cache_read_tokens)))
                        .size(11.5)
                        .monospace()
                        .color(text_muted()),
                );
                ui.label(
                    RichText::new(format!("Out {}", format_tokens(agy.completion_tokens)))
                        .size(11.5)
                        .monospace()
                        .color(text_muted()),
                );
                ui.label(
                    RichText::new(format!("Left {}", format_tokens(remaining_tokens)))
                        .size(11.5)
                        .monospace()
                        .color(text_muted()),
                );
            });
        });

        if toggle_limit {
            let new_limit = if token_limit == LIMIT_1M {
                LIMIT_2M
            } else {
                LIMIT_1M
            };
            if let Ok(mut ui_state) = monitor_ui_state().lock() {
                ui_state.token_limit_override = Some(new_limit);
            }
            state.notify(&format!("Context limit updated to {}", format_tokens(new_limit)));
        }

        if reset_tokens {
            if let Ok(mut ui_state) = monitor_ui_state().lock() {
                ui_state.tokens_used_override = Some(0);
            }
            state.notify("Session token counter reset to 0");
        }
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let stats = state.monitor.get_stats(false);
        let text = match stats.gpu_usage {
            Some(gpu) => format!(
                "C {:.0}% · R {:.0}% · G {:.0}%",
                stats.cpu_usage, stats.memory_usage_pct, gpu
            ),
            None => format!(
                "C {:.0}% · R {:.0}%",
                stats.cpu_usage, stats.memory_usage_pct
            ),
        };
        ui.label(
            RichText::new(text)
                .size(9.5)
                .monospace()
                .color(text_muted()),
        );
    }
}
