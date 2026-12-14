use crate::app::HubState;
use crate::module_api::{BadgeTone, HubModule, ModuleBadge, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::service::file_drop::format_bytes;
use crate::service::quick_send::{LanAddress, SessionInfo, ShareOptions};
use crate::ui_kit::{
    bg_elevated, pill_badge, segmented_tab, surface_card, text_muted, text_primary,
    text_secondary, STATUS_SUCCESS, STATUS_WARNING,
};
use egui::{Color32, ColorImage, Context, RichText, TextureHandle, TextureOptions, Ui, Vec2};
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

const EXPIRY_CHOICES: [(u32, &str); 4] = [(5, "5 min"), (10, "10 min"), (30, "30 min"), (60, "1 hour")];
const QR_SIZE: f32 = 184.0;
const EXTEND_BY: Duration = Duration::from_secs(5 * 60);

pub struct QuickSendModule;

impl HubModule for QuickSendModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "quick-send",
            name: "Quick Send",
            description: "Send files to and from a phone on the same Wi-Fi with a temporary QR code link",
            icon: "📲",
            category: ModuleCategory::Productivity,
            default_pinned: false,
        }
    }

    fn badge(&self, state: &HubState) -> Option<ModuleBadge> {
        if state.quick_send.is_sharing() {
            return Some(ModuleBadge {
                text: "LIVE".into(),
                tone: BadgeTone::Success,
            });
        }
        let n = state.quick_send.files().len();
        (n > 0).then(|| ModuleBadge {
            text: n.to_string(),
            tone: BadgeTone::Accent,
        })
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        let dropped: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            state.quick_send.add_path(&p);
        }
        for msg in state.quick_send.take_events() {
            state.notify(&msg);
        }

        let session = state.quick_send.session_info();
        header(ui, state, session.is_some());
        ui.add_space(8.0);
        match &session {
            Some(info) => {
                live_card(ui, ctx, state, info);
                // Keep the countdown and server notifications fresh.
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            None => {
                state.quick_send_qr = None;
                options_card(ui, state);
            }
        }

        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                outgoing_list(ui, state, session.is_some());
                received_list(ui, state);
            });
    }
}

fn header(ui: &mut Ui, state: &mut HubState, live: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Quick Send").size(14.5).strong().color(text_primary()));
        if live {
            pill_badge(ui, "Live", bg_elevated(), STATUS_SUCCESS);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let has_files = !state.quick_send.files().is_empty();
            if live {
                if danger_button(ui, "Stop").clicked() {
                    state.quick_send.stop();
                    state.quick_send_qr = None;
                    state.notify("Quick Send stopped");
                }
            } else {
                let can_start = has_files || state.quick_send_allow_upload;
                if primary_action(ui, "Start sharing", can_start)
                    .on_disabled_hover_text("Add files, or let the phone send files to this PC")
                    .clicked()
                {
                    start_share(state);
                }
            }
            if secondary_button(ui, "+ Add Files").clicked() {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    for f in files {
                        state.quick_send.add_path(&f);
                    }
                }
            }
            if has_files && !live && danger_button(ui, "Clear").clicked() {
                state.quick_send.clear();
            }
        });
    });
}

fn selected_ip(state: &HubState, addrs: &[LanAddress]) -> Option<Ipv4Addr> {
    state
        .quick_send_ip
        .filter(|ip| addrs.iter().any(|a| a.ip == *ip))
        .or_else(|| addrs.first().map(|a| a.ip))
}

fn start_share(state: &mut HubState) {
    let addrs = state.quick_send.addresses();
    let Some(ip) = selected_ip(state, &addrs) else {
        state.notify("No local network found. Connect to Wi-Fi first");
        return;
    };
    let opts = ShareOptions {
        expiry: Duration::from_secs(u64::from(state.quick_send_expiry_mins) * 60),
        stop_when_done: state.quick_send_stop_when_done,
        allow_upload: state.quick_send_allow_upload,
    };
    match state.quick_send.start(ip, opts) {
        Ok(_) => state.notify("Quick Send is live. Scan the QR code with your phone"),
        Err(e) => state.notify(&format!("Could not start Quick Send: {e}")),
    }
}

