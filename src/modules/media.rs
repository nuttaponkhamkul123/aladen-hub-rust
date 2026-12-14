use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{primary_action, secondary_button};
use crate::ui_kit::{
    bg_elevated, bg_hover, border_subtle, current_accent_theme, pill_badge, surface_card,
    text_muted, text_primary,
};
use egui::{Color32, Context, Margin, RichText, Rounding, Stroke, Ui};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
struct AudioOutputDevice {
    id: String,
    name: String,
    is_default: bool,
}

#[derive(Default)]
struct AudioDeviceState {
    loaded: bool,
    devices: Vec<AudioOutputDevice>,
    error: Option<String>,
}

fn audio_state() -> &'static Mutex<AudioDeviceState> {
    static STATE: OnceLock<Mutex<AudioDeviceState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(AudioDeviceState::default()))
}

#[cfg(windows)]
mod win_audio {
    use super::AudioOutputDevice;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;
    const E_MULTIMEDIA: u32 = 1;
    const E_COMMUNICATIONS: u32 = 2;
    const DEVICE_STATE_ACTIVE: u32 = 0x1;
    const STGM_READ: u32 = 0;
    const VT_LPWSTR: u16 = 31;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    struct PropVariant {
        vt: u16,
        r1: u16,
        r2: u16,
        r3: u16,
        val1: usize,
        val2: usize,
    }

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xBCDE0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xA95664D2,
        data2: 0x9614,
        data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };
    const CLSID_POLICY_CONFIG_CLIENT: Guid = Guid {
        data1: 0x870AF99C,
        data2: 0x171D,
        data3: 0x4F9E,
        data4: [0xAF, 0x0D, 0xE6, 0x3D, 0xF4, 0x0C, 0x2B, 0xC9],
    };
    const IID_IPOLICY_CONFIG: Guid = Guid {
        data1: 0xF8679F50,
        data2: 0x850A,
        data3: 0x41CF,
        data4: [0x9C, 0x72, 0x43, 0x0F, 0x29, 0x02, 0x90, 0xC8],
    };
    const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0xA45C254E,
            data2: 0xDF1C,
            data3: 0x4EFD,
            data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        },
        pid: 14,
    };

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
        fn PropVariantClear(pvar: *mut PropVariant) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
    }

    pub fn send_media_vk(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    #[inline]
    unsafe fn vtbl(obj: *mut c_void) -> *const usize {
        *(obj as *const *const usize)
    }

    unsafe fn release(obj: *mut c_void) {
        if !obj.is_null() {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl(obj).add(2));
            f(obj);
        }
    }

    unsafe fn utf16_ptr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    unsafe fn device_id(dev: *mut c_void) -> Option<String> {
        let get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
            std::mem::transmute(*vtbl(dev).add(5));
        let mut pwstr: *mut u16 = null_mut();
        if get_id(dev, &mut pwstr) >= 0 && !pwstr.is_null() {
            let s = utf16_ptr_to_string(pwstr);
            CoTaskMemFree(pwstr as *mut c_void);
            Some(s)
        } else {
            None
        }
    }

    unsafe fn device_friendly_name(dev: *mut c_void) -> Option<String> {
        let open_props: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl(dev).add(4));
        let mut props: *mut c_void = null_mut();
        if open_props(dev, STGM_READ, &mut props) < 0 || props.is_null() {
            return None;
        }
        let get_val: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32 =
            std::mem::transmute(*vtbl(props).add(5));
        let mut pv = PropVariant {
            vt: 0,
            r1: 0,
            r2: 0,
            r3: 0,
            val1: 0,
            val2: 0,
        };
        let name = if get_val(props, &PKEY_DEVICE_FRIENDLY_NAME, &mut pv) >= 0 && pv.vt == VT_LPWSTR {
            Some(utf16_ptr_to_string(pv.val1 as *const u16))
        } else {
            None
        };
        PropVariantClear(&mut pv);
        release(props);
        name
    }

    pub fn list_output_devices() -> Result<Vec<AudioOutputDevice>, String> {
        unsafe {
            let co_hr = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = co_hr >= 0;

            let mut enumerator: *mut c_void = null_mut();
            let hr = CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut enumerator,
            );
            if hr < 0 || enumerator.is_null() {
                if should_uninit {
                    CoUninitialize();
                }
                return Err(format!("Cannot initialize audio enumerator (0x{hr:08x})"));
            }

            let get_default: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(*vtbl(enumerator).add(4));
            let mut def_dev: *mut c_void = null_mut();
            let default_id = if get_default(enumerator, E_RENDER, E_CONSOLE, &mut def_dev) >= 0
                && !def_dev.is_null()
            {
                let id = device_id(def_dev);
                release(def_dev);
                id
            } else {
                None
            };

            let enum_endpoints: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(*vtbl(enumerator).add(3));
            let mut collection: *mut c_void = null_mut();
            let hr = enum_endpoints(enumerator, E_RENDER, DEVICE_STATE_ACTIVE, &mut collection);
            if hr < 0 || collection.is_null() {
                release(enumerator);
                if should_uninit {
                    CoUninitialize();
                }
                return Err(format!("Cannot enumerate audio devices (0x{hr:08x})"));
            }

            let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(*vtbl(collection).add(3));
            let get_item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(*vtbl(collection).add(4));

            let mut count: u32 = 0;
            let _ = get_count(collection, &mut count);
            let mut out = Vec::with_capacity(count as usize);

            for i in 0..count {
                let mut dev: *mut c_void = null_mut();
                if get_item(collection, i, &mut dev) >= 0 && !dev.is_null() {
                    if let Some(id) = device_id(dev) {
                        let name = device_friendly_name(dev)
                            .filter(|n| !n.trim().is_empty())
                            .unwrap_or_else(|| format!("Audio Device {}", i + 1));
                        let is_default = default_id.as_deref() == Some(id.as_str());
                        out.push(AudioOutputDevice {
                            id,
                            name,
                            is_default,
                        });
                    }
                    release(dev);
                }
            }

            release(collection);
            release(enumerator);
            if should_uninit {
                CoUninitialize();
            }
            out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
            Ok(out)
        }
    }

    pub fn set_default_output_device(id: &str) -> Result<(), String> {
        unsafe {
            let co_hr = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = co_hr >= 0;

            let mut policy: *mut c_void = null_mut();
            let hr = CoCreateInstance(
                &CLSID_POLICY_CONFIG_CLIENT,
                null_mut(),
                CLSCTX_ALL,
                &IID_IPOLICY_CONFIG,
                &mut policy,
            );
            if hr < 0 || policy.is_null() {
                if should_uninit {
                    CoUninitialize();
                }
                return Err(format!("Cannot access audio policy config (0x{hr:08x})"));
            }

            let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
            let set_default: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32 =
                std::mem::transmute(*vtbl(policy).add(13));
            let mut res = 0;
            for role in [E_CONSOLE, E_MULTIMEDIA, E_COMMUNICATIONS] {
                let r = set_default(policy, wide.as_ptr(), role);
                if r < 0 && res == 0 {
                    res = r;
                }
            }

            release(policy);
            if should_uninit {
                CoUninitialize();
            }
            let _ = null::<u16>();
            if res < 0 {
                Err(format!("Failed to switch audio device (0x{res:08x})"))
            } else {
                Ok(())
            }
        }
    }
}

