use crate::app::HubState;
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{
    pill_badge, segmented_tab, surface_card, active_accent, ACCENT_BG, bg_elevated, STATUS_SUCCESS,
    STATUS_WARNING, text_muted, text_primary, text_secondary,
};
use egui::{Context, RichText, Ui};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimerMode {
    Countdown,
    Stopwatch,
}

const PRESET_MINUTES: &[u64] = &[1, 5, 15, 25, 45];

struct TimerExtraState {
    mode: TimerMode,
    preset_secs: f64,
    stopwatch_running: bool,
    stopwatch_elapsed_secs: f64,
    stopwatch_last_tick: Option<Instant>,
    completed_count: u32,
}

impl Default for TimerExtraState {
    fn default() -> Self {
        Self {
            mode: TimerMode::Countdown,
            preset_secs: 25.0 * 60.0,
            stopwatch_running: false,
            stopwatch_elapsed_secs: 0.0,
            stopwatch_last_tick: None,
            completed_count: 0,
        }
    }
}

fn timer_extra() -> &'static Mutex<TimerExtraState> {
    static STATE: OnceLock<Mutex<TimerExtraState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(TimerExtraState::default()))
}

fn format_countdown(secs_f64: f64) -> String {
    let total = secs_f64.ceil().max(0.0) as u64;
    let hrs = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

fn format_stopwatch(secs_f64: f64) -> String {
    let clamped = secs_f64.max(0.0);
    let total_tenths = (clamped * 10.0).floor() as u64;
    let tenths = total_tenths % 10;
    let total_secs = total_tenths / 10;
    let hrs = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}.{tenths}")
    } else {
        format!("{mins:02}:{secs:02}.{tenths}")
    }
}

pub struct TimerModule;

