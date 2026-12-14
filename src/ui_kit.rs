use crate::module_api::BadgeTone;
use egui::{Color32, Margin, RichText, Rounding, Stroke, Ui, Vec2};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

// Exact aladen-hub-main (index.css) neutral charcoal/zinc dark-glass palette
#[allow(dead_code)]
pub const BG_PRIMARY: Color32 = Color32::from_rgb(22, 24, 29);       // rgb(22, 24, 29)
#[allow(dead_code)]
pub const BG_CHROME: Color32 = Color32::from_rgb(25, 27, 33);        // rgba(255,255,255,0.02) over primary
#[allow(dead_code)]
pub const BG_SURFACE: Color32 = Color32::from_rgb(33, 36, 43);       // rgba(255,255,255,0.065)
#[allow(dead_code)]
pub const BG_ELEVATED: Color32 = Color32::from_rgb(32, 35, 42);      // #20232a
#[allow(dead_code)]
pub const BG_INPUT: Color32 = Color32::from_rgb(28, 30, 36);         // rgba(255,255,255,0.04)
#[allow(dead_code)]
pub const BG_HOVER: Color32 = Color32::from_rgb(44, 47, 56);         // rgba(255,255,255,0.12)
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 51, 60);    // rgba(255,255,255,0.12)
#[allow(dead_code)]
pub const BORDER_STRONG: Color32 = Color32::from_rgb(72, 76, 87);    // rgba(255,255,255,0.24)

// Default JS accent: #60a5fa (Sky Blue)
#[allow(dead_code)]
pub const ACCENT: Color32 = Color32::from_rgb(96, 165, 250);
pub const ACCENT_BG: Color32 = Color32::from_rgba_premultiplied(24, 38, 56, 230);

// Crisp white primary button matching --btn-primary-bg: #f4f5f7 / --btn-primary-text: #09090b
pub const BTN_PRIMARY_BG: Color32 = Color32::from_rgb(244, 245, 247);
pub const BTN_PRIMARY_TEXT: Color32 = Color32::from_rgb(9, 9, 11);

#[allow(dead_code)]
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 245, 247);  // #f4f5f7
#[allow(dead_code)]
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(212, 212, 216);// #d4d4d8
#[allow(dead_code)]
pub const TEXT_MUTED: Color32 = Color32::from_rgb(156, 163, 175);

pub const STATUS_SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);  // #22c55e
#[allow(dead_code)]
pub const STATUS_SUCCESS_BG: Color32 = Color32::from_rgba_premultiplied(16, 48, 32, 220);
pub const STATUS_WARNING: Color32 = Color32::from_rgb(245, 158, 11); // #f59e0b
pub const STATUS_DANGER: Color32 = Color32::from_rgb(239, 68, 68);   // #ef4444
pub const STATUS_DANGER_BG: Color32 = Color32::from_rgba_premultiplied(54, 24, 28, 220);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AccentTheme {
    Blue,
    Indigo,
    Emerald,
    Rose,
    Amber,
}

impl AccentTheme {
    pub const ALL: [AccentTheme; 5] = [
        AccentTheme::Blue,
        AccentTheme::Indigo,
        AccentTheme::Emerald,
        AccentTheme::Rose,
        AccentTheme::Amber,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AccentTheme::Blue => "Sky Blue",
            AccentTheme::Indigo => "Indigo",
            AccentTheme::Emerald => "Emerald",
            AccentTheme::Rose => "Rose",
            AccentTheme::Amber => "Amber",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            AccentTheme::Blue => Color32::from_rgb(96, 165, 250),
            AccentTheme::Indigo => Color32::from_rgb(99, 102, 241),
            AccentTheme::Emerald => Color32::from_rgb(34, 197, 94),
            AccentTheme::Rose => Color32::from_rgb(244, 63, 94),
            AccentTheme::Amber => Color32::from_rgb(245, 158, 11),
        }
    }

    pub fn hover(self) -> Color32 {
        self.accent()
    }

    pub fn bg(self) -> Color32 {
        self.accent_bg()
    }

    pub fn border_soft(self) -> Color32 {
        self.accent_border()
    }

    pub fn accent_bg(self) -> Color32 {
        let c = self.accent();
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 36)
    }

    pub fn accent_border(self) -> Color32 {
        let c = self.accent();
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 95)
    }

    fn to_u8(self) -> u8 {
        match self {
            AccentTheme::Blue => 0,
            AccentTheme::Indigo => 1,
            AccentTheme::Emerald => 2,
            AccentTheme::Rose => 3,
            AccentTheme::Amber => 4,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => AccentTheme::Indigo,
            2 => AccentTheme::Emerald,
            3 => AccentTheme::Rose,
            4 => AccentTheme::Amber,
            _ => AccentTheme::Blue,
        }
    }
}