#[cfg(not(windows))]
mod win_audio {
    use super::AudioOutputDevice;
    pub fn send_media_vk(_vk: u8) {}
    pub fn list_output_devices() -> Result<Vec<AudioOutputDevice>, String> {
        Err("Audio device switching is only supported on Windows".to_string())
    }
    pub fn set_default_output_device(_id: &str) -> Result<(), String> {
        Err("Audio device switching is only supported on Windows".to_string())
    }
}

fn refresh_audio_devices() {
    let res = win_audio::list_output_devices();
    if let Ok(mut g) = audio_state().lock() {
        g.loaded = true;
        match res {
            Ok(devs) => {
                g.devices = devs;
                g.error = None;
            }
            Err(e) => {
                g.error = Some(e);
            }
        }
    }
}

pub struct MediaModule;

impl HubModule for MediaModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "media",
            name: "Media",
            description: "Quick system audio, output switcher & media transport controls",
            icon: "🔊",
            category: ModuleCategory::Media,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        surface_card(ui, |ui| {
            ui.label(RichText::new("Media Transport Controls").size(13.5).strong());
            ui.label(
                RichText::new("Control active playback and system mute")
                    .size(11.5)
                    .color(text_muted()),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, "⏮ Prev").clicked() {
                    win_audio::send_media_vk(0xB1);
                    state.notify("Previous track");
                }
                if primary_action(ui, "⏯ Play / Pause", true).clicked() {
                    win_audio::send_media_vk(0xB3);
                    state.notify("Play / Pause");
                }
                if secondary_button(ui, "⏭ Next").clicked() {
                    win_audio::send_media_vk(0xB0);
                    state.notify("Next track");
                }
                if secondary_button(ui, "🔇 Mute").clicked() {
                    win_audio::send_media_vk(0xAD);
                    state.notify("Toggled mute");
                }
            });
        });

        ui.add_space(8.0);

        let needs_load = audio_state().lock().map(|g| !g.loaded).unwrap_or(false);
        if needs_load {
            refresh_audio_devices();
        }

        let mut do_refresh = false;
        let mut switch_target: Option<(String, String)> = None;

        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Audio Output Device").size(13.5).strong());
                    ui.label(
                        RichText::new("Click a playback device to switch default output")
                            .size(11.5)
                            .color(text_muted()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "↻ Refresh").clicked() {
                        do_refresh = true;
                    }
                });
            });

            ui.add_space(8.0);

            let snapshot = audio_state()
                .lock()
                .map(|g| (g.devices.clone(), g.error.clone()))
                .unwrap_or_default();
            let (devices, err) = snapshot;

            if let Some(e) = err {
                ui.label(RichText::new(e).size(11.5).color(text_muted()));
            } else if devices.is_empty() {
                ui.label(
                    RichText::new("No active audio playback devices found.")
                        .size(11.5)
                        .color(text_muted()),
                );
            } else {
                let theme = current_accent_theme();
                for dev in &devices {
                    let frame = egui::Frame::none()
                        .fill(if dev.is_default {
                            theme.bg()
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if dev.is_default {
                                theme.border_soft()
                            } else {
                                border_subtle()
                            },
                        ))
                        .rounding(Rounding::same(8.0_f32))
                        .inner_margin(Margin::symmetric(10.0_f32, 7.0_f32));

                    let resp = frame
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&dev.name)
                                        .size(12.0_f32)
                                        .strong()
                                        .color(if dev.is_default {
                                            theme.accent()
                                        } else {
                                            text_primary()
                                        }),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if dev.is_default {
                                            pill_badge(
                                                ui,
                                                "Active",
                                                bg_elevated(),
                                                theme.accent(),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Use")
                                                    .size(11.0_f32)
                                                    .color(text_muted()),
                                            );
                                        }
                                    },
                                );
                            });
                        })
                        .response
                        .interact(egui::Sense::click());

                    if resp.hovered() && !dev.is_default {
                        ui.painter().rect_stroke(
                            resp.rect,
                            Rounding::same(8.0_f32),
                            Stroke::new(1.0_f32, bg_hover()),
                        );
                    }
                    if resp.clicked() && !dev.is_default {
                        switch_target = Some((dev.id.clone(), dev.name.clone()));
                    }
                    ui.add_space(5.0);
                }
            }
        });

        if let Some((id, name)) = switch_target {
            match win_audio::set_default_output_device(&id) {
                Ok(()) => {
                    refresh_audio_devices();
                    state.notify(&format!("Switched audio to {name}"));
                }
                Err(e) => state.notify(&e),
            }
        } else if do_refresh {
            refresh_audio_devices();
            state.notify("Refreshed audio devices");
        }
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0_f32;
            if secondary_button(ui, "⏮").clicked() {
                win_audio::send_media_vk(0xB1);
                state.notify("Previous track");
            }
            if primary_action(ui, "⏯", true).clicked() {
                win_audio::send_media_vk(0xB3);
                state.notify("Play / Pause");
            }
            if secondary_button(ui, "⏭").clicked() {
                win_audio::send_media_vk(0xB0);
                state.notify("Next track");
            }
            if secondary_button(ui, "🔇").clicked() {
                win_audio::send_media_vk(0xAD);
                state.notify("Toggled mute");
            }
        });
    }
}
