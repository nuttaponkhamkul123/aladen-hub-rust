use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    input_shell, surface_card, border_strong, border_subtle, text_muted, text_primary,
    text_secondary,
};
use egui::{Align2, Color32, Context, FontId, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[cfg(windows)]
mod win_eyedropper {
    use super::*;

    const WH_MOUSE_LL: i32 = 14;
    const WM_MOUSEMOVE: usize = 0x0200;
    const WM_LBUTTONDOWN: usize = 0x0201;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_RBUTTONDOWN: usize = 0x0204;
    const WM_QUIT: u32 = 0x0012;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MsLlHookStruct {
        pt: Point,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(id_hook: i32, lpfn: HookProc, hmod: isize, thread_id: u32) -> isize;
        fn UnhookWindowsHookEx(hhk: isize) -> i32;
        fn CallNextHookEx(hhk: isize, n_code: i32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn PostThreadMessageW(thread_id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn PostQuitMessage(exit_code: i32);
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetPixel(hdc: isize, x: i32, y: i32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
    static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
    // Packed 0x01_RR_GG_BB when valid, 0 when unset
    static LIVE_RGB: AtomicU32 = AtomicU32::new(0);
    // Packed 0x01_RR_GG_BB when picked, 0x02_00_00_00 when cancelled, 0 while active
    static RESULT_CODE: AtomicU32 = AtomicU32::new(0);
    static SWALLOW_NEXT_UP: AtomicBool = AtomicBool::new(false);

    fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
        0x0100_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    fn unpack_rgb(packed: u32) -> Option<(u8, u8, u8)> {
        if (packed & 0xFF00_0000) == 0x0100_0000 {
            Some((
                ((packed >> 16) & 0xFF) as u8,
                ((packed >> 8) & 0xFF) as u8,
                (packed & 0xFF) as u8,
            ))
        } else {
            None
        }
    }

    unsafe fn sample_pixel(x: i32, y: i32) -> Option<(u8, u8, u8)> {
        let hdc = GetDC(0);
        if hdc == 0 {
            return None;
        }
        let colorref = GetPixel(hdc, x, y);
        ReleaseDC(0, hdc);
        if colorref == u32::MAX {
            return None;
        }
        Some((
            (colorref & 0xFF) as u8,
            ((colorref >> 8) & 0xFF) as u8,
            ((colorref >> 16) & 0xFF) as u8,
        ))
    }

    unsafe extern "system" fn mouse_hook_proc(code: i32, w_param: usize, l_param: isize) -> isize {
        if code >= 0 && l_param != 0 {
            let info = &*(l_param as *const MsLlHookStruct);
            match w_param {
                WM_MOUSEMOVE => {
                    if let Some((r, g, b)) = sample_pixel(info.pt.x, info.pt.y) {
                        LIVE_RGB.store(pack_rgb(r, g, b), Ordering::Release);
                    }
                }
                WM_LBUTTONDOWN => {
                    let rgb = sample_pixel(info.pt.x, info.pt.y)
                        .or_else(|| unpack_rgb(LIVE_RGB.load(Ordering::Acquire)));
                    if let Some((r, g, b)) = rgb {
                        RESULT_CODE.store(pack_rgb(r, g, b), Ordering::Release);
                    } else {
                        RESULT_CODE.store(0x0200_0000, Ordering::Release);
                    }
                    SWALLOW_NEXT_UP.store(true, Ordering::Release);
                    // Swallow click completely so no other window or widget receives it!
                    return 1;
                }
                WM_LBUTTONUP => {
                    if SWALLOW_NEXT_UP.swap(false, Ordering::AcqRel) {
                        PostQuitMessage(0);
                        return 1;
                    }
                }
                WM_RBUTTONDOWN => {
                    RESULT_CODE.store(0x0200_0000, Ordering::Release);
                    PostQuitMessage(0);
                    return 1;
                }
                _ => {}
            }
        }
        CallNextHookEx(0, code, w_param, l_param)
    }

    pub fn start() {
        if HOOK_ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        LIVE_RGB.store(0, Ordering::Release);
        RESULT_CODE.store(0, Ordering::Release);
        SWALLOW_NEXT_UP.store(false, Ordering::Release);

        std::thread::spawn(|| {
            // Brief wait so the release of the button click that started eyedropper finishes cleanly
            std::thread::sleep(Duration::from_millis(120));
            unsafe {
                let tid = GetCurrentThreadId();
                HOOK_THREAD_ID.store(tid, Ordering::Release);
                let hook = SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, 0, 0);
                if hook != 0 {
                    let mut msg = std::mem::zeroed::<Msg>();
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {}
                    UnhookWindowsHookEx(hook);
                }
                HOOK_THREAD_ID.store(0, Ordering::Release);
            }
            HOOK_ACTIVE.store(false, Ordering::Release);
        });
    }

    pub fn cancel() {
        let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
        RESULT_CODE.store(0x0200_0000, Ordering::Release);
    }

    pub fn is_active() -> bool {
        HOOK_ACTIVE.load(Ordering::Acquire)
    }

    pub fn live_rgb() -> Option<(u8, u8, u8)> {
        unpack_rgb(LIVE_RGB.load(Ordering::Acquire))
    }

    pub fn is_escape_down() -> bool {
        unsafe { (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0 }
    }

    pub enum PollResult {
        StillPicking,
        Picked(u8, u8, u8),
        Cancelled,
    }

    pub fn poll_result() -> PollResult {
        let code = RESULT_CODE.swap(0, Ordering::AcqRel);
        if let Some((r, g, b)) = unpack_rgb(code) {
            PollResult::Picked(r, g, b)
        } else if code == 0x0200_0000 {
            PollResult::Cancelled
        } else {
            PollResult::StillPicking
        }
    }
}

#[cfg(not(windows))]
mod win_eyedropper {
    pub enum PollResult {
        StillPicking,
        Picked(u8, u8, u8),
        Cancelled,
    }
    pub fn start() {}
    pub fn cancel() {}
    pub fn is_active() -> bool {
        false
    }
    pub fn live_rgb() -> Option<(u8, u8, u8)> {
        None
    }
    pub fn is_escape_down() -> bool {
        false
    }
    pub fn poll_result() -> PollResult {
        PollResult::Cancelled
    }
}

const MAX_RECENT_COLORS: usize = 14;
const DEFAULT_RECENT_COLORS: &[&str] = &[
    "#3B82F6", "#22C55E", "#F59E0B", "#EF4444", "#181A1F", "#F4F4F5",
];

struct ColorPickerState {
    recent: Vec<String>,
    hex_input: String,
    last_hex: String,
    eyedropper_active: bool,
}

fn recent_colors_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("aladen-hub-rust");
    let _ = fs::create_dir_all(&dir);
    dir.join("recent-colors.json")
}

fn load_recent_colors() -> Vec<String> {
    let path = recent_colors_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            return list
                .into_iter()
                .filter_map(|c| normalize_hex(&c))
                .take(MAX_RECENT_COLORS)
                .collect();
        }
    }
    DEFAULT_RECENT_COLORS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn save_recent_colors(list: &[String]) {
    let path = recent_colors_path();
    if let Ok(json) = serde_json::to_string_pretty(list) {
        let _ = fs::write(path, json);
    }
}

fn picker_state() -> &'static Mutex<ColorPickerState> {
    static STATE: OnceLock<Mutex<ColorPickerState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(ColorPickerState {
            recent: load_recent_colors(),
            hex_input: String::new(),
            last_hex: String::new(),
            eyedropper_active: false,
        })
    })
}