static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0); // Default: Blue (#60a5fa) matching JS
static CUSTOM_ACCENT_PACKED: AtomicU32 = AtomicU32::new(0); // 0 = preset, 0x01RRGGBB = custom
static BASE_BG_PACKED: AtomicU32 = AtomicU32::new(0x0016_181D); // Default: #16181D

pub fn current_accent_theme() -> AccentTheme {
    AccentTheme::from_u8(ACTIVE_THEME.load(Ordering::Relaxed))
}

pub fn set_accent_theme(theme: AccentTheme) {
    ACTIVE_THEME.store(theme.to_u8(), Ordering::Relaxed);
}

pub fn set_custom_accent(rgb: Option<[u8; 3]>) {
    let packed = match rgb {
        Some([r, g, b]) => 0x0100_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32),
        None => 0,
    };
    CUSTOM_ACCENT_PACKED.store(packed, Ordering::Relaxed);
}

pub fn set_theme_bg(rgb: [u8; 3]) {
    let packed = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
    BASE_BG_PACKED.store(packed, Ordering::Relaxed);
}

pub fn active_accent() -> Color32 {
    let packed = CUSTOM_ACCENT_PACKED.load(Ordering::Relaxed);
    if (packed & 0x0100_0000) != 0 {
        Color32::from_rgb(
            ((packed >> 16) & 0xFF) as u8,
            ((packed >> 8) & 0xFF) as u8,
            (packed & 0xFF) as u8,
        )
    } else {
        current_accent_theme().accent()
    }
}

pub fn active_accent_bg() -> Color32 {
    let c = active_accent();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 36)
}

pub fn active_accent_border() -> Color32 {
    let c = active_accent();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 95)
}

fn shift_rgb(c: Color32, delta: i16) -> Color32 {
    let clamp = |v: u8| ((v as i16 + delta).clamp(0, 255)) as u8;
    Color32::from_rgb(clamp(c.r()), clamp(c.g()), clamp(c.b()))
}

pub fn bg_primary() -> Color32 {
    let packed = BASE_BG_PACKED.load(Ordering::Relaxed);
    Color32::from_rgb(
        ((packed >> 16) & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        (packed & 0xFF) as u8,
    )
}

fn is_light_base(c: Color32) -> bool {
    relative_luminance(c) > 0.179_f32
}

/// WCAG 2.1 relative luminance in `[0.0, 1.0]`.
pub fn relative_luminance(c: Color32) -> f32 {
    let lin = |ch: u8| {
        let s = ch as f32 / 255.0_f32;
        if s <= 0.03928_f32 {
            s / 12.92_f32
        } else {
            ((s + 0.055_f32) / 1.055_f32).powf(2.4_f32)
        }
    };
    0.2126_f32 * lin(c.r()) + 0.7152_f32 * lin(c.g()) + 0.0722_f32 * lin(c.b())
}

/// WCAG contrast ratio in `[1.0, 21.0]`.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05_f32) / (lo + 0.05_f32)
}

/// Automatically picks high-contrast foreground text color (`#F4F5F7` / `#FFFFFF` or `#09090B`)
/// that never blends into `bg`.
pub fn auto_text_color(bg: Color32) -> Color32 {
    let dark_fg = Color32::from_rgb(9, 9, 11);
    let soft_light = Color32::from_rgb(244, 245, 247);
    let c_soft = contrast_ratio(soft_light, bg);
    let c_dark = contrast_ratio(dark_fg, bg);
    if c_soft >= c_dark {
        if c_soft < 4.5_f32 {
            Color32::WHITE
        } else {
            soft_light
        }
    } else {
        dark_fg
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0_f32, 1.0_f32);
    let mix = |x: u8, y: u8| ((x as f32) + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub fn text_primary() -> Color32 {
    auto_text_color(bg_primary())
}

pub fn text_secondary() -> Color32 {
    let base = bg_primary();
    lerp_color(auto_text_color(base), base, 0.18_f32)
}

pub fn text_muted() -> Color32 {
    let base = bg_primary();
    let fg = auto_text_color(base);
    // Step down subtly while keeping >= 4.5:1 contrast when possible
    let candidate = lerp_color(fg, base, 0.36_f32);
    if contrast_ratio(candidate, base) >= 4.5_f32 {
        candidate
    } else {
        lerp_color(fg, base, 0.22_f32)
    }
}

pub fn bg_chrome() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -6 } else { 3 })
}

