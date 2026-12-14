use super::{AladenHubApp, DockSide, FontStyle};
use eframe::egui::{self, Vec2};
use std::time::Instant;

pub(super) struct WindowAnim {
    pub(super) from_pos: egui::Pos2,
    pub(super) to_pos: egui::Pos2,
    pub(super) from_size: Vec2,
    pub(super) to_size: Vec2,
    pub(super) started_at: Instant,
    pub(super) duration_secs: f32,
    pub(super) set_mini_on_end: Option<bool>,
}

#[cfg(windows)]
pub(super) fn apply_native_window_shadow() {
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attr: u32,
            val: *const i32,
            size: u32,
        ) -> i32;
    }

    let title: Vec<u16> = "Aladen Hub (Rust)\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd == 0 {
            return;
        }
        // Enable non-client DWM rendering & extend 1px frame so Windows renders a real drop shadow
        let ncrp_enabled: i32 = 2; // DWMNCRP_ENABLED
        let _ = DwmSetWindowAttribute(hwnd, 2, &ncrp_enabled, 4);
        let margins = Margins {
            left: 1,
            right: 1,
            top: 1,
            bottom: 1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        // Windows 11 rounded shadow corners (harmlessly ignored on Windows 10)
        let round_pref: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(hwnd, 33, &round_pref, 4);
        // Windows 11 immersive dark mode + Acrylic backdrop for translucent glass chrome
        let dark_mode: i32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, 20, &dark_mode, 4);
        let backdrop_acrylic: i32 = 3; // DWMSBT_TRANSIENTWINDOW (Acrylic)
        let _ = DwmSetWindowAttribute(hwnd, 38, &backdrop_acrylic, 4);
    }
}

#[cfg(not(windows))]
pub(super) fn apply_native_window_shadow() {}

pub(super) fn configure_system_fonts(ctx: &egui::Context, font_style: FontStyle) {
    let mut fonts = egui::FontDefinitions::default();

    // Exact same primary fonts as aladen-hub-main (Inter + JetBrains Mono)
    fonts.font_data.insert(
        "inter".to_string(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Inter.ttf")),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_string(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono.ttf")),
    );

    let candidates = [
        ("win_segoeui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("win_leelawui", r"C:\Windows\Fonts\LeelawUI.ttf"),
        ("win_tahoma", r"C:\Windows\Fonts\tahoma.ttf"),
        ("win_seguisym", r"C:\Windows\Fonts\seguisym.ttf"),
        ("win_consola", r"C:\Windows\Fonts\consola.ttf"),
    ];

    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_string(), egui::FontData::from_owned(bytes));
        }
    }

    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        let preferred: &[&str] = match font_style {
            FontStyle::Inter => &["inter", "win_segoeui", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::System => &["win_segoeui", "inter", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::Mono => &["jetbrains_mono", "win_consola", "win_leelawui", "win_tahoma", "win_seguisym"],
            FontStyle::Classic => &["win_tahoma", "win_segoeui", "win_leelawui", "inter", "win_seguisym"],
        };
        let mut order = Vec::new();
        for key in preferred {
            if fonts.font_data.contains_key(*key) {
                order.push((*key).to_string());
            }
        }
        order.append(prop);
        *prop = order;
    }

    if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        let preferred: &[&str] = match font_style {
            FontStyle::System | FontStyle::Classic => {
                &["win_consola", "jetbrains_mono", "win_leelawui", "win_tahoma", "win_seguisym"]
            }
            FontStyle::Inter | FontStyle::Mono => {
                &["jetbrains_mono", "win_consola", "win_leelawui", "win_tahoma", "win_seguisym"]
            }
        };
        let mut order = Vec::new();
        for key in preferred {
            if fonts.font_data.contains_key(*key) {
                order.push((*key).to_string());
            }
        }
        order.append(mono);
        *mono = order;
    }

    ctx.set_fonts(fonts);
}


