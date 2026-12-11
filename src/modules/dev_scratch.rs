use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    code_block_frame, input_shell, pill_badge, segmented_tab, surface_card, bg_elevated,
    STATUS_DANGER, STATUS_DANGER_BG, STATUS_SUCCESS, STATUS_WARNING, text_muted, text_primary,
    text_secondary,
};
use egui::{Context, RichText, Ui};
use serde_json::Value;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScratchTab {
    Json,
    Base64,
    Url,
    Uuid,
    Jwt,
}

impl ScratchTab {
    const ALL: [(ScratchTab, &'static str); 5] = [
        (ScratchTab::Json, "JSON"),
        (ScratchTab::Base64, "Base64"),
        (ScratchTab::Url, "URL"),
        (ScratchTab::Uuid, "UUID v4"),
        (ScratchTab::Jwt, "JWT"),
    ];
}

struct DevScratchState {
    tab: ScratchTab,
    // Base64
    b64_input: String,
    b64_output: String,
    b64_error: String,
    // URL
    url_input: String,
    url_output: String,
    url_error: String,
    // UUID
    uuids: Vec<String>,
    uuid_uppercase: bool,
    // JWT
    jwt_input: String,
}

impl Default for DevScratchState {
    fn default() -> Self {
        Self {
            tab: ScratchTab::Json,
            b64_input: String::new(),
            b64_output: String::new(),
            b64_error: String::new(),
            url_input: String::new(),
            url_output: String::new(),
            url_error: String::new(),
            uuids: vec![generate_uuid_v4(false)],
            uuid_uppercase: false,
            jwt_input: String::new(),
        }
    }
}

fn scratch_state() -> &'static Mutex<DevScratchState> {
    static STATE: OnceLock<Mutex<DevScratchState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(DevScratchState::default()))
}

// ---------------------------------------------------------------------------
// Pure-Rust Base64 (Standard + URL-safe, forgiving padding on decode)
// ---------------------------------------------------------------------------

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(B64_TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(B64_TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }

    let trimmed = cleaned.as_slice();
    let trimmed = if let Some(idx) = trimmed.iter().position(|&b| b == b'=') {
        if !trimmed[idx..].iter().all(|&b| b == b'=') {
            return Err("Invalid padding in Base64 input".into());
        }
        &trimmed[..idx]
    } else {
        trimmed
    };

    if trimmed.len() % 4 == 1 {
        return Err("Invalid Base64 length".into());
    }

    let mut out = Vec::with_capacity((trimmed.len() * 3) / 4);
    let mut i = 0;
    while i < trimmed.len() {
        let rem = trimmed.len() - i;
        let v0 = b64_val(trimmed[i]).ok_or_else(|| format!("Invalid Base64 byte '{}'", trimmed[i] as char))?;
        let v1 = b64_val(trimmed[i + 1]).ok_or_else(|| format!("Invalid Base64 byte '{}'", trimmed[i + 1] as char))?;
        out.push((v0 << 2) | (v1 >> 4));

        if rem >= 3 {
            let v2 = b64_val(trimmed[i + 2]).ok_or_else(|| format!("Invalid Base64 byte '{}'", trimmed[i + 2] as char))?;
            out.push((v1 << 4) | (v2 >> 2));
            if rem >= 4 {
                let v3 = b64_val(trimmed[i + 3]).ok_or_else(|| format!("Invalid Base64 byte '{}'", trimmed[i + 3] as char))?;
                out.push((v2 << 6) | v3);
            }
        }
        i += 4;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Pure-Rust URL percent-encoding / decoding (RFC 3986)
// ---------------------------------------------------------------------------

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3 / 2);
    for b in input.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn url_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err("Incomplete percent-encoding sequence at end of input".into());
                }
                let hi = hex_nibble(bytes[i + 1])
                    .ok_or_else(|| format!("Invalid hex digit '{}'", bytes[i + 1] as char))?;
                let lo = hex_nibble(bytes[i + 2])
                    .ok_or_else(|| format!("Invalid hex digit '{}'", bytes[i + 2] as char))?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|e| format!("Decoded bytes are not valid UTF-8: {e}"))
}

// ---------------------------------------------------------------------------
// Pure-Rust UUID v4 generator (RFC 4122)
// ---------------------------------------------------------------------------

