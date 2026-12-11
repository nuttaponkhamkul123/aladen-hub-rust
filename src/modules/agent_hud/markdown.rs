use crate::ui_kit::{
    active_accent, border_subtle, code_block_frame, text_muted, text_primary,
};
use egui::{Color32, Margin, RichText, Stroke, Ui};

fn append_inline_markdown(
    job: &mut egui::text::LayoutJob,
    line: &str,
    base_size: f32,
    base_color: Color32,
    bold_base: bool,
) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    let normal_font = egui::FontId::proportional(base_size);
    let mono_font = egui::FontId::monospace((base_size - 1.0_f32).max(10.0_f32));

    let push_plain = |job: &mut egui::text::LayoutJob, s: &str| {
        if s.is_empty() {
            return;
        }
        job.append(
            s,
            0.0_f32,
            egui::TextFormat {
                font_id: normal_font.clone(),
                color: if bold_base { text_primary() } else { base_color },
                ..Default::default()
            },
        );
    };

    let mut plain_start = 0;
    while i < len {
        // Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(end_rel) = line[i + 1..].find('`') {
                push_plain(job, &line[plain_start..i]);
                let code = &line[i + 1..i + 1 + end_rel];
                job.append(
                    &format!(" {code} "),
                    0.0_f32,
                    egui::TextFormat {
                        font_id: mono_font.clone(),
                        color: text_primary(),
                        background: Color32::from_rgba_unmultiplied(148, 163, 184, 42),
                        ..Default::default()
                    },
                );
                i = i + 1 + end_rel + 1;
                plain_start = i;
                continue;
            }
        }

        // Bold: **...** or __...__
        if i + 1 < len && ((bytes[i] == b'*' && bytes[i + 1] == b'*') || (bytes[i] == b'_' && bytes[i + 1] == b'_')) {
            let delim = &line[i..i + 2];
            if let Some(end_rel) = line[i + 2..].find(delim) {
                push_plain(job, &line[plain_start..i]);
                let inner = &line[i + 2..i + 2 + end_rel];
                job.append(
                    inner,
                    0.0_f32,
                    egui::TextFormat {
                        font_id: normal_font.clone(),
                        color: text_primary(),
                        ..Default::default()
                    },
                );
                i = i + 2 + end_rel + 2;
                plain_start = i;
                continue;
            }
        }

        // Strikethrough: ~~...~~
        if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            if let Some(end_rel) = line[i + 2..].find("~~") {
                push_plain(job, &line[plain_start..i]);
                let inner = &line[i + 2..i + 2 + end_rel];
                job.append(
                    inner,
                    0.0_f32,
                    egui::TextFormat {
                        font_id: normal_font.clone(),
                        color: text_muted(),
                        strikethrough: Stroke::new(1.0_f32, text_muted()),
                        ..Default::default()
                    },
                );
                i = i + 2 + end_rel + 2;
                plain_start = i;
                continue;
            }
        }

        // Italic: *...*
        if bytes[i] == b'*' {
            if let Some(end_rel) = line[i + 1..].find('*') {
                if end_rel > 0 {
                    push_plain(job, &line[plain_start..i]);
                    let inner = &line[i + 1..i + 1 + end_rel];
                    job.append(
                        inner,
                        0.0_f32,
                        egui::TextFormat {
                            font_id: normal_font.clone(),
                            color: base_color,
                            italics: true,
                            ..Default::default()
                        },
                    );
                    i = i + 1 + end_rel + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Markdown link: [label](url)
        if bytes[i] == b'[' {
            if let Some(close_bracket) = line[i + 1..].find("](") {
                let after_open = i + 1 + close_bracket + 2;
                if let Some(close_paren) = line[after_open..].find(')') {
                    let label = &line[i + 1..i + 1 + close_bracket];
                    push_plain(job, &line[plain_start..i]);
                    job.append(
                        label,
                        0.0_f32,
                        egui::TextFormat {
                            font_id: normal_font.clone(),
                            color: Color32::from_rgb(129, 140, 248),
                            underline: Stroke::new(1.0_f32, Color32::from_rgb(129, 140, 248)),
                            ..Default::default()
                        },
                    );
                    i = after_open + close_paren + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Advance safely by UTF-8 char boundary
        let ch_len = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }

    push_plain(job, &line[plain_start..]);
}

fn render_inline_line(ui: &mut Ui, line: &str, size: f32, color: Color32, bold_base: bool) {
    let mut job = egui::text::LayoutJob::default();
    append_inline_markdown(&mut job, line, size, color, bold_base);
    ui.add(egui::Label::new(job).selectable(true).wrap());
}

fn render_inline_cell(ui: &mut Ui, line: &str, size: f32, color: Color32, bold_base: bool) {
    let mut job = egui::text::LayoutJob::default();
    append_inline_markdown(&mut job, line, size, color, bold_base);
    ui.add(
        egui::Label::new(job)
            .selectable(true)
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}

fn parse_ordered_item(trimmed: &str) -> Option<(&str, &str)> {
    let dot_idx = trimmed.find(". ")?;
    let num = &trimmed[..dot_idx];
    if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
        Some((num, &trimmed[dot_idx + 2..]))
    } else {
        None
    }
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return false;
    }
    let cells = split_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty() && s.chars().all(|ch| ch == '-' || ch == ':') && s.contains('-')
        })
}

fn split_table_row(line: &str) -> Vec<&str> {
    let mut trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('|') {
        trimmed = rest;
    }
    if let Some(rest) = trimmed.strip_suffix('|') {
        trimmed = rest;
    }
    trimmed.split('|').map(|c| c.trim()).collect()
}

fn render_markdown_table(
    ui: &mut Ui,
    msg_id: &str,
    id_seed: usize,
    headers: &[&str],
    rows: &[Vec<&str>],
) {
    let text_color = Color32::from_rgb(226, 232, 240);
    ui.add_space(5.0);
    code_block_frame(ui, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt(("md_table_scroll", msg_id, id_seed))
            .show(ui, |ui| {
                egui::Grid::new(("md_table_grid", msg_id, id_seed))
                    .striped(true)
                    .min_col_width(48.0_f32)
                    .spacing([18.0_f32, 7.0_f32])
                    .show(ui, |ui| {
                        for h in headers {
                            render_inline_cell(ui, h, 12.0_f32, Color32::WHITE, true);
                        }
                        ui.end_row();

                        for row in rows {
                            for col_idx in 0..headers.len() {
                                let cell = row.get(col_idx).copied().unwrap_or("");
                                render_inline_cell(ui, cell, 12.0_f32, text_color, false);
                            }
                            ui.end_row();
                        }
                    });
            });
    });
    ui.add_space(5.0);
}