fn push_recent_color(list: &mut Vec<String>, hex: &str) {
    let upper = hex.to_ascii_uppercase();
    list.retain(|c| !c.eq_ignore_ascii_case(&upper));
    list.insert(0, upper);
    list.truncate(MAX_RECENT_COLORS);
    save_recent_colors(list);
}

fn normalize_hex(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_start_matches('#');
    if clean.len() == 3 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        let expanded: String = clean.chars().flat_map(|c| [c, c]).collect();
        return Some(format!("#{}", expanded.to_ascii_uppercase()));
    }
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("#{}", clean.to_ascii_uppercase()));
    }
    None
}

fn hex_to_rgb_u8(hex: &str) -> Option<(u8, u8, u8)> {
    let norm = normalize_hex(hex)?;
    let clean = &norm[1..];
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rn = r as f64 / 255.0;
    let gn = g as f64 / 255.0;
    let bn = b as f64 / 255.0;
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let l = (max + min) / 2.0;

    let (h, s) = if (max - min).abs() < f64::EPSILON {
        (0.0, 0.0)
    } else {
        let d = max - min;
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h = if (max - rn).abs() < f64::EPSILON {
            (gn - bn) / d + if gn < bn { 6.0 } else { 0.0 }
        } else if (max - gn).abs() < f64::EPSILON {
            (bn - rn) / d + 2.0
        } else {
            (rn - gn) / d + 4.0
        };
        h /= 6.0;
        (h, s)
    };

    (
        (h * 360.0).round() as u16 % 360,
        (s * 100.0).round() as u8,
        (l * 100.0).round() as u8,
    )
}

fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let to_lin = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * to_lin(r) + 0.7152 * to_lin(g) + 0.0722 * to_lin(b)
}

fn contrast_ratio(lum1: f64, lum2: f64) -> f64 {
    let hi = lum1.max(lum2);
    let lo = lum1.min(lum2);
    (hi + 0.05) / (lo + 0.05)
}

fn wcag_badge(ratio: f64) -> &'static str {
    if ratio >= 7.0 {
        "AAA"
    } else if ratio >= 4.5 {
        "AA"
    } else if ratio >= 3.0 {
        "AA18"
    } else {
        "Fail"
    }
}

pub struct ColorPickerModule;

fn tick_eyedropper(ctx: &Context, local: &mut ColorPickerState, state: &mut HubState) {
    if !local.eyedropper_active {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(16));

    if let Some((lr, lg, lb)) = win_eyedropper::live_rgb() {
        state.picked_rgb = [lr as f32 / 255.0, lg as f32 / 255.0, lb as f32 / 255.0];
    }

    if win_eyedropper::is_escape_down() {
        win_eyedropper::cancel();
    }

    match win_eyedropper::poll_result() {
        win_eyedropper::PollResult::Picked(pr, pg, pb) => {
            let picked_hex = format!("#{pr:02X}{pg:02X}{pb:02X}");
            state.picked_rgb = [pr as f32 / 255.0, pg as f32 / 255.0, pb as f32 / 255.0];
            local.last_hex = picked_hex.clone();
            local.hex_input = picked_hex.clone();
            push_recent_color(&mut local.recent, &picked_hex);
            state.clipboard.write_text(&picked_hex);
            state.notify(&format!("Picked {picked_hex} — saved to clipboard"));
            local.eyedropper_active = false;
        }
        win_eyedropper::PollResult::Cancelled => {
            local.eyedropper_active = false;
            state.notify("Eyedropper cancelled");
        }
        win_eyedropper::PollResult::StillPicking => {
            if !win_eyedropper::is_active() {
                // Hook thread hasn't finished starting or already exited
            }
        }
    }
}