fn next_random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(nanos);
    hasher.write_u64(seq);
    let mut x = hasher.finish() ^ nanos.rotate_left(17) ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    // SplitMix64 finalizer
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn generate_uuid_v4(uppercase: bool) -> String {
    let hi = next_random_u64().to_be_bytes();
    let lo = next_random_u64().to_be_bytes();
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi);
    b[8..].copy_from_slice(&lo);

    // Version 4 & RFC 4122 variant
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;

    let formatted = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3],
        b[4], b[5],
        b[6], b[7],
        b[8], b[9],
        b[10], b[11], b[12], b[13], b[14], b[15]
    );
    if uppercase {
        formatted.to_uppercase()
    } else {
        formatted
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust JWT Decoder
// ---------------------------------------------------------------------------

struct DecodedJwt {
    header_pretty: String,
    payload_pretty: String,
    signature: String,
    exp_status: Option<(String, bool)>,
    iat_label: Option<String>,
}

fn decode_jwt(token: &str) -> Result<DecodedJwt, String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("Paste a JWT token (header.payload.signature) to decode.".into());
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return Err(format!(
            "Expected 3 dot-separated segments (header.payload.signature), found {}",
            parts.len()
        ));
    }

    let header_bytes = base64_decode(parts[0]).map_err(|e| format!("Header Base64 error: {e}"))?;
    let header_str =
        String::from_utf8(header_bytes).map_err(|e| format!("Header UTF-8 error: {e}"))?;
    let header_val: Value =
        serde_json::from_str(&header_str).map_err(|e| format!("Header JSON error: {e}"))?;
    let header_pretty = serde_json::to_string_pretty(&header_val).unwrap_or(header_str);

    let payload_bytes =
        base64_decode(parts[1]).map_err(|e| format!("Payload Base64 error: {e}"))?;
    let payload_str =
        String::from_utf8(payload_bytes).map_err(|e| format!("Payload UTF-8 error: {e}"))?;
    let payload_val: Value =
        serde_json::from_str(&payload_str).map_err(|e| format!("Payload JSON error: {e}"))?;
    let payload_pretty = serde_json::to_string_pretty(&payload_val).unwrap_or(payload_str);

    let now_secs = chrono::Utc::now().timestamp();
    let exp_status = payload_val.get("exp").and_then(|v| v.as_i64()).map(|exp| {
        let dt = chrono::DateTime::from_timestamp(exp, 0)
            .map(|d| d.format("%Y-%m-%d %H:%M:%S UTC").to_string())
            .unwrap_or_else(|| exp.to_string());
        let valid = exp > now_secs;
        let label = if valid {
            format!("Valid until {dt}")
        } else {
            format!("Expired at {dt}")
        };
        (label, valid)
    });

    let iat_label = payload_val.get("iat").and_then(|v| v.as_i64()).map(|iat| {
        chrono::DateTime::from_timestamp(iat, 0)
            .map(|d| format!("Issued {}", d.format("%Y-%m-%d %H:%M:%S UTC")))
            .unwrap_or_else(|| format!("iat: {iat}"))
    });

    Ok(DecodedJwt {
        header_pretty,
        payload_pretty,
        signature: parts[2].to_string(),
        exp_status,
        iat_label,
    })
}

pub struct DevScratchModule;

impl HubModule for DevScratchModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "dev-scratch",
            name: "Dev Scratch",
            description: "JSON, Base64, URL, UUID v4 & JWT utilities",
            icon: "{}",
            category: ModuleCategory::Tools,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let Ok(mut local) = scratch_state().lock() else {
            return;
        };

        // Top segmented tool tabs
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (tab, label) in ScratchTab::ALL {
                if segmented_tab(ui, local.tab == tab, label).clicked() {
                    local.tab = tab;
                }
            }
        });

        ui.add_space(8.0);

        match local.tab {
            ScratchTab::Json => render_json_tab(ui, state),
            ScratchTab::Base64 => render_base64_tab(ui, state, &mut local),
            ScratchTab::Url => render_url_tab(ui, state, &mut local),
            ScratchTab::Uuid => render_uuid_tab(ui, state, &mut local),
            ScratchTab::Jwt => render_jwt_tab(ui, state, &mut local),
        }
    }
}