impl HubModule for TimerModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "timer",
            name: "Timer",
            description: "Countdown focus timer with presets & live stopwatch",
            icon: "⏱",
            category: ModuleCategory::Productivity,
            default_pinned: true,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        if state.timer_running {
            let total = state.timer_remaining_secs.ceil().max(0.0) as u64;
            return Some(ModuleBadge {
                text: format!("{}:{:02}", total / 60, total % 60),
                tone: BadgeTone::Warning,
            });
        }
        if let Ok(extra) = timer_extra().lock() {
            if extra.stopwatch_running {
                let live = extra.stopwatch_elapsed_secs
                    + extra
                        .stopwatch_last_tick
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or(0.0);
                let total = live.floor().max(0.0) as u64;
                return Some(ModuleBadge {
                    text: format!("{}:{:02}", total / 60, total % 60),
                    tone: BadgeTone::Accent,
                });
            }
        }
        None
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let mut extra = timer_extra().lock().unwrap();

        // Advance active timers
        if state.timer_running {
            if let Some(last) = state.timer_last_tick {
                let elapsed = last.elapsed().as_secs_f64();
                state.timer_remaining_secs = (state.timer_remaining_secs - elapsed).max(0.0);
                if state.timer_remaining_secs <= 0.0 {
                    state.timer_running = false;
                    state.timer_last_tick = None;
                    extra.completed_count += 1;
                    state.notify("Timer complete!");
                } else {
                    state.timer_last_tick = Some(Instant::now());
                }
            } else {
                state.timer_last_tick = Some(Instant::now());
            }
        }

        if extra.stopwatch_running {
            if let Some(last) = extra.stopwatch_last_tick {
                extra.stopwatch_elapsed_secs += last.elapsed().as_secs_f64();
            }
            extra.stopwatch_last_tick = Some(Instant::now());
        }

        if state.timer_running || extra.stopwatch_running {
            let interval_ms = if extra.stopwatch_running { 100 } else { 200 };
            ui.ctx()
                .request_repaint_after(Duration::from_millis(interval_ms));
        }

        // Mode Toggle Row
        ui.horizontal(|ui| {
            if segmented_tab(ui, extra.mode == TimerMode::Countdown, "Countdown").clicked() {
                extra.mode = TimerMode::Countdown;
            }
            if segmented_tab(ui, extra.mode == TimerMode::Stopwatch, "Stopwatch").clicked() {
                extra.mode = TimerMode::Stopwatch;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Completed: {}", extra.completed_count))
                        .size(11.5)
                        .monospace()
                        .color(text_muted()),
                );
            });
        });

        ui.add_space(8.0);

        match extra.mode {
            TimerMode::Countdown => {
                // Quick Presets Row (1m, 5m, 15m, 25m, 45m)
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Presets").size(12.0).color(text_muted()));
                    for &mins in PRESET_MINUTES {
                        let secs = (mins as f64) * 60.0;
                        let is_active = (extra.preset_secs - secs).abs() < 0.5;
                        if segmented_tab(ui, is_active, &format!("{mins}m")).clicked() {
                            extra.preset_secs = secs;
                            state.timer_running = false;
                            state.timer_last_tick = None;
                            state.timer_remaining_secs = secs;
                        }
                    }
                });

                ui.add_space(10.0);

                let is_complete = state.timer_remaining_secs <= 0.0;
                let progress = if extra.preset_secs > 0.0 {
                    ((extra.preset_secs - state.timer_remaining_secs) / extra.preset_secs)
                        .clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let (status_label, status_fg) = if is_complete {
                    ("Complete", STATUS_SUCCESS)
                } else if state.timer_running {
                    ("Running", active_accent())
                } else if progress > 0.0 {
                    ("Paused", STATUS_WARNING)
                } else {
                    ("Ready", text_muted())
                };

                surface_card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        pill_badge(
                            ui,
                            status_label,
                            if state.timer_running {
                                ACCENT_BG
                            } else {
                                bg_elevated()
                            },
                            status_fg,
                        );
                        ui.add_space(8.0);

                        let clock_color = if is_complete {
                            STATUS_SUCCESS
                        } else if state.timer_running {
                            text_primary()
                        } else {
                            text_secondary()
                        };
                        ui.label(
                            RichText::new(format_countdown(state.timer_remaining_secs))
                                .size(52.0)
                                .monospace()
                                .strong()
                                .color(clock_color),
                        );

                        ui.add_space(10.0);
                        ui.add_sized(
                            [300.0, 6.0],
                            egui::ProgressBar::new(progress)
                                .fill(if is_complete { STATUS_SUCCESS } else { active_accent() })
                                .desired_height(6.0),
                        );
                        ui.add_space(14.0);

                        ui.horizontal(|ui| {
                            let start_label = if state.timer_running {
                                "Pause"
                            } else if is_complete {
                                "Restart"
                            } else {
                                "Start"
                            };
                            if primary_action(ui, start_label, true).clicked() {
                                if is_complete {
                                    state.timer_remaining_secs = extra.preset_secs;
                                    state.timer_running = true;
                                    state.timer_last_tick = Some(Instant::now());
                                } else {
                                    state.timer_running = !state.timer_running;
                                    state.timer_last_tick = if state.timer_running {
                                        Some(Instant::now())
                                    } else {
                                        None
                                    };
                                }
                            }
                            if secondary_button(ui, "↻ Reset").clicked() {
                                state.timer_running = false;
                                state.timer_last_tick = None;
                                state.timer_remaining_secs = extra.preset_secs;
                            }
                        });
                        ui.add_space(6.0);
                    });
                });
            }
            TimerMode::Stopwatch => {
                let (status_label, status_fg) = if extra.stopwatch_running {
                    ("Running", active_accent())
                } else if extra.stopwatch_elapsed_secs > 0.0 {
                    ("Paused", STATUS_WARNING)
                } else {
                    ("Ready", text_muted())
                };

                surface_card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        pill_badge(
                            ui,
                            status_label,
                            if extra.stopwatch_running {
                                ACCENT_BG
                            } else {
                                bg_elevated()
                            },
                            status_fg,
                        );
                        ui.add_space(8.0);

                        ui.label(
                            RichText::new(format_stopwatch(extra.stopwatch_elapsed_secs))
                                .size(52.0)
                                .monospace()
                                .strong()
                                .color(if extra.stopwatch_running {
                                    text_primary()
                                } else {
                                    text_secondary()
                                }),
                        );

                        ui.add_space(14.0);

                        ui.horizontal(|ui| {
                            let btn_label = if extra.stopwatch_running {
                                "Pause"
                            } else if extra.stopwatch_elapsed_secs > 0.0 {
                                "Resume"
                            } else {
                                "Start"
                            };
                            if primary_action(ui, btn_label, true).clicked() {
                                extra.stopwatch_running = !extra.stopwatch_running;
                                extra.stopwatch_last_tick = if extra.stopwatch_running {
                                    Some(Instant::now())
                                } else {
                                    None
                                };
                            }
                            if secondary_button(ui, "↻ Reset").clicked() {
                                extra.stopwatch_running = false;
                                extra.stopwatch_last_tick = None;
                                extra.stopwatch_elapsed_secs = 0.0;
                            }
                        });
                        ui.add_space(6.0);
                    });
                });
            }
        }
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        if state.timer_running {
            let total = state.timer_remaining_secs.ceil().max(0.0) as u64;
            ui.label(
                RichText::new(format!("{}:{:02}", total / 60, total % 60))
                    .size(9.5)
                    .monospace()
                    .color(STATUS_WARNING),
            );
            return;
        }
        if let Ok(extra) = timer_extra().lock() {
            if extra.stopwatch_running {
                let live = extra.stopwatch_elapsed_secs
                    + extra
                        .stopwatch_last_tick
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or(0.0);
                let total = live.floor().max(0.0) as u64;
                ui.label(
                    RichText::new(format!("{}:{:02}", total / 60, total % 60))
                        .size(9.5)
                        .monospace()
                        .color(active_accent()),
                );
            }
        }
    }
}