impl HubModule for ColorPickerModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "colorpicker",
            name: "Colors",
            description: "Color picker with HEX/RGB/HSL converter, WCAG contrast, and recent swatches",
            icon: "🎨",
            category: ModuleCategory::Tools,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        let mut local = picker_state().lock().unwrap();
        tick_eyedropper(ctx, &mut local, state);

        let r = (state.picked_rgb[0] * 255.0).round() as u8;
        let g = (state.picked_rgb[1] * 255.0).round() as u8;
        let b = (state.picked_rgb[2] * 255.0).round() as u8;
        let hex = format!("#{r:02X}{g:02X}{b:02X}");

        if local.last_hex != hex {
            local.last_hex = hex.clone();
            local.hex_input = hex.clone();
        }

        // Top Bar: Screen Eyedropper + Swatch picker + editable HEX input
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                let pick_label = if local.eyedropper_active {
                    "Click anywhere to pick… (Esc)"
                } else {
                    "Pick from Screen"
                };
                if primary_action(ui, pick_label, true).clicked() {
                    if local.eyedropper_active {
                        win_eyedropper::cancel();
                        local.eyedropper_active = false;
                    } else {
                        local.eyedropper_active = true;
                        win_eyedropper::start();
                        state.notify("Eyedropper active — click anywhere to sample");
                    }
                }

                ui.add_space(4.0);
                if ui.color_edit_button_rgb(&mut state.picked_rgb).changed() {
                    let nr = (state.picked_rgb[0] * 255.0).round() as u8;
                    let ng = (state.picked_rgb[1] * 255.0).round() as u8;
                    let nb = (state.picked_rgb[2] * 255.0).round() as u8;
                    let nhex = format!("#{nr:02X}{ng:02X}{nb:02X}");
                    local.last_hex = nhex.clone();
                    local.hex_input = nhex.clone();
                    push_recent_color(&mut local.recent, &nhex);
                    state.clipboard.write_text(&nhex);
                    state.notify(&format!("Saved {nhex} to clipboard"));
                }

                ui.add_space(6.0);
                input_shell(ui, |ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut local.hex_input)
                            .frame(false)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("#RRGGBB")
                            .desired_width(96.0),
                    );
                    if resp.changed() {
                        if let Some((nr, ng, nb)) = hex_to_rgb_u8(&local.hex_input) {
                            state.picked_rgb = [
                                nr as f32 / 255.0,
                                ng as f32 / 255.0,
                                nb as f32 / 255.0,
                            ];
                            local.last_hex = format!("#{nr:02X}{ng:02X}{nb:02X}");
                        }
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if let Some(norm) = normalize_hex(&local.hex_input) {
                            if let Some((nr, ng, nb)) = hex_to_rgb_u8(&norm) {
                                state.picked_rgb = [
                                    nr as f32 / 255.0,
                                    ng as f32 / 255.0,
                                    nb as f32 / 255.0,
                                ];
                                local.hex_input = norm.clone();
                                local.last_hex = norm.clone();
                                push_recent_color(&mut local.recent, &norm);
                                state.clipboard.write_text(&norm);
                                state.notify(&format!("Saved {norm}"));
                            }
                        } else {
                            local.hex_input = local.last_hex.clone();
                        }
                    }
                });

                if secondary_button(ui, "Save Swatch").clicked() {
                    let cur = local.last_hex.clone();
                    push_recent_color(&mut local.recent, &cur);
                    state.clipboard.write_text(&cur);
                    state.notify(&format!("Saved {cur} to recent colors"));
                }
            });
        });

        let r = (state.picked_rgb[0] * 255.0).round() as u8;
        let g = (state.picked_rgb[1] * 255.0).round() as u8;
        let b = (state.picked_rgb[2] * 255.0).round() as u8;
        let hex = format!("#{r:02X}{g:02X}{b:02X}");
        let rgb = format!("rgb({r}, {g}, {b})");
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let hsl = format!("hsl({h}, {s}%, {l}%)");
        let css_var = format!("--color-accent: {hex};");

        let lum = relative_luminance(r, g, b);
        let white_ratio = contrast_ratio(1.0, lum);
        let black_ratio = contrast_ratio(lum, 0.0);
        let swatch_color = Color32::from_rgb(r, g, b);

        ui.add_space(8.0);

        // Preview Swatch + WCAG Contrast + Copyable Formats
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                // Contrast preview card
                let (rect, _) = ui.allocate_exact_size(Vec2::new(152.0, 118.0), Sense::hover());
                ui.painter().rect(
                    rect,
                    Rounding::same(10.0),
                    swatch_color,
                    Stroke::new(1.0_f32, border_strong()),
                );
                ui.painter().text(
                    rect.left_top() + Vec2::new(10.0, 14.0),
                    Align2::LEFT_CENTER,
                    format!("White {white_ratio:.1}:1"),
                    FontId::proportional(11.5),
                    Color32::WHITE,
                );
                ui.painter().text(
                    rect.right_top() + Vec2::new(-10.0, 14.0),
                    Align2::RIGHT_CENTER,
                    wcag_badge(white_ratio),
                    FontId::monospace(10.5),
                    Color32::WHITE,
                );
                ui.painter().text(
                    rect.left_bottom() + Vec2::new(10.0, -14.0),
                    Align2::LEFT_CENTER,
                    format!("Black {black_ratio:.1}:1"),
                    FontId::proportional(11.5),
                    Color32::from_rgb(17, 17, 19),
                );
                ui.painter().text(
                    rect.right_bottom() + Vec2::new(-10.0, -14.0),
                    Align2::RIGHT_CENTER,
                    wcag_badge(black_ratio),
                    FontId::monospace(10.5),
                    Color32::from_rgb(17, 17, 19),
                );

                ui.add_space(10.0);

                ui.vertical(|ui| {
                    let rows = [
                        ("HEX", hex.as_str()),
                        ("RGB", rgb.as_str()),
                        ("HSL", hsl.as_str()),
                        ("CSS", css_var.as_str()),
                    ];
                    for (label, value) in rows {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                Vec2::new(36.0, 22.0),
                                egui::Label::new(
                                    RichText::new(label).size(11.5).color(text_muted()),
                                ),
                            );
                            ui.label(
                                RichText::new(value)
                                    .monospace()
                                    .strong()
                                    .size(12.0)
                                    .color(text_primary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if secondary_button(ui, "Copy").clicked() {
                                        state.clipboard.write_text(value);
                                        state.notify(&format!("Copied {value}"));
                                    }
                                },
                            );
                        });
                        ui.add_space(2.0);
                    }
                });
            });
        });

        ui.add_space(8.0);

        // Recent Colors Swatch History
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Recent Colors")
                        .size(12.0)
                        .strong()
                        .color(text_secondary()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !local.recent.is_empty() && danger_button(ui, "Clear").clicked() {
                        local.recent.clear();
                        save_recent_colors(&local.recent);
                        state.notify("Cleared recent colors");
                    }
                });
            });

            ui.add_space(6.0);

            if local.recent.is_empty() {
                ui.label(
                    RichText::new("Picked colors will appear here")
                        .size(11.5)
                        .color(text_muted()),
                );
            } else {
                let mut clicked_hex: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for swatch_hex in &local.recent {
                        let Some((sr, sg, sb)) = hex_to_rgb_u8(swatch_hex) else {
                            continue;
                        };
                        let is_selected = swatch_hex.eq_ignore_ascii_case(&hex);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::click());
                        let stroke = if is_selected {
                            Stroke::new(2.0_f32, Color32::WHITE)
                        } else if resp.hovered() {
                            Stroke::new(1.5_f32, border_strong())
                        } else {
                            Stroke::new(1.0_f32, border_subtle())
                        };
                        ui.painter().rect(
                            rect,
                            Rounding::same(6.0),
                            Color32::from_rgb(sr, sg, sb),
                            stroke,
                        );
                        if resp
                            .on_hover_text(format!("Select & copy {swatch_hex}"))
                            .clicked()
                        {
                            clicked_hex = Some(swatch_hex.clone());
                        }
                    }
                });

                if let Some(selected) = clicked_hex {
                    if let Some((sr, sg, sb)) = hex_to_rgb_u8(&selected) {
                        state.picked_rgb = [
                            sr as f32 / 255.0,
                            sg as f32 / 255.0,
                            sb as f32 / 255.0,
                        ];
                        local.last_hex = selected.clone();
                        local.hex_input = selected.clone();
                        state.clipboard.write_text(&selected);
                        state.notify(&format!("Copied {selected}"));
                    }
                }
            }
        });
    }

    fn render_mini_detail(&self, ui: &mut Ui, state: &mut HubState) {
        let mut local = picker_state().lock().unwrap();
        tick_eyedropper(ui.ctx(), &mut local, state);

        let r = (state.picked_rgb[0] * 255.0).round() as u8;
        let g = (state.picked_rgb[1] * 255.0).round() as u8;
        let b = (state.picked_rgb[2] * 255.0).round() as u8;
        let short_hex = format!("{r:02X}{g:02X}{b:02X}");
        let color = Color32::from_rgb(r, g, b);

        ui.vertical_centered(|ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(18.0_f32, 18.0_f32), Sense::click());
            ui.painter().rect(
                rect,
                Rounding::same(4.0_f32),
                color,
                Stroke::new(
                    1.0_f32,
                    if local.eyedropper_active {
                        Color32::WHITE
                    } else {
                        border_strong()
                    },
                ),
            );
            if resp
                .on_hover_text(if local.eyedropper_active {
                    "Click anywhere on screen to pick (Esc cancels)".to_string()
                } else {
                    format!("Pick from screen (current: #{short_hex})")
                })
                .clicked()
            {
                if local.eyedropper_active {
                    win_eyedropper::cancel();
                    local.eyedropper_active = false;
                } else {
                    local.eyedropper_active = true;
                    win_eyedropper::start();
                }
            }
            ui.label(
                RichText::new(short_hex)
                    .size(9.0_f32)
                    .monospace()
                    .color(text_primary()),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_to_hsl_known_values() {
        assert_eq!(rgb_to_hsl(255, 0, 0), (0, 100, 50));
        assert_eq!(rgb_to_hsl(0, 255, 0), (120, 100, 50));
        assert_eq!(rgb_to_hsl(0, 0, 255), (240, 100, 50));
        assert_eq!(rgb_to_hsl(255, 255, 255), (0, 0, 100));
        assert_eq!(rgb_to_hsl(0, 0, 0), (0, 0, 0));
    }

    #[test]
    fn wcag_contrast_white_black() {
        let lum_white = relative_luminance(255, 255, 255);
        let lum_black = relative_luminance(0, 0, 0);
        let ratio = contrast_ratio(lum_white, lum_black);
        assert!((ratio - 21.0).abs() < 0.01);
        assert_eq!(wcag_badge(ratio), "AAA");
        assert_eq!(wcag_badge(4.6), "AA");
        assert_eq!(wcag_badge(3.2), "AA18");
        assert_eq!(wcag_badge(2.0), "Fail");
    }
}