fn render_json_tab(ui: &mut Ui, state: &mut HubState) {
    ui.horizontal_wrapped(|ui| {
        if primary_action(ui, "Pretty JSON", !state.dev_input.trim().is_empty()).clicked() {
            match serde_json::from_str::<Value>(&state.dev_input) {
                Ok(v) => {
                    state.dev_input = serde_json::to_string_pretty(&v).unwrap_or_default();
                    state.notify("Formatted JSON");
                }
                Err(e) => state.notify(&format!("JSON error: {e}")),
            }
        }
        if secondary_button(ui, "Minify JSON").clicked() {
            match serde_json::from_str::<Value>(&state.dev_input) {
                Ok(v) => {
                    state.dev_input = serde_json::to_string(&v).unwrap_or_default();
                    state.notify("Minified JSON");
                }
                Err(e) => state.notify(&format!("JSON error: {e}")),
            }
        }
        if secondary_button(ui, "Timestamp").clicked() {
            state.dev_input = chrono::Utc::now().to_rfc3339();
        }
        if secondary_button(ui, "Copy").clicked() {
            state.clipboard.write_text(&state.dev_input);
            state.notify("Copied JSON");
        }
        if danger_button(ui, "Clear").clicked() {
            state.dev_input.clear();
        }

        // Live validation badge
        if !state.dev_input.trim().is_empty() {
            match serde_json::from_str::<Value>(&state.dev_input) {
                Ok(_) => pill_badge(ui, "Valid JSON", bg_elevated(), STATUS_SUCCESS),
                Err(_) => pill_badge(ui, "Invalid JSON", STATUS_DANGER_BG, STATUS_DANGER),
            }
        }
    });

    ui.add_space(6.0);
    surface_card(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("dev_json_scroll").show(ui, |ui| {
            input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut state.dev_input)
                        .frame(false)
                        .code_editor()
                        .desired_rows(18)
                        .desired_width(f32::INFINITY)
                        .hint_text("Paste JSON here to format, minify, or validate..."),
                );
            });
        });
    });
}

fn render_base64_tab(ui: &mut Ui, state: &mut HubState, local: &mut DevScratchState) {
    ui.horizontal_wrapped(|ui| {
        if primary_action(ui, "Encode →", !local.b64_input.is_empty()).clicked() {
            local.b64_output = base64_encode(local.b64_input.as_bytes());
            local.b64_error.clear();
            state.notify("Encoded Base64");
        }
        if primary_action(ui, "Decode →", !local.b64_input.trim().is_empty()).clicked() {
            match base64_decode(&local.b64_input) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => {
                        local.b64_output = text;
                        local.b64_error.clear();
                        state.notify("Decoded Base64");
                    }
                    Err(e) => {
                        local.b64_error = format!("Decoded bytes are not valid UTF-8: {e}");
                    }
                },
                Err(e) => {
                    local.b64_error = e;
                }
            }
        }
        if secondary_button(ui, "⇄ Swap").clicked() {
            std::mem::swap(&mut local.b64_input, &mut local.b64_output);
            local.b64_error.clear();
        }
        if secondary_button(ui, "Copy Output").clicked() {
            if !local.b64_output.is_empty() {
                state.clipboard.write_text(&local.b64_output);
                state.notify("Copied Base64 output");
            }
        }
        if danger_button(ui, "Clear").clicked() {
            local.b64_input.clear();
            local.b64_output.clear();
            local.b64_error.clear();
        }
    });

    if !local.b64_error.is_empty() {
        ui.add_space(4.0);
        pill_badge(ui, &local.b64_error, STATUS_DANGER_BG, STATUS_DANGER);
    }

    ui.add_space(6.0);
    surface_card(ui, |ui| {
        ui.label(RichText::new("Input").size(11.5).strong().color(text_muted()));
        ui.add_space(3.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut local.b64_input)
                    .frame(false)
                    .code_editor()
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .hint_text("Plain text or Base64 / Base64URL string..."),
            );
        });

        ui.add_space(8.0);
        ui.label(RichText::new("Output").size(11.5).strong().color(text_muted()));
        ui.add_space(3.0);
        egui::ScrollArea::vertical()
            .id_salt("dev_b64_out")
            .max_height(200.0)
            .show(ui, |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut local.b64_output)
                            .frame(false)
                            .code_editor()
                            .desired_rows(6)
                            .desired_width(f32::INFINITY)
                            .hint_text("Encoded or decoded output..."),
                    );
                });
            });
    });
}

