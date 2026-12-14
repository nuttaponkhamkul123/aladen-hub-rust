use egui::{Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

/// Paint crisp Lucide-style 1.5px monochrome vector icons for modules and header buttons.
pub fn draw_icon(painter: &Painter, center: Pos2, id: &str, size: f32, color: Color32) {
    let r = size * 0.5_f32;
    let s = Stroke::new(1.5_f32, color);
    let p = |dx: f32, dy: f32| Pos2::new(center.x + dx * r, center.y + dy * r);

    match id {
        // Rocket / Launcher
        "launcher" => {
            painter.line_segment([p(0.0, -0.85), p(0.55, -0.15)], s);
            painter.line_segment([p(0.0, -0.85), p(-0.55, -0.15)], s);
            painter.line_segment([p(0.55, -0.15), p(0.35, 0.55)], s);
            painter.line_segment([p(-0.55, -0.15), p(-0.35, 0.55)], s);
            painter.line_segment([p(-0.35, 0.55), p(0.35, 0.55)], s);
            painter.circle_filled(p(0.0, -0.1), 1.4_f32, color);
            painter.line_segment([p(-0.2, 0.55), p(-0.45, 0.85)], s);
            painter.line_segment([p(0.2, 0.55), p(0.45, 0.85)], s);
        }
        // Activity / Monitor
        "monitor" => {
            let pts = [
                p(-0.85, 0.05),
                p(-0.45, 0.05),
                p(-0.2, -0.7),
                p(0.2, 0.7),
                p(0.45, 0.05),
                p(0.85, 0.05),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], s);
            }
        }
        // Clipboard
        "clipboard" => {
            let body = Rect::from_min_max(p(-0.6, -0.55), p(0.6, 0.8));
            painter.rect_stroke(body, Rounding::same(2.0_f32), s);
            let clip = Rect::from_min_max(p(-0.3, -0.8), p(0.3, -0.4));
            painter.rect_stroke(clip, Rounding::same(1.5_f32), s);
        }
        // Calculator
        "calculator" => {
            let body = Rect::from_min_max(p(-0.6, -0.8), p(0.6, 0.8));
            painter.rect_stroke(body, Rounding::same(2.0_f32), s);
            painter.line_segment([p(-0.35, -0.45), p(0.35, -0.45)], s);
            for &y in &[0.0_f32, 0.4_f32] {
                for &x in &[-0.28_f32, 0.0_f32, 0.28_f32] {
                    painter.circle_filled(p(x, y), 1.1_f32, color);
                }
            }
        }
        // Timer / Stopwatch
        "timer" => {
            painter.circle_stroke(p(0.0, 0.12), r * 0.65_f32, s);
            painter.line_segment([p(0.0, 0.12), p(0.32, -0.15)], s);
            painter.line_segment([p(-0.25, -0.8), p(0.25, -0.8)], s);
            painter.line_segment([p(0.0, -0.8), p(0.0, -0.53)], s);
        }
        // Pipette / Color Picker
        "colorpicker" => {
            painter.line_segment([p(-0.65, 0.65), p(0.35, -0.35)], s);
            painter.line_segment([p(0.1, -0.6), p(0.6, -0.1)], s);
            painter.line_segment([p(0.35, -0.35), p(0.65, -0.65)], s);
            painter.circle_filled(p(-0.7, 0.7), 1.3_f32, color);
        }
        // Notes / FileText
        "notes" => {
            let body = Rect::from_min_max(p(-0.58, -0.78), p(0.58, 0.78));
            painter.rect_stroke(body, Rounding::same(2.0_f32), s);
            painter.line_segment([p(-0.32, -0.28), p(0.32, -0.28)], s);
            painter.line_segment([p(-0.32, 0.08), p(0.32, 0.08)], s);
            painter.line_segment([p(-0.32, 0.42), p(0.12, 0.42)], s);
        }
        // Braces / Dev Scratch
        "dev-scratch" => {
            painter.line_segment([p(-0.25, -0.7), p(-0.55, -0.45)], s);
            painter.line_segment([p(-0.55, -0.45), p(-0.55, 0.45)], s);
            painter.line_segment([p(-0.55, 0.45), p(-0.25, 0.7)], s);
            painter.line_segment([p(0.25, -0.7), p(0.55, -0.45)], s);
            painter.line_segment([p(0.55, -0.45), p(0.55, 0.45)], s);
            painter.line_segment([p(0.55, 0.45), p(0.25, 0.7)], s);
        }
        // Network / Ports
        "ports" => {
            painter.circle_stroke(p(0.0, -0.52), r * 0.24_f32, s);
            painter.circle_stroke(p(-0.52, 0.52), r * 0.24_f32, s);
            painter.circle_stroke(p(0.52, 0.52), r * 0.24_f32, s);
            painter.line_segment([p(0.0, -0.28), p(0.0, 0.05)], s);
            painter.line_segment([p(-0.52, 0.05), p(0.52, 0.05)], s);
            painter.line_segment([p(-0.52, 0.05), p(-0.52, 0.28)], s);
            painter.line_segment([p(0.52, 0.05), p(0.52, 0.28)], s);
        }
        // Volume2 / Media
        "media" => {
            painter.line_segment([p(-0.75, -0.25), p(-0.35, -0.25)], s);
            painter.line_segment([p(-0.35, -0.25), p(0.1, -0.65)], s);
            painter.line_segment([p(0.1, -0.65), p(0.1, 0.65)], s);
            painter.line_segment([p(0.1, 0.65), p(-0.35, 0.25)], s);
            painter.line_segment([p(-0.35, 0.25), p(-0.75, 0.25)], s);
            painter.line_segment([p(-0.75, 0.25), p(-0.75, -0.25)], s);
            painter.line_segment([p(0.42, -0.3), p(0.55, 0.0)], s);
            painter.line_segment([p(0.55, 0.0), p(0.42, 0.3)], s);
            painter.line_segment([p(0.68, -0.5), p(0.82, 0.0)], s);
            painter.line_segment([p(0.82, 0.0), p(0.68, 0.5)], s);
        }
        // ScanText / OCR
        "ocr" => {
            let c = 0.72_f32;
            let k = 0.32_f32;
            painter.line_segment([p(-c, -c), p(-k, -c)], s);
            painter.line_segment([p(-c, -c), p(-c, -k)], s);
            painter.line_segment([p(c, -c), p(k, -c)], s);
            painter.line_segment([p(c, -c), p(c, -k)], s);
            painter.line_segment([p(-c, c), p(-k, c)], s);
            painter.line_segment([p(-c, c), p(-c, k)], s);
            painter.line_segment([p(c, c), p(k, c)], s);
            painter.line_segment([p(c, c), p(c, k)], s);
            painter.line_segment([p(-0.35, -0.12), p(0.35, -0.12)], s);
            painter.line_segment([p(-0.35, 0.2), p(0.15, 0.2)], s);
        }
        // Sparkles / AI Ask
        "ai-ask" => {
            painter.line_segment([p(0.0, -0.82), p(0.22, -0.22)], s);
            painter.line_segment([p(0.22, -0.22), p(0.82, 0.0)], s);
            painter.line_segment([p(0.82, 0.0), p(0.22, 0.22)], s);
            painter.line_segment([p(0.22, 0.22), p(0.0, 0.82)], s);
            painter.line_segment([p(0.0, 0.82), p(-0.22, 0.22)], s);
            painter.line_segment([p(-0.22, 0.22), p(-0.82, 0.0)], s);
            painter.line_segment([p(-0.82, 0.0), p(-0.22, -0.22)], s);
            painter.line_segment([p(-0.22, -0.22), p(0.0, -0.82)], s);
        }
        // Bot / Agent HUD
        "agent-hud" => {
            let head = Rect::from_min_max(p(-0.68, -0.35), p(0.68, 0.65));
            painter.rect_stroke(head, Rounding::same(3.0_f32), s);
            painter.line_segment([p(0.0, -0.35), p(0.0, -0.78)], s);
            painter.circle_filled(p(0.0, -0.82), 1.4_f32, color);
            painter.circle_filled(p(-0.26, 0.1), 1.5_f32, color);
            painter.circle_filled(p(0.26, 0.1), 1.5_f32, color);
            painter.line_segment([p(-0.22, 0.4), p(0.22, 0.4)], s);
        }
        // Bluetooth
        "bluetooth" => {
            painter.line_segment([p(-0.1, -0.8), p(-0.1, 0.8)], s);
            painter.line_segment([p(-0.1, -0.8), p(0.5, -0.35)], s);
            painter.line_segment([p(0.5, -0.35), p(-0.55, 0.35)], s);
            painter.line_segment([p(-0.55, -0.35), p(0.5, 0.35)], s);
            painter.line_segment([p(0.5, 0.35), p(-0.1, 0.8)], s);
        }
        // Snippets
        "snippets" => {
            painter.line_segment([p(-0.6, -0.55), p(0.6, -0.55)], s);
            painter.line_segment([p(-0.6, -0.1), p(0.35, -0.1)], s);
            painter.line_segment([p(-0.6, 0.35), p(0.5, 0.35)], s);
            painter.circle_filled(p(0.55, 0.55), 1.6_f32, color);
        }
        // Task Runner (play triangle in box)
        "tasks" => {
            let body = Rect::from_min_max(p(-0.72, -0.68), p(0.72, 0.68));
            painter.rect_stroke(body, Rounding::same(2.0_f32), s);
            painter.line_segment([p(-0.22, -0.32), p(0.35, 0.0)], s);
            painter.line_segment([p(0.35, 0.0), p(-0.22, 0.32)], s);
            painter.line_segment([p(-0.22, 0.32), p(-0.22, -0.32)], s);
        }
        // API Tester (globe/arrows)
        "api-tester" => {
            painter.circle_stroke(center, r * 0.72_f32, s);
            painter.line_segment([p(-0.72, 0.0), p(0.72, 0.0)], s);
            painter.line_segment([p(0.0, -0.72), p(0.0, 0.72)], s);
        }
        // Quick Actions (lightning bolt)
        "quick-actions" => {
            painter.line_segment([p(0.15, -0.8), p(-0.45, 0.08)], s);
            painter.line_segment([p(-0.45, 0.08), p(0.05, 0.08)], s);
            painter.line_segment([p(0.05, 0.08), p(-0.15, 0.8)], s);
            painter.line_segment([p(-0.15, 0.8), p(0.45, -0.08)], s);
            painter.line_segment([p(0.45, -0.08), p(-0.05, -0.08)], s);
            painter.line_segment([p(-0.05, -0.08), p(0.15, -0.8)], s);
        }
        // Diff & Regex
        "diff-regex" => {
            painter.line_segment([p(-0.6, -0.35), p(-0.1, -0.35)], s);
            painter.line_segment([p(-0.35, -0.6), p(-0.35, -0.1)], s);
            painter.line_segment([p(0.1, 0.35), p(0.6, 0.35)], s);
            painter.line_segment([p(-0.5, 0.55), p(0.5, -0.55)], s);
        }
        // File Drop / Share
        "file-drop" => {
            let tray = Rect::from_min_max(p(-0.7, 0.15), p(0.7, 0.75));
            painter.rect_stroke(tray, Rounding::same(2.0_f32), s);
            painter.line_segment([p(0.0, -0.75), p(0.0, 0.25)], s);
            painter.line_segment([p(0.0, -0.75), p(-0.35, -0.35)], s);
            painter.line_segment([p(0.0, -0.75), p(0.35, -0.35)], s);
        }
        // Quick Send (QR code: three finder squares + data dots)
        "quick-send" => {
            for (cx, cy) in [(-0.45_f32, -0.45_f32), (0.45, -0.45), (-0.45, 0.45)] {
                let finder = Rect::from_center_size(p(cx, cy), Vec2::splat(r * 0.62_f32));
                painter.rect_stroke(finder, Rounding::same(1.5_f32), s);
                painter.circle_filled(p(cx, cy), 1.3_f32, color);
            }
            for (dx, dy) in [(0.25_f32, 0.25_f32), (0.65, 0.25), (0.45, 0.45), (0.25, 0.65), (0.65, 0.65)] {
                painter.circle_filled(p(dx, dy), 1.25_f32, color);
            }
        }
        // Settings Gear
        "settings" => {
            painter.circle_stroke(center, r * 0.36_f32, s);
            painter.circle_stroke(center, r * 0.72_f32, Stroke::new(1.2_f32, color));
        }
        // Pin (Always on Top)
        "pin" => {
            painter.line_segment([p(-0.4, -0.7), p(0.4, -0.7)], s);
            painter.line_segment([p(-0.28, -0.7), p(-0.28, -0.15)], s);
            painter.line_segment([p(0.28, -0.7), p(0.28, -0.15)], s);
            painter.line_segment([p(-0.28, -0.15), p(-0.55, 0.15)], s);
            painter.line_segment([p(0.28, -0.15), p(0.55, 0.15)], s);
            painter.line_segment([p(-0.55, 0.15), p(0.55, 0.15)], s);
            painter.line_segment([p(0.0, 0.15), p(0.0, 0.8)], s);
        }
        // Header Eye / Ghost Mode
        "eye" => {
            painter.line_segment([p(-0.82, 0.0), p(-0.35, -0.45)], s);
            painter.line_segment([p(-0.35, -0.45), p(0.35, -0.45)], s);
            painter.line_segment([p(0.35, -0.45), p(0.82, 0.0)], s);
            painter.line_segment([p(0.82, 0.0), p(0.35, 0.45)], s);
            painter.line_segment([p(0.35, 0.45), p(-0.35, 0.45)], s);
            painter.line_segment([p(-0.35, 0.45), p(-0.82, 0.0)], s);
            painter.circle_filled(center, 1.8_f32, color);
        }
        // Minimize2 / Collapse Mini
        "mini" => {
            painter.line_segment([p(-0.7, 0.7), p(-0.15, 0.15)], s);
            painter.line_segment([p(-0.15, 0.15), p(-0.55, 0.15)], s);
            painter.line_segment([p(-0.15, 0.15), p(-0.15, 0.55)], s);
            painter.line_segment([p(0.7, -0.7), p(0.15, -0.15)], s);
            painter.line_segment([p(0.15, -0.15), p(0.55, -0.15)], s);
            painter.line_segment([p(0.15, -0.15), p(0.15, -0.55)], s);
        }
        // Maximize2 / Expand Full
        "expand" => {
            painter.line_segment([p(-0.7, 0.7), p(-0.15, 0.15)], s);
            painter.line_segment([p(-0.7, 0.7), p(-0.7, 0.3)], s);
            painter.line_segment([p(-0.7, 0.7), p(-0.3, 0.7)], s);
            painter.line_segment([p(0.7, -0.7), p(0.15, -0.15)], s);
            painter.line_segment([p(0.7, -0.7), p(0.7, -0.3)], s);
            painter.line_segment([p(0.7, -0.7), p(0.3, -0.7)], s);
        }
        // Tuck / Hide to screen edge
        "tuck" => {
            painter.line_segment([p(0.65, -0.65), p(0.65, 0.65)], s);
            painter.line_segment([p(-0.65, 0.0), p(0.25, 0.0)], s);
            painter.line_segment([p(0.25, 0.0), p(-0.1, -0.35)], s);
            painter.line_segment([p(0.25, 0.0), p(-0.1, 0.35)], s);
        }
        // Minus
        "minus" => {
            painter.line_segment([p(-0.6, 0.0), p(0.6, 0.0)], s);
        }
        // Close X
        "close" => {
            painter.line_segment([p(-0.55, -0.55), p(0.55, 0.55)], s);
            painter.line_segment([p(0.55, -0.55), p(-0.55, 0.55)], s);
        }
        _ => {
            let box_rect = Rect::from_center_size(center, Vec2::splat(size * 0.7_f32));
            painter.rect_stroke(box_rect, Rounding::same(2.0_f32), s);
        }
    }
}