pub(crate) fn render_basic_markdown(ui: &mut Ui, msg_id: &str, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf: Vec<&str> = Vec::new();
    let text_color = text_primary();

    let mut idx = 0;
    let mut table_id = 0;
    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                render_code_block(ui, &code_lang, &code_buf.join("\n"));
                code_buf.clear();
                code_lang.clear();
                in_code = false;
            } else {
                in_code = true;
                code_lang = rest.trim().to_string();
            }
            idx += 1;
            continue;
        }

        if in_code {
            code_buf.push(line);
            idx += 1;
            continue;
        }

        // Markdown table: `| h1 | h2 |` followed by `| --- | --- |`
        if trimmed.contains('|') && idx + 1 < lines.len() && is_table_separator(lines[idx + 1]) {
            let headers = split_table_row(trimmed);
            let mut rows: Vec<Vec<&str>> = Vec::new();
            idx += 2;
            while idx < lines.len() {
                let row_line = lines[idx].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                rows.push(split_table_row(row_line));
                idx += 1;
            }
            render_markdown_table(ui, msg_id, table_id, &headers, &rows);
            table_id += 1;
            continue;
        }

        if trimmed == "---" || trimmed == "***" {
            let rect = ui.available_rect_before_wrap();
            ui.painter().hline(
                rect.left()..=rect.right(),
                rect.top() + 3.0_f32,
                Stroke::new(1.0_f32, border_subtle()),
            );
            ui.add_space(7.0_f32);
        } else if let Some(h) = trimmed.strip_prefix("#### ") {
            ui.add_space(2.0);
            render_inline_line(ui, h, 12.5, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("### ") {
            ui.add_space(2.0);
            render_inline_line(ui, h, 13.0, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            ui.add_space(3.0);
            render_inline_line(ui, h, 14.0, text_primary(), true);
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            ui.add_space(4.0);
            render_inline_line(ui, h, 15.5, text_primary(), true);
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            egui::Frame::none()
                .stroke(Stroke::NONE)
                .inner_margin(Margin::symmetric(10.0_f32, 2.0_f32))
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().vline(
                        r.left() + 2.0_f32,
                        r.top()..=r.bottom(),
                        Stroke::new(2.0_f32, active_accent()),
                    );
                    render_inline_line(ui, q, 12.5, text_muted(), false);
                });
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("•").size(12.5).strong().color(active_accent()));
                render_inline_line(ui, item, 12.5, text_color, false);
            });
        } else if let Some((num, item)) = parse_ordered_item(trimmed) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{num}.")).size(12.5).strong().color(active_accent()));
                render_inline_line(ui, item, 12.5, text_color, false);
            });
        } else if trimmed.is_empty() {
            ui.add_space(4.0);
        } else {
            render_inline_line(ui, line, 12.5, text_color, false);
        }

        idx += 1;
    }

    if in_code && !code_buf.is_empty() {
        render_code_block(ui, &code_lang, &code_buf.join("\n"));
    }
}

fn render_code_block(ui: &mut Ui, lang: &str, code: &str) {
    ui.add_space(3.0);
    code_block_frame(ui, |ui| {
        if !lang.is_empty() {
            ui.label(
                RichText::new(lang)
                    .size(10.0)
                    .color(Color32::from_rgb(156, 163, 175))
                    .monospace(),
            );
            ui.add_space(2.0);
        }
        ui.add(
            egui::Label::new(
                RichText::new(code)
                    .size(11.5)
                    .monospace()
                    .color(Color32::from_rgb(203, 213, 225)),
            )
            .selectable(true)
            .wrap(),
        );
    });
    ui.add_space(3.0);
}