pub fn bg_surface() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -14 } else { 11 })
}

pub fn bg_elevated() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -12 } else { 10 })
}

pub fn bg_input() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -8 } else { 6 })
}

pub fn bg_hover() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -24 } else { 22 })
}

pub fn border_subtle() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -30 } else { 26 })
}

pub fn border_strong() -> Color32 {
    let p = bg_primary();
    shift_rgb(p, if is_light_base(p) { -52 } else { 50 })
}

pub fn badge_colors(tone: BadgeTone) -> (Color32, Color32) {
    match tone {
        BadgeTone::Accent => (active_accent_bg(), active_accent()),
        BadgeTone::Success => (
            Color32::from_rgba_unmultiplied(34, 197, 94, 36),
            STATUS_SUCCESS,
        ),
        BadgeTone::Warning => (
            Color32::from_rgba_unmultiplied(245, 158, 11, 36),
            STATUS_WARNING,
        ),
        BadgeTone::Danger => (STATUS_DANGER_BG, STATUS_DANGER),
    }
}

pub fn apply_hud_style(ctx: &egui::Context) {
    apply_hud_style_with_theme(ctx, current_accent_theme());
}

pub fn apply_hud_style_with_theme(ctx: &egui::Context, theme: AccentTheme) {
    set_accent_theme(theme);
    let accent = active_accent();
    let accent_bg = active_accent_bg();
    let base = bg_primary();
    let light = is_light_base(base);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0_f32, 6.0_f32);
    style.spacing.button_padding = Vec2::new(10.0_f32, 5.0_f32);
    style.spacing.window_margin = Margin::same(10.0_f32);
    style.spacing.scroll.bar_width = 5.0_f32;
    style.spacing.scroll.floating = true;

    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.dark_mode = !light;
    let fg_primary = text_primary();
    let fg_secondary = text_secondary();
    visuals.override_text_color = Some(fg_primary);
    visuals.window_fill = base;
    visuals.panel_fill = base;
    visuals.faint_bg_color = bg_surface();
    visuals.extreme_bg_color = bg_input();
    visuals.code_bg_color = bg_input();
    visuals.window_stroke = Stroke::new(1.0_f32, border_strong());
    visuals.window_rounding = Rounding::same(12.0_f32);
    visuals.menu_rounding = Rounding::same(8.0_f32);
    visuals.hyperlink_color = accent;
    visuals.warn_fg_color = STATUS_WARNING;
    visuals.error_fg_color = STATUS_DANGER;

    visuals.selection = egui::style::Selection {
        bg_fill: accent_bg,
        stroke: Stroke::new(1.0_f32, accent),
    };

    let widget_rounding = Rounding::same(7.0_f32);

    visuals.widgets.noninteractive.bg_fill = bg_surface();
    visuals.widgets.noninteractive.weak_bg_fill = bg_chrome();
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border_subtle());
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, fg_secondary);
    visuals.widgets.noninteractive.rounding = widget_rounding;

    visuals.widgets.inactive.bg_fill = bg_surface();
    visuals.widgets.inactive.weak_bg_fill = bg_surface();
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border_subtle());
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, fg_primary);
    visuals.widgets.inactive.rounding = widget_rounding;

    visuals.widgets.hovered.bg_fill = bg_hover();
    visuals.widgets.hovered.weak_bg_fill = bg_hover();
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, border_strong());
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, auto_text_color(bg_hover()));
    visuals.widgets.hovered.rounding = widget_rounding;
    visuals.widgets.hovered.expansion = 0.0_f32;

    visuals.widgets.active.bg_fill = accent_bg;
    visuals.widgets.active.weak_bg_fill = accent_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, fg_primary);
    visuals.widgets.active.rounding = widget_rounding;
    visuals.widgets.active.expansion = 0.0_f32;

    visuals.widgets.open.bg_fill = bg_elevated();
    visuals.widgets.open.weak_bg_fill = bg_elevated();
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.rounding = widget_rounding;

    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(13.0_f32, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(12.5_f32, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(12.0_f32, egui::FontFamily::Monospace),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(15.5_f32, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.0_f32, egui::FontFamily::Proportional),
    );

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn bar_color(pct: f32) -> Color32 {
    if pct >= 85.0_f32 {
        STATUS_DANGER
    } else if pct >= 65.0_f32 {
        STATUS_WARNING
    } else {
        active_accent()
    }
}

pub fn surface_card<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let resp = egui::Frame::none()
        .fill(bg_surface())
        .stroke(Stroke::new(1.0_f32, border_subtle()))
        .rounding(Rounding::same(10.0_f32))
        .inner_margin(Margin::same(12.0_f32))
        .show(ui, add_contents);
    paint_card_top_highlight(ui, resp.response.rect, 16);
    resp
}