fn render_url_tab(ui: &mut Ui, state: &mut HubState, local: &mut DevScratchState) {
    ui.horizontal_wrapped(|ui| {
        if primary_action(ui, "URL Encode →", !local.url_input.is_empty()).clicked() {
            local.url_output = url_encode(&local.url_input);
            local.url_error.clear();
            state.notify("URL encoded");
        }
        if primary_action(ui, "URL Decode →", !local.url_input.is_empty()).clicked() {
            match url_decode(&local.url_input) {
                Ok(decoded) => {
                    local.url_output = decoded;
                    local.url_error.clear();
                    state.notify("URL decoded");
                }
                Err(e) => {
                    local.url_error = e;
                }
            }
        }
        if secondary_button(ui, "⇄ Swap").clicked() {
            std::mem::swap(&mut local.url_input, &mut local.url_output);
            local.url_error.clear();
        }
        if secondary_button(ui, "Copy Output").clicked() {
            if !local.url_output.is_empty() {
                state.clipboard.write_text(&local.url_output);
                state.notify("Copied URL output");
            }
        }
        if danger_button(ui, "Clear").clicked() {
            local.url_input.clear();
            local.url_output.clear();
            local.url_error.clear();
        }
    });

    if !local.url_error.is_empty() {
        ui.add_space(4.0);
        pill_badge(ui, &local.url_error, STATUS_DANGER_BG, STATUS_DANGER);
    }

    ui.add_space(6.0);
    surface_card(ui, |ui| {
        ui.label(RichText::new("Input").size(11.5).strong().color(text_muted()));
        ui.add_space(3.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut local.url_input)
                    .frame(false)
                    .code_editor()
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .hint_text("Raw string or percent-encoded URL component..."),
            );
        });

        ui.add_space(8.0);
        ui.label(RichText::new("Output").size(11.5).strong().color(text_muted()));
        ui.add_space(3.0);
        egui::ScrollArea::vertical()
            .id_salt("dev_url_out")
            .max_height(200.0)
            .show(ui, |ui| {
                input_shell(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut local.url_output)
                            .frame(false)
                            .code_editor()
                            .desired_rows(6)
                            .desired_width(f32::INFINITY)
                            .hint_text("Encoded or decoded URL string..."),
                    );
                });
            });
    });
}

fn render_uuid_tab(ui: &mut Ui, state: &mut HubState, local: &mut DevScratchState) {
    ui.horizontal_wrapped(|ui| {
        if primary_action(ui, "Generate UUID v4", true).clicked() {
            let id = generate_uuid_v4(local.uuid_uppercase);
            local.uuids.insert(0, id);
            if local.uuids.len() > 50 {
                local.uuids.truncate(50);
            }
        }
        if secondary_button(ui, "+5 UUIDs").clicked() {
            for _ in 0..5 {
                let id = generate_uuid_v4(local.uuid_uppercase);
                local.uuids.insert(0, id);
            }
            if local.uuids.len() > 50 {
                local.uuids.truncate(50);
            }
        }
        if secondary_button(
            ui,
            if local.uuid_uppercase { "UPPERCASE" } else { "lowercase" },
        )
        .clicked()
        {
            local.uuid_uppercase = !local.uuid_uppercase;
            for u in &mut local.uuids {
                *u = if local.uuid_uppercase {
                    u.to_uppercase()
                } else {
                    u.to_lowercase()
                };
            }
        }
        if secondary_button(ui, "Copy All").clicked() && !local.uuids.is_empty() {
            let joined = local.uuids.join("\n");
            state.clipboard.write_text(&joined);
            state.notify(&format!("Copied {} UUID(s)", local.uuids.len()));
        }
        if danger_button(ui, "Clear").clicked() {
            local.uuids.clear();
        }
    });

    ui.add_space(6.0);
    surface_card(ui, |ui| {
        if local.uuids.is_empty() {
            ui.label(
                RichText::new("Click \"Generate UUID v4\" to create RFC 4122 random UUIDs.")
                    .size(12.0)
                    .color(text_muted()),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("dev_uuid_list")
            .show(ui, |ui| {
                for (idx, uuid) in local.uuids.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:>2}.", idx + 1))
                                .size(11.5)
                                .monospace()
                                .color(text_muted()),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(uuid)
                                    .size(12.5)
                                    .monospace()
                                    .color(text_primary()),
                            )
                            .selectable(true),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, "Copy").clicked() {
                                state.clipboard.write_text(uuid);
                                state.notify("Copied UUID");
                            }
                        });
                    });
                    ui.add_space(2.0);
                }
            });
    });
}