impl AladenHubApp {
    pub(super) fn start_window_anim(
        &mut self,
        ctx: &egui::Context,
        from_pos: egui::Pos2,
        from_size: Vec2,
        to_pos: egui::Pos2,
        to_size: Vec2,
        duration_ms: f32,
        set_mini_on_end: Option<bool>,
    ) {
        if self.state.reduce_motion {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(to_pos));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(to_size));
            if let Some(m) = set_mini_on_end {
                self.state.mini_mode = m;
            }
            self.window_anim = None;
            return;
        }
        let scaled_ms = duration_ms * self.state.anim_speed.multiplier();
        self.window_anim = Some(WindowAnim {
            from_pos,
            to_pos,
            from_size,
            to_size,
            started_at: Instant::now(),
            duration_secs: (scaled_ms / 1000.0_f32).max(0.01_f32),
            set_mini_on_end,
        });
    }

    pub(super) fn tick_window_anim(&mut self, ctx: &egui::Context) {
        let Some(anim) = self.window_anim.as_ref() else {
            return;
        };
        let t = (anim.started_at.elapsed().as_secs_f32() / anim.duration_secs).clamp(0.0_f32, 1.0_f32);
        // Quartic ease-out for silky deceleration into the target position/size
        let eased = 1.0_f32 - (1.0_f32 - t).powi(4);
        let pos = anim.from_pos.lerp(anim.to_pos, eased);
        let size = anim.from_size + (anim.to_size - anim.from_size) * eased;
        let size_changed = (anim.to_size - anim.from_size).length_sq() > 0.25_f32;
        let done = t >= 1.0_f32;
        let finish_mini = anim.set_mini_on_end;

        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        if size_changed || done {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }

        if done {
            if let Some(m) = finish_mini {
                self.state.mini_mode = m;
            }
            self.window_anim = None;
        } else {
            ctx.request_repaint();
        }
    }

    pub(super) fn effective_mini_side(&self) -> DockSide {
        self.mini_side.unwrap_or(self.state.dock_side)
    }

    pub(super) fn mini_bar_size(&self, monitor_size: Option<Vec2>) -> Vec2 {
        if self.effective_mini_side().is_horizontal() {
            let max_w = monitor_size
                .map(|m| (m.x - 16.0_f32).max(260.0_f32))
                .unwrap_or(540.0_f32);
            Vec2::new(540.0_f32.min(max_w), 64.0_f32)
        } else {
            Vec2::new(64.0_f32, 540.0_f32)
        }
    }

    pub(super) fn hidden_edge_pos(
        &self,
        mon: Vec2,
        anchor: egui::Pos2,
        mini_sz: Vec2,
        peek: bool,
    ) -> egui::Pos2 {
        let lip = if peek { 28.0_f32 } else { 12.0_f32 };
        match self.effective_mini_side() {
            DockSide::Left => {
                let y = anchor.y.clamp(8.0_f32, (mon.y - mini_sz.y - 8.0_f32).max(8.0_f32));
                egui::pos2(-(mini_sz.x - lip), y)
            }
            DockSide::Right => {
                let y = anchor.y.clamp(8.0_f32, (mon.y - mini_sz.y - 8.0_f32).max(8.0_f32));
                egui::pos2(mon.x - lip, y)
            }
            DockSide::Top => {
                let x = anchor.x.clamp(8.0_f32, (mon.x - mini_sz.x - 8.0_f32).max(8.0_f32));
                egui::pos2(x, -(mini_sz.y - lip))
            }
            DockSide::Bottom => {
                let x = anchor.x.clamp(8.0_f32, (mon.x - mini_sz.x - 8.0_f32).max(8.0_f32));
                egui::pos2(x, mon.y - lip)
            }
        }
    }

    pub(super) fn hide_mini_to_edge(&mut self, ctx: &egui::Context) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        let mini_sz = self.mini_bar_size(monitor_size);
        let anchor = outer_rect
            .map(|r| r.min)
            .or(self.mini_anchor_pos)
            .unwrap_or(egui::pos2(100.0_f32, 100.0_f32));
        self.mini_anchor_pos = Some(anchor);
        self.state.mini_hidden = true;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let target = self.hidden_edge_pos(mon, anchor, mini_sz, false);
            self.start_window_anim(ctx, r.min, r.size(), target, mini_sz, 210.0_f32, None);
            ctx.request_repaint();
        }
    }

    pub(super) fn show_mini_from_edge(&mut self, ctx: &egui::Context) {
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.collapse_to_mini(ctx);
    }

    fn collapse_to_mini(&mut self, ctx: &egui::Context) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        if !self.state.mini_mode {
            if let Some(r) = outer_rect {
                if r.width() >= 400.0_f32 && r.height() >= 320.0_f32 {
                    self.prev_full_pos = Some(r.min);
                    self.prev_full_size = r.size();
                }
            }
        }
        // Switch to mini_mode immediately so egui renders the lightweight mini bar
        // instead of re-laying out the full HUD at every intermediate shrinking frame.
        self.state.mini_mode = true;
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        let target_size = self.mini_bar_size(monitor_size);
        let mini_w = target_size.x;
        let mini_h = target_size.y;

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let ref_center = self
                .mini_anchor_pos
                .take()
                .map(|p| p + target_size * 0.5_f32)
                .unwrap_or_else(|| r.center());
            let target_pos = match self.effective_mini_side() {
                DockSide::Left => {
                    let y = (ref_center.y - mini_h * 0.5_f32)
                        .clamp(8.0_f32, (mon.y - mini_h - 8.0_f32).max(8.0_f32));
                    egui::pos2(6.0_f32, y)
                }
                DockSide::Right => {
                    let y = (ref_center.y - mini_h * 0.5_f32)
                        .clamp(8.0_f32, (mon.y - mini_h - 8.0_f32).max(8.0_f32));
                    egui::pos2((mon.x - mini_w - 6.0_f32).max(6.0_f32), y)
                }
                DockSide::Top => {
                    let x = (ref_center.x - mini_w * 0.5_f32)
                        .clamp(8.0_f32, (mon.x - mini_w - 8.0_f32).max(8.0_f32));
                    egui::pos2(x, 6.0_f32)
                }
                DockSide::Bottom => {
                    let x = (ref_center.x - mini_w * 0.5_f32)
                        .clamp(8.0_f32, (mon.x - mini_w - 8.0_f32).max(8.0_f32));
                    egui::pos2(x, (mon.y - mini_h - 52.0_f32).max(8.0_f32))
                }
            };
            self.start_window_anim(ctx, r.min, r.size(), target_pos, target_size, 260.0_f32, None);
            ctx.request_repaint();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target_size));
        }
    }

    fn expand_to_full(&mut self, ctx: &egui::Context, drop_pos: Option<egui::Pos2>) {
        let (outer_rect, monitor_size) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size)
        });
        self.state.mini_mode = false;
        self.state.mini_hidden = false;
        self.mini_peeking = false;
        self.drag_grab_local = None;
        self.mini_drag_start = None;

        let target_size = Vec2::new(
            self.prev_full_size.x.max(760.0_f32),
            self.prev_full_size.y.max(540.0_f32),
        );

        if let (Some(r), Some(mon)) = (outer_rect, monitor_size) {
            let max_x = (mon.x - target_size.x - 8.0_f32).max(8.0_f32);
            let max_y = (mon.y - target_size.y - 8.0_f32).max(8.0_f32);
            let desired = if let Some(p) = drop_pos {
                p
            } else if let Some(prev) = self.prev_full_pos {
                prev
            } else {
                match self.effective_mini_side() {
                    DockSide::Left => egui::pos2(10.0_f32, r.center().y - target_size.y * 0.5_f32),
                    DockSide::Right => egui::pos2(max_x, r.center().y - target_size.y * 0.5_f32),
                    DockSide::Top => egui::pos2(r.center().x - target_size.x * 0.5_f32, 10.0_f32),
                    DockSide::Bottom => egui::pos2(r.center().x - target_size.x * 0.5_f32, max_y),
                }
            };
            self.mini_side = None;
            let clamped = egui::pos2(
                desired.x.clamp(8.0_f32, max_x),
                desired.y.clamp(8.0_f32, max_y),
            );
            self.start_window_anim(ctx, r.min, r.size(), clamped, target_size, 250.0_f32, None);
            ctx.request_repaint();
        } else {
            self.mini_side = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target_size));
        }
    }

    pub(super) fn toggle_mini_mode(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode {
            self.expand_to_full(ctx, None);
        } else {
            self.collapse_to_mini(ctx);
        }
    }

    pub(super) fn handle_frameless_resize(&mut self, ctx: &egui::Context) {
        if self.state.mini_mode || self.window_anim.is_some() || self.drag_grab_local.is_some() {
            return;
        }
        let screen = ctx.screen_rect();
        if screen.width() >= 520.0_f32 && screen.height() >= 360.0_f32 {
            self.prev_full_size = screen.size();
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };

        let edge = 6.0_f32;
        let corner = 12.0_f32;
        let left = pos.x <= screen.left() + edge;
        let right = pos.x >= screen.right() - edge;
        let top = pos.y <= screen.top() + edge;
        let bottom = pos.y >= screen.bottom() - edge;

        let dir = if (pos.x <= screen.left() + corner && pos.y <= screen.top() + corner)
            && (left || top)
        {
            Some(egui::ResizeDirection::NorthWest)
        } else if (pos.x >= screen.right() - corner && pos.y <= screen.top() + corner)
            && (right || top)
        {
            Some(egui::ResizeDirection::NorthEast)
        } else if (pos.x <= screen.left() + corner && pos.y >= screen.bottom() - corner)
            && (left || bottom)
        {
            Some(egui::ResizeDirection::SouthWest)
        } else if (pos.x >= screen.right() - corner && pos.y >= screen.bottom() - corner)
            && (right || bottom)
        {
            Some(egui::ResizeDirection::SouthEast)
        } else if left {
            Some(egui::ResizeDirection::West)
        } else if right {
            Some(egui::ResizeDirection::East)
        } else if top {
            Some(egui::ResizeDirection::North)
        } else if bottom {
            Some(egui::ResizeDirection::South)
        } else {
            None
        };

        let Some(dir) = dir else {
            return;
        };

        let cursor = match dir {
            egui::ResizeDirection::North | egui::ResizeDirection::South => {
                egui::CursorIcon::ResizeVertical
            }
            egui::ResizeDirection::East | egui::ResizeDirection::West => {
                egui::CursorIcon::ResizeHorizontal
            }
            egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                egui::CursorIcon::ResizeNwSe
            }
            egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                egui::CursorIcon::ResizeNeSw
            }
        };
        ctx.set_cursor_icon(cursor);

        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }

    /// Oscillation-free software drag using invariant screen cursor = outer_rect.min + pointer_local.
    pub(super) fn handle_manual_drag(&mut self, ctx: &egui::Context, resp: &egui::Response, is_mini: bool) {
        if self.window_anim.is_some() {
            return;
        }
        let (outer_rect, monitor_size, pointer_local) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.outer_rect, vp.monitor_size, i.pointer.interact_pos())
        });
        let Some(rect) = outer_rect else {
            return;
        };

        if resp.drag_started() {
            if let Some(p) = pointer_local {
                let screen = ctx.screen_rect();
                let on_resize_edge = !is_mini
                    && (p.y <= screen.top() + 6.0_f32
                        || p.x <= screen.left() + 6.0_f32
                        || p.x >= screen.right() - 6.0_f32);
                if !on_resize_edge {
                    self.drag_grab_local = Some(p.to_vec2());
                    self.drag_start_win_pos = Some(rect.min);
                }
            }
            if is_mini {
                self.mini_drag_start = Some(rect.min);
            }
        }

        if resp.dragged() {
            if let (Some(grab), Some(p)) = (self.drag_grab_local, pointer_local) {
                // screen_cursor = rect.min + p.to_vec2() is invariant to window movement
                let target_pos = rect.min + p.to_vec2() - grab;
                if (target_pos - rect.min).length_sq() >= 0.5_f32 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(target_pos));
                }

                if is_mini {
                    if let Some(start) = self.mini_drag_start {
                        let pull = match self.effective_mini_side() {
                            DockSide::Left => target_pos.x - start.x,
                            DockSide::Right => start.x - target_pos.x,
                            DockSide::Top => target_pos.y - start.y,
                            DockSide::Bottom => start.y - target_pos.y,
                        };
                        if pull >= 90.0_f32 {
                            self.expand_to_full(ctx, Some(target_pos));
                            return;
                        }
                    }
                }
            }
        }

        if resp.drag_stopped() {
            let was_dragging = self.drag_grab_local.take().is_some();
            let moved_dist = self
                .drag_start_win_pos
                .take()
                .map(|start| (rect.min - start).length())
                .unwrap_or(0.0_f32);
            if !was_dragging {
                self.mini_drag_start = None;
                return;
            }
            if is_mini {
                self.mini_drag_start = None;
                if let Some(mon) = monitor_size {
                    let c = rect.center();
                    let edges = [
                        (c.x, DockSide::Left),
                        ((mon.x - c.x).max(0.0_f32), DockSide::Right),
                        (c.y, DockSide::Top),
                        ((mon.y - c.y).max(0.0_f32), DockSide::Bottom),
                    ];
                    let next_side = edges
                        .into_iter()
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, side)| side)
                        .unwrap_or_else(|| self.effective_mini_side());
                    self.mini_side = Some(next_side);
                    if !self.state.dock_side_locked && self.state.dock_side != next_side {
                        self.state.dock_side = next_side;
                        self.state.save_settings();
                    }
                    self.collapse_to_mini(ctx);
                }
            } else if moved_dist >= 10.0_f32 {
                if let Some(mon) = monitor_size {
                    let snapped = if rect.left() <= 28.0_f32 {
                        Some(DockSide::Left)
                    } else if rect.right() >= mon.x - 28.0_f32 {
                        Some(DockSide::Right)
                    } else if rect.top() <= 28.0_f32 {
                        Some(DockSide::Top)
                    } else if rect.bottom() >= mon.y - 60.0_f32 {
                        Some(DockSide::Bottom)
                    } else {
                        None
                    };
                    if let Some(side) = snapped {
                        self.mini_side = Some(side);
                        if !self.state.dock_side_locked && self.state.dock_side != side {
                            self.state.dock_side = side;
                            self.state.save_settings();
                        }
                        self.collapse_to_mini(ctx);
                    }
                }
            }
        }
    }

}