fn options_card(ui: &mut Ui, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.label(RichText::new("Link expires after").size(12.0).color(text_muted()));
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            for (mins, label) in EXPIRY_CHOICES {
                if segmented_tab(ui, state.quick_send_expiry_mins == mins, label).clicked() {
                    state.quick_send_expiry_mins = mins;
                }
            }
        });
        ui.add_space(8.0);
        ui.checkbox(
            &mut state.quick_send_allow_upload,
            RichText::new("Let the phone send files to this PC").size(12.5),
        );
        ui.label(
            RichText::new(format!(
                "Received files are saved to {}",
                state.quick_send.inbox_dir().display()
            ))
            .size(11.0)
            .color(text_muted()),
        );
        ui.add_space(4.0);
        ui.checkbox(
            &mut state.quick_send_stop_when_done,
            RichText::new("Stop sharing once every file has been downloaded").size(12.5),
        );
        ui.add_space(8.0);
        network_picker(ui, state);
    });
}

fn network_picker(ui: &mut Ui, state: &mut HubState) {
    let addrs = state.quick_send.addresses();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Network").size(12.0).color(text_muted()));
        if addrs.is_empty() {
            ui.label(
                RichText::new("No local network found. Connect to Wi-Fi")
                    .size(12.0)
                    .color(STATUS_WARNING),
            );
        } else {
            let current = selected_ip(state, &addrs);
            let label_for = |a: &LanAddress| format!("{}  ({})", a.interface, a.ip);
            let selected_text = addrs
                .iter()
                .find(|a| Some(a.ip) == current)
                .map(label_for)
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("quick-send-network")
                .selected_text(selected_text)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for a in &addrs {
                        if ui
                            .selectable_label(Some(a.ip) == current, label_for(a))
                            .clicked()
                        {
                            state.quick_send_ip = Some(a.ip);
                        }
                    }
                });
        }
        if secondary_button(ui, "Rescan")
            .on_hover_text("Look for network adapters again")
            .clicked()
        {
            state.quick_send.refresh_addresses();
        }
    });
    ui.label(
        RichText::new("Pick the Wi-Fi or Ethernet adapter your phone is on (not VPN or virtual adapters).")
            .size(11.0)
            .color(text_muted()),
    );
}

fn live_card(ui: &mut Ui, ctx: &Context, state: &mut HubState, info: &SessionInfo) {
    let tex = qr_texture(ctx, state, &info.url);
    let file_count = state.quick_send.files().len();
    surface_card(ui, |ui| {
        ui.horizontal_top(|ui| {
            if let Some(tex) = &tex {
                ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(QR_SIZE)));
            } else {
                ui.label(RichText::new("QR code unavailable").color(STATUS_WARNING));
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Scan with your phone camera")
                        .size(14.0)
                        .strong()
                        .color(text_primary()),
                );
                ui.label(
                    RichText::new("The phone must be on the same Wi-Fi as this PC.")
                        .size(11.5)
                        .color(text_muted()),
                );
                ui.add_space(8.0);

                let secs = info.remaining.as_secs();
                let tone = if secs < 60 { STATUS_WARNING } else { STATUS_SUCCESS };
                ui.label(
                    RichText::new(format!("Expires in {}:{:02}", secs / 60, secs % 60))
                        .size(13.0)
                        .strong()
                        .color(tone),
                );
                let mut what = format!(
                    "Phone can download {file_count} file{}",
                    if file_count == 1 { "" } else { "s" }
                );
                if info.allow_upload {
                    what.push_str(" and send files to this PC");
                }
                ui.label(RichText::new(what).size(12.0).color(text_secondary()));
                if info.stop_when_done {
                    ui.label(
                        RichText::new("Stops once every file has been downloaded")
                            .size(11.5)
                            .color(text_muted()),
                    );
                }
                if info.active_connections > 0 {
                    ui.label(
                        RichText::new(format!(
                            "{} transfer{} in progress",
                            info.active_connections,
                            if info.active_connections == 1 { "" } else { "s" }
                        ))
                        .size(11.5)
                        .color(STATUS_SUCCESS),
                    );
                }
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&info.url)
                            .size(11.0)
                            .monospace()
                            .color(text_muted()),
                    )
                    .selectable(true)
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Copy link").clicked() {
                        state.clipboard.write_text(&info.url);
                        state.notify("Copied Quick Send link");
                    }
                    if secondary_button(ui, "+5 min").clicked() {
                        state.quick_send.extend(EXTEND_BY);
                    }
                });
            });
        });
    });
}

