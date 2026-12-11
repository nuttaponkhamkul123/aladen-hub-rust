use crate::app::HubState;
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{
    bg_elevated, pill_badge, surface_card, text_muted, text_primary, STATUS_SUCCESS,
};
use egui::{Context, RichText, Ui};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(es_flags: u32) -> u32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> i32;
    fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
    fn SendMessageTimeoutW(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: *const u16,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

fn query_touchpad_enabled() -> Option<bool> {
    #[cfg(windows)]
    {
        let out = Command::new("reg.exe")
            .args([
                "query",
                r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\PrecisionTouchPad\Status",
                "/v",
                "Enabled",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if line.contains("Enabled") {
                if let Some(val) = line.split_whitespace().last() {
                    return Some(val != "0x0" && val != "0");
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn set_touchpad_enabled(enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let val = if enable { "1" } else { "0" };
        let out = Command::new("reg.exe")
            .args([
                "add",
                r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\PrecisionTouchPad\Status",
                "/v",
                "Enabled",
                "/t",
                "REG_DWORD",
                "/d",
                val,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let wide: Vec<u16> = "PrecisionTouchPad\0".encode_utf16().collect();
        let mut res: usize = 0;
        unsafe {
            SendMessageTimeoutW(-1, 0x001A, 0, wide.as_ptr(), 0x0002, 200, &mut res);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Err("Touchpad toggle is only supported on Windows".into())
    }
}

fn set_keep_awake(enable: bool) {
    #[cfg(windows)]
    unsafe {
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
        let flags = if enable {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        SetThreadExecutionState(flags);
    }
    #[cfg(not(windows))]
    let _ = enable;
}

fn tap_vk(vk: u8) {
    #[cfg(windows)]
    unsafe {
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, 2, 0);
    }
    #[cfg(not(windows))]
    let _ = vk;
}

fn open_ms_settings(uri: &str) {
    let _ = Command::new("cmd").args(["/C", "start", "", uri]).spawn();
}

pub struct QuickActionsModule;

impl HubModule for QuickActionsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "quick-actions",
            name: "Quick Actions",
            description: "Keep-Awake toggle, audio volume keys, lock screen & Windows panels",
            icon: "⚡",
            category: ModuleCategory::System,
            default_pinned: false,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        if state.keep_awake {
            Some(ModuleBadge {
                text: "AWAKE".into(),
                tone: BadgeTone::Success,
            })
        } else {
            None
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        if state.touchpad_enabled.is_none() {
            state.touchpad_enabled = query_touchpad_enabled();
        }

        ui.label(
            RichText::new("System Quick Actions")
                .size(14.5)
                .strong()
                .color(text_primary()),
        );
        ui.add_space(8.0);

        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Keep Awake (Caffeine)")
                                .size(13.0)
                                .strong()
                                .color(text_primary()),
                        );
                        if state.keep_awake {
                            pill_badge(ui, "Active", bg_elevated(), STATUS_SUCCESS);
                        }
                    });
                    ui.label(
                        RichText::new("Prevent Windows display & system from sleeping")
                            .size(11.5)
                            .color(text_muted()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lbl = if state.keep_awake { "Turn Off" } else { "Keep Awake" };
                    if primary_action(ui, lbl, true).clicked() {
                        state.keep_awake = !state.keep_awake;
                        set_keep_awake(state.keep_awake);
                        state.notify(if state.keep_awake {
                            "Keep Awake enabled"
                        } else {
                            "Keep Awake disabled"
                        });
                    }
                });
            });
        });

        ui.add_space(8.0);
        surface_card(ui, |ui| {
            let tp_on = state.touchpad_enabled.unwrap_or(true);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Precision Touchpad")
                                .size(13.0)
                                .strong()
                                .color(text_primary()),
                        );
                        pill_badge(
                            ui,
                            if tp_on { "Enabled" } else { "Disabled" },
                            bg_elevated(),
                            if tp_on { STATUS_SUCCESS } else { text_muted() },
                        );
                    });
                    ui.label(
                        RichText::new("Toggle Windows Precision Touchpad or open settings")
                            .size(11.5)
                            .color(text_muted()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "Settings ↗").clicked() {
                        open_ms_settings("ms-settings:devices-touchpad");
                    }
                    let lbl = if tp_on { "Disable" } else { "Enable" };
                    if primary_action(ui, lbl, true).clicked() {
                        let next = !tp_on;
                        match set_touchpad_enabled(next) {
                            Ok(()) => {
                                state.touchpad_enabled = Some(next);
                                state.notify(if next {
                                    "Touchpad enabled"
                                } else {
                                    "Touchpad disabled"
                                });
                            }
                            Err(e) => state.notify(&format!("Touchpad error: {e}")),
                        }
                    }
                });
            });
        });

        ui.add_space(8.0);
        surface_card(ui, |ui| {
            ui.label(RichText::new("Audio & Lock").size(13.0).strong().color(text_primary()));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, "🔇 Mute").clicked() {
                    tap_vk(0xAD);
                }
                if secondary_button(ui, "🔉 Vol -").clicked() {
                    tap_vk(0xAE);
                }
                if secondary_button(ui, "🔊 Vol +").clicked() {
                    tap_vk(0xAF);
                }
                if secondary_button(ui, "🔒 Lock PC").clicked() {
                    #[cfg(windows)]
                    unsafe {
                        LockWorkStation();
                    }
                }
                if secondary_button(ui, "📊 Task Manager").clicked() {
                    let _ = Command::new("taskmgr.exe").spawn();
                }
            });
        });

        ui.add_space(8.0);
        surface_card(ui, |ui| {
            ui.label(
                RichText::new("Windows Control Panels")
                    .size(13.0)
                    .strong()
                    .color(text_primary()),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (label, uri) in [
                    ("Display", "ms-settings:display"),
                    ("Sound", "ms-settings:sound"),
                    ("Power & Sleep", "ms-settings:powersleep"),
                    ("Network", "ms-settings:network"),
                    ("Startup Apps", "ms-settings:startupapps"),
                ] {
                    if secondary_button(ui, label).clicked() {
                        open_ms_settings(uri);
                    }
                }
            });
        });
    }
}