pub fn highlighted_card<R>(
    ui: &mut Ui,
    active: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let resp = egui::Frame::none()
        .fill(if active { active_accent_bg() } else { bg_surface() })
        .stroke(Stroke::new(
            1.0_f32,
            if active { active_accent_border() } else { border_subtle() },
        ))
        .rounding(Rounding::same(10.0_f32))
        .inner_margin(Margin::same(10.0_f32))
        .show(ui, add_contents);
    paint_card_top_highlight(ui, resp.response.rect, if active { 26 } else { 16 });
    resp
}

fn paint_card_top_highlight(ui: &Ui, rect: egui::Rect, alpha: u8) {
    if rect.width() > 24.0_f32 {
        ui.painter().hline(
            (rect.left() + 10.0_f32)..=(rect.right() - 10.0_f32),
            rect.top() + 1.0_f32,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, alpha)),
        );
    }
}

pub fn colored_progress(ui: &mut Ui, pct: f32) {
    let frac = (pct / 100.0_f32).clamp(0.0_f32, 1.0_f32);
    let fill = bar_color(pct);
    ui.add(egui::ProgressBar::new(frac).fill(fill).desired_height(5.0_f32));
}

pub fn pill_badge(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(99.0_f32))
        .inner_margin(Margin::symmetric(7.0_f32, 2.0_f32))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(10.5_f32).strong().color(fg));
        });
}

pub fn segmented_tab(ui: &mut Ui, active: bool, label: &str) -> egui::Response {
    let accent = active_accent();
    let fill = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44)
    } else {
        bg_input()
    };
    let stroke_col = if active { accent } else { border_subtle() };
    let text = if active {
        RichText::new(label).size(11.5_f32).strong().color(text_primary())
    } else {
        RichText::new(label).size(11.5_f32).color(text_muted())
    };
    let btn = egui::Button::new(text)
        .fill(fill)
        .stroke(Stroke::new(if active { 1.2_f32 } else { 1.0_f32 }, stroke_col))
        .rounding(Rounding::same(99.0_f32))
        .min_size(Vec2::new(0.0_f32, 25.0_f32));
    let resp = ui.add(btn);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn input_shell<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::none()
        .fill(bg_input())
        .stroke(Stroke::new(1.0_f32, border_subtle()))
        .rounding(Rounding::same(8.0_f32))
        .inner_margin(Margin::symmetric(10.0_f32, 6.0_f32))
        .show(ui, add_contents)
}

pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let accent = active_accent();
    let fg = auto_text_color(accent);
    let btn = egui::Button::new(RichText::new(label).size(12.0_f32).strong().color(fg))
        .fill(accent)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)))
        .rounding(Rounding::same(9.0_f32))
        .min_size(Vec2::new(0.0_f32, 26.0_f32));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn code_block_frame<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::none()
        .fill(Color32::from_rgb(16, 18, 22))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(8.0_f32))
        .inner_margin(Margin::same(10.0_f32))
        .show(ui, add_contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_text_color_maintains_high_contrast() {
        for bg in [
            Color32::from_rgb(22, 24, 29),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(250, 204, 21),
            Color32::from_rgb(15, 23, 42),
            Color32::from_rgb(120, 120, 120),
        ] {
            let fg = auto_text_color(bg);
            assert!(
                contrast_ratio(fg, bg) >= 4.5_f32,
                "low contrast for bg {:?} and fg {:?}",
                bg,
                fg
            );
        }
    }
}