fn qr_texture(ctx: &Context, state: &mut HubState, url: &str) -> Option<TextureHandle> {
    if let Some((cached_url, tex)) = &state.quick_send_qr {
        if cached_url == url {
            return Some(tex.clone());
        }
    }
    let tex = build_qr_texture(ctx, url)?;
    state.quick_send_qr = Some((url.to_string(), tex.clone()));
    Some(tex)
}

/// Dark-on-white QR code with the standard 4-module quiet zone, scaled up with sharp edges.
fn build_qr_texture(ctx: &Context, url: &str) -> Option<TextureHandle> {
    const QUIET: usize = 4;
    const SCALE: usize = 8;
    let code = qrcode::QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::M).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let side = (width + QUIET * 2) * SCALE;
    let mut pixels = vec![Color32::WHITE; side * side];
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] != qrcode::Color::Dark {
                continue;
            }
            let (px, py) = ((x + QUIET) * SCALE, (y + QUIET) * SCALE);
            for row in py..py + SCALE {
                pixels[row * side + px..row * side + px + SCALE].fill(Color32::BLACK);
            }
        }
    }
    let image = ColorImage {
        size: [side, side],
        pixels,
    };
    Some(ctx.load_texture("quick-send-qr", image, TextureOptions::NEAREST))
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).strong().color(text_secondary()));
    ui.add_space(4.0);
}

fn outgoing_list(ui: &mut Ui, state: &mut HubState, live: bool) {
    let files = state.quick_send.files();
    section_title(ui, &format!("To phone ({})", files.len()));
    if files.is_empty() {
        surface_card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Drag & drop files onto this window, or click + Add Files")
                        .size(12.5)
                        .color(text_muted()),
                );
                ui.add_space(14.0);
            });
        });
        ui.add_space(10.0);
        return;
    }

    let mut remove_id = None;
    for f in &files {
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&f.name).size(13.0).strong().color(text_primary()));
                    ui.label(
                        RichText::new(format!("{} · {}", format_bytes(f.size_bytes), f.path.display()))
                            .size(11.0)
                            .color(text_muted()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if danger_button(ui, "✕").on_hover_text("Remove").clicked() {
                        remove_id = Some(f.id);
                    }
                    if live && f.downloads > 0 {
                        let label = if f.downloads == 1 {
                            "Downloaded".to_string()
                        } else {
                            format!("Downloaded ×{}", f.downloads)
                        };
                        pill_badge(ui, &label, bg_elevated(), STATUS_SUCCESS);
                    }
                });
            });
        });
        ui.add_space(5.0);
    }
    if let Some(id) = remove_id {
        state.quick_send.remove(id);
    }
    ui.add_space(6.0);
}

fn received_list(ui: &mut Ui, state: &mut HubState) {
    let received = state.quick_send.received();
    if received.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        section_title(ui, &format!("From phone ({})", received.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_button(ui, "Clear list")
                .on_hover_text("Files stay on disk")
                .clicked()
            {
                state.quick_send.clear_received();
            }
            if secondary_button(ui, "Open folder").clicked() {
                open_folder(state.quick_send.inbox_dir());
            }
        });
    });
    for r in received.iter().rev() {
        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&r.name).size(13.0).strong().color(text_primary()));
                    ui.label(
                        RichText::new(format_bytes(r.size_bytes))
                            .size(11.0)
                            .color(text_muted()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "Show in folder").clicked() {
                        reveal_in_folder(&r.path);
                    }
                });
            });
        });
        ui.add_space(5.0);
    }
}

fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
}

/// Opens Explorer with the file selected. Goes straight to explorer.exe (never through
/// `cmd /C`), so a phone-supplied file name cannot inject shell commands.
fn reveal_in_folder(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    if let Some(parent) = path.parent() {
        open_folder(parent);
    }
}
