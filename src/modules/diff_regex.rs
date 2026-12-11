use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::secondary_button;
use crate::ui_kit::{
    bg_elevated, code_block_frame, input_shell, pill_badge, segmented_tab, surface_card,
    text_muted, text_primary, STATUS_DANGER, STATUS_SUCCESS,
};
use egui::{Context, RichText, Ui};
use regex::RegexBuilder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRegexTab {
    Regex,
    Diff,
}

pub struct DiffRegexModule;

#[derive(Debug, Clone, PartialEq, Eq)]
enum DiffOp<'a> {
    Same(&'a str),
    Remove(&'a str),
    Add(&'a str),
}

fn compute_line_diff<'a>(left: &'a str, right: &'a str) -> Vec<DiffOp<'a>> {
    let a: Vec<&str> = left.lines().collect();
    let b: Vec<&str> = right.lines().collect();
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                1 + dp[i + 1][j + 1]
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffOp::Same(a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffOp::Remove(a[i]));
            i += 1;
        } else {
            out.push(DiffOp::Add(b[j]));
            j += 1;
        }
    }
    while i < n {
        out.push(DiffOp::Remove(a[i]));
        i += 1;
    }
    while j < m {
        out.push(DiffOp::Add(b[j]));
        j += 1;
    }
    out
}

impl HubModule for DiffRegexModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "diff-regex",
            name: "Diff & Regex",
            description: "Live regex match tester and line-by-line text diff",
            icon: "±",
            category: ModuleCategory::Tools,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Diff & Regex Lab").size(14.5).strong().color(text_primary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if segmented_tab(ui, state.diff_regex_tab == DiffRegexTab::Diff, "Text Diff")
                    .clicked()
                {
                    state.diff_regex_tab = DiffRegexTab::Diff;
                }
                if segmented_tab(ui, state.diff_regex_tab == DiffRegexTab::Regex, "Regex Tester")
                    .clicked()
                {
                    state.diff_regex_tab = DiffRegexTab::Regex;
                }
            });
        });

        ui.add_space(8.0);
        match state.diff_regex_tab {
            DiffRegexTab::Regex => render_regex(ui, state),
            DiffRegexTab::Diff => render_diff(ui, state),
        }
    }
}

fn render_regex(ui: &mut Ui, state: &mut HubState) {
    ui.horizontal(|ui| {
        ui.allocate_ui(egui::vec2((ui.available_width() - 160.0).max(120.0), 0.0), |ui| {
            input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.regex_pattern)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("Regex pattern (e.g. (\\w+)@(\\w+\\.\\w+))"),
                );
            });
        });
        ui.checkbox(&mut state.regex_case_i, "i");
        ui.checkbox(&mut state.regex_multiline, "m");
    });

    ui.add_space(6.0);
    input_shell(ui, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut state.regex_input)
                .frame(false)
                .desired_rows(5)
                .desired_width(f32::INFINITY)
                .hint_text("Paste test text here..."),
        );
    });

    ui.add_space(8.0);
    if state.regex_pattern.is_empty() {
        ui.label(RichText::new("Enter a regex pattern above.").size(12.0).color(text_muted()));
        return;
    }

    match RegexBuilder::new(&state.regex_pattern)
        .case_insensitive(state.regex_case_i)
        .multi_line(state.regex_multiline)
        .build()
    {
        Ok(re) => {
            let matches: Vec<_> = re.captures_iter(&state.regex_input).take(100).collect();
            pill_badge(
                ui,
                &format!("{} match(es)", matches.len()),
                bg_elevated(),
                if matches.is_empty() { text_muted() } else { STATUS_SUCCESS },
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (idx, cap) in matches.iter().enumerate() {
                    if let Some(m) = cap.get(0) {
                        surface_card(ui, |ui| {
                            ui.label(
                                RichText::new(format!("#{} [{}..{}]: {}", idx + 1, m.start(), m.end(), m.as_str()))
                                    .size(12.0)
                                    .monospace()
                                    .color(text_primary()),
                            );
                            if cap.len() > 1 {
                                let groups: Vec<String> = (1..cap.len())
                                    .filter_map(|g| cap.get(g).map(|x| format!("${g}={}", x.as_str())))
                                    .collect();
                                if !groups.is_empty() {
                                    ui.label(
                                        RichText::new(groups.join("  "))
                                            .size(11.0)
                                            .monospace()
                                            .color(text_muted()),
                                    );
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
            });
        }
        Err(e) => {
            pill_badge(ui, &format!("Invalid regex: {e}"), bg_elevated(), STATUS_DANGER);
        }
    }
}

fn render_diff(ui: &mut Ui, state: &mut HubState) {
    ui.horizontal(|ui| {
        let half = ((ui.available_width() - 8.0) * 0.5).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(half);
            ui.label(RichText::new("Original").size(11.5).color(text_muted()));
            input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut state.diff_left)
                        .frame(false)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("Left text..."),
                );
            });
        });
        ui.vertical(|ui| {
            ui.set_width(half);
            ui.label(RichText::new("Modified").size(11.5).color(text_muted()));
            input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut state.diff_right)
                        .frame(false)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("Right text..."),
                );
            });
        });
    });

    ui.add_space(6.0);
    let ops = compute_line_diff(&state.diff_left, &state.diff_right);
    let added = ops.iter().filter(|o| matches!(o, DiffOp::Add(_))).count();
    let removed = ops.iter().filter(|o| matches!(o, DiffOp::Remove(_))).count();

    let mut do_swap = false;
    ui.horizontal(|ui| {
        pill_badge(ui, &format!("+{added}"), bg_elevated(), STATUS_SUCCESS);
        pill_badge(ui, &format!("-{removed}"), bg_elevated(), STATUS_DANGER);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_button(ui, "Swap").clicked() {
                do_swap = true;
            }
        });
    });

    ui.add_space(6.0);
    code_block_frame(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_width(ui.available_width());
            for op in ops {
                let (prefix, line, col) = match op {
                    DiffOp::Same(l) => ("  ", l, egui::Color32::from_rgb(156, 163, 175)),
                    DiffOp::Add(l) => ("+ ", l, STATUS_SUCCESS),
                    DiffOp::Remove(l) => ("- ", l, STATUS_DANGER),
                };
                ui.label(
                    RichText::new(format!("{prefix}{line}"))
                        .size(11.5)
                        .monospace()
                        .color(col),
                );
            }
        });
    });
    if do_swap {
        std::mem::swap(&mut state.diff_left, &mut state.diff_right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_diff_detects_add_and_remove() {
        let ops = compute_line_diff("a\nb\nc", "a\nx\nc\nd");
        assert!(ops.contains(&DiffOp::Remove("b")));
        assert!(ops.contains(&DiffOp::Add("x")));
        assert!(ops.contains(&DiffOp::Add("d")));
    }
}