fn render_jwt_tab(ui: &mut Ui, state: &mut HubState, local: &mut DevScratchState) {
    ui.horizontal_wrapped(|ui| {
        if secondary_button(ui, "Paste Clipboard").clicked() {
            if let Some(first) = state.clipboard.poll().first() {
                local.jwt_input = first.text.trim().to_string();
            }
        }
        if danger_button(ui, "Clear").clicked() {
            local.jwt_input.clear();
        }
    });

    ui.add_space(6.0);
    surface_card(ui, |ui| {
        ui.label(
            RichText::new("JWT Token (header.payload.signature)")
                .size(11.5)
                .strong()
                .color(text_muted()),
        );
        ui.add_space(3.0);
        input_shell(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut local.jwt_input)
                    .frame(false)
                    .code_editor()
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..."),
            );
        });
    });

    ui.add_space(6.0);
    match decode_jwt(&local.jwt_input) {
        Ok(decoded) => {
            // Claim status badges
            if decoded.exp_status.is_some() || decoded.iat_label.is_some() {
                ui.horizontal_wrapped(|ui| {
                    if let Some((label, valid)) = &decoded.exp_status {
                        pill_badge(
                            ui,
                            label,
                            if *valid { bg_elevated() } else { STATUS_DANGER_BG },
                            if *valid { STATUS_SUCCESS } else { STATUS_DANGER },
                        );
                    }
                    if let Some(iat) = &decoded.iat_label {
                        pill_badge(ui, iat, bg_elevated(), STATUS_WARNING);
                    }
                });
                ui.add_space(6.0);
            }

            egui::ScrollArea::vertical()
                .id_salt("dev_jwt_decoded")
                .show(ui, |ui| {
                    surface_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Header")
                                    .size(12.0)
                                    .strong()
                                    .color(text_secondary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if secondary_button(ui, "Copy Header").clicked() {
                                        state.clipboard.write_text(&decoded.header_pretty);
                                        state.notify("Copied JWT header");
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        code_block_frame(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&decoded.header_pretty)
                                        .monospace()
                                        .size(12.0)
                                        .color(text_primary()),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Payload")
                                    .size(12.0)
                                    .strong()
                                    .color(text_secondary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if secondary_button(ui, "Copy Payload").clicked() {
                                        state.clipboard.write_text(&decoded.payload_pretty);
                                        state.notify("Copied JWT payload");
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        code_block_frame(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&decoded.payload_pretty)
                                        .monospace()
                                        .size(12.0)
                                        .color(text_primary()),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Signature (raw)")
                                .size(11.5)
                                .strong()
                                .color(text_muted()),
                        );
                        ui.add_space(3.0);
                        code_block_frame(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if decoded.signature.is_empty() {
                                        "(unsigned)"
                                    } else {
                                        &decoded.signature
                                    })
                                    .monospace()
                                    .size(11.5)
                                    .color(text_muted()),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        });
                    });
                });
        }
        Err(msg) => {
            surface_card(ui, |ui| {
                let color = if local.jwt_input.trim().is_empty() {
                    text_muted()
                } else {
                    STATUS_DANGER
                };
                ui.label(RichText::new(msg).size(12.0).color(color));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip_and_urlsafe() {
        let samples = ["", "f", "fo", "foo", "hello world!", "สวัสดี Rust 🚀"];
        for s in samples {
            let enc = base64_encode(s.as_bytes());
            let dec = base64_decode(&enc).expect("decode");
            assert_eq!(String::from_utf8(dec).unwrap(), s);
        }
        // Unpadded base64url (typical JWT payload)
        let dec = base64_decode("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9").expect("jwt hdr");
        assert_eq!(
            String::from_utf8(dec).unwrap(),
            r#"{"alg":"HS256","typ":"JWT"}"#
        );
    }

    #[test]
    fn url_roundtrip() {
        let raw = "hello world & foo=bar/baz?x=1+2 สวัสดี";
        let enc = url_encode(raw);
        assert!(!enc.contains(' '));
        assert_eq!(url_decode(&enc).expect("url decode"), raw);
    }

    #[test]
    fn uuid_v4_format_and_uniqueness() {
        let a = generate_uuid_v4(false);
        let b = generate_uuid_v4(false);
        assert_eq!(a.len(), 36);
        assert_eq!(a.as_bytes()[14], b'4');
        assert!(matches!(a.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert_ne!(a, b);
    }

    #[test]
    fn jwt_decode_valid() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkFsYWRlbiIsImlhdCI6MTUxNjIzOTAyMn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        let decoded = decode_jwt(token).expect("valid jwt");
        assert!(decoded.header_pretty.contains("\"HS256\""));
        assert!(decoded.payload_pretty.contains("\"Aladen\""));
        assert!(decoded.iat_label.is_some());
    }
}
