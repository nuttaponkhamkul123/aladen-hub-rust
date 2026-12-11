use crate::app::HubState;
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    input_shell, surface_card, active_accent, STATUS_DANGER, text_muted, text_primary, text_secondary,
};
use egui::{Context, RichText, Ui};
use std::sync::{Mutex, OnceLock};

const MAX_EXPR_LENGTH: usize = 500;
const MAX_PAREN_DEPTH: usize = 32;
const MAX_HISTORY_ITEMS: usize = 15;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Func(String),
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            let mut dot_count = 0;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                if chars[i] == '.' {
                    dot_count += 1;
                }
                i += 1;
            }
            if dot_count > 1 {
                return Err("Invalid number".into());
            }
            let raw: String = chars[start..i].iter().collect();
            let val = raw.parse::<f64>().map_err(|_| "Invalid number".to_string())?;
            tokens.push(Token::Num(val));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect::<String>().to_ascii_lowercase();
            match name.as_str() {
                "pi" => tokens.push(Token::Num(std::f64::consts::PI)),
                "e" => tokens.push(Token::Num(std::f64::consts::E)),
                _ => tokens.push(Token::Func(name)),
            }
            continue;
        }
        let tok = match c {
            '+' => Token::Plus,
            '-' | '−' => Token::Minus,
            '*' | '×' => Token::Star,
            '/' | '÷' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            _ => return Err(format!("Unexpected character: {c}")),
        };
        tokens.push(tok);
        i += 1;
    }

    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    paren_depth: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            paren_depth: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn starts_factor(tok: Option<&Token>) -> bool {
        matches!(
            tok,
            Some(Token::Num(_)) | Some(Token::Func(_)) | Some(Token::LParen)
        )
    }

    fn parse_expression(&mut self) -> Result<f64, String> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut left = self.parse_factor()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.next();
                    left *= self.parse_factor()?;
                }
                Some(Token::Slash) => {
                    self.next();
                    let right = self.parse_factor()?;
                    if right == 0.0 {
                        return Err("Division by zero".into());
                    }
                    left /= right;
                }
                Some(Token::Percent) => {
                    self.next();
                    let right = self.parse_factor()?;
                    if right == 0.0 {
                        return Err("Division by zero".into());
                    }
                    left %= right;
                }
                _ if Self::starts_factor(self.peek()) => {
                    left *= self.parse_factor()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<f64, String> {
        let mut sign = 1.0_f64;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                }
                Token::Minus => {
                    self.next();
                    sign = -sign;
                }
                _ => break,
            }
        }

        let mut base = self.parse_primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exponent = self.parse_factor()?;
            base = base.powf(exponent);
        }
        Ok(sign * base)
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        let tok = self
            .next()
            .ok_or_else(|| "Unexpected end of expression".to_string())?;
        match tok {
            Token::Num(v) => Ok(v),
            Token::LParen => {
                self.paren_depth += 1;
                if self.paren_depth > MAX_PAREN_DEPTH {
                    return Err(format!("Parenthesis nesting exceeds {MAX_PAREN_DEPTH}"));
                }
                let val = self.parse_expression()?;
                self.paren_depth -= 1;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Missing closing parenthesis".into());
                }
                Ok(val)
            }
            Token::Func(name) => {
                if !matches!(self.next(), Some(Token::LParen)) {
                    return Err(format!("{name}() requires parentheses"));
                }
                self.paren_depth += 1;
                if self.paren_depth > MAX_PAREN_DEPTH {
                    return Err(format!("Parenthesis nesting exceeds {MAX_PAREN_DEPTH}"));
                }
                let val = self.parse_expression()?;
                self.paren_depth -= 1;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Missing closing parenthesis".into());
                }
                match name.as_str() {
                    "sqrt" => Ok(val.sqrt()),
                    "abs" => Ok(val.abs()),
                    "floor" => Ok(val.floor()),
                    "ceil" => Ok(val.ceil()),
                    "round" => Ok(val.round()),
                    "sin" => Ok(val.sin()),
                    "cos" => Ok(val.cos()),
                    "tan" => Ok(val.tan()),
                    "asin" => Ok(val.asin()),
                    "acos" => Ok(val.acos()),
                    "atan" => Ok(val.atan()),
                    "log" => Ok(val.log10()),
                    "ln" => Ok(val.ln()),
                    "exp" => Ok(val.exp()),
                    _ => Err(format!("Unknown function: {name}")),
                }
            }
            _ => Err("Unexpected token".into()),
        }
    }
}

pub fn eval_expr(input: &str) -> Result<f64, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Empty".into());
    }
    if trimmed.len() > MAX_EXPR_LENGTH {
        return Err(format!("Expression too long (max {MAX_EXPR_LENGTH} chars)"));
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return Err("Empty".into());
    }
    let mut parser = Parser::new(tokens);
    let result = parser.parse_expression()?;
    if parser.pos < parser.tokens.len() {
        return Err("Unexpected trailing input".into());
    }
    if !result.is_finite() {
        return Err("Undefined".into());
    }
    Ok(if result == 0.0 { 0.0 } else { result })
}

fn format_number(n: f64) -> String {
    if !n.is_finite() {
        return "Undefined".into();
    }
    let clean = if n == 0.0 { 0.0 } else { n };
    if clean.fract() == 0.0 && clean.abs() < 1e15 {
        return format!("{:.0}", clean);
    }
    let s = format!("{clean}");
    if s.len() > 14 {
        format!("{clean:.10}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else {
        s
    }
}

#[derive(Clone)]
struct CalcHistoryItem {
    expr: String,
    result: String,
}

fn calc_history() -> &'static Mutex<Vec<CalcHistoryItem>> {
    static HISTORY: OnceLock<Mutex<Vec<CalcHistoryItem>>> = OnceLock::new();
    HISTORY.get_or_init(|| Mutex::new(Vec::new()))
}

fn record_history(expr: &str, result: &str) {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut list) = calc_history().lock() {
        list.retain(|item| item.expr != trimmed);
        list.insert(
            0,
            CalcHistoryItem {
                expr: trimmed.to_string(),
                result: result.to_string(),
            },
        );
        list.truncate(MAX_HISTORY_ITEMS);
    }
}

pub struct CalculatorModule;

impl HubModule for CalculatorModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "calculator",
            name: "Calculator",
            description: "Recursive-descent math evaluator with parentheses, powers, and history",
            icon: "🧮",
            category: ModuleCategory::Tools,
            default_pinned: true,
        }
    }

    fn render(&self, ui: &mut Ui, _ctx: &Context, state: &mut HubState) {
        let eval_res = eval_expr(&state.calc_expr);
        let (has_valid_result, display_result, err_msg) = match &eval_res {
            Ok(v) => {
                let formatted = format_number(*v);
                state.calc_result = formatted.clone();
                (true, formatted, None)
            }
            Err(e) => {
                if state.calc_expr.trim().is_empty() {
                    state.calc_result.clear();
                    (false, String::new(), None)
                } else {
                    (false, String::new(), Some(e.clone()))
                }
            }
        };

        let mut commit_now = false;

        surface_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Expression (+, -, *, /, %, ^, (), unary -, sqrt/sin/cos/ln/log)")
                        .size(11.5)
                        .color(text_muted()),
                );
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                input_shell(ui, |ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.calc_expr)
                            .frame(false)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("2*(3+4)^2 or -5.5 % 2")
                            .desired_width((ui.available_width() - 96.0).max(160.0)),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit_now = true;
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        state.calc_expr.clear();
                    }
                });

                if primary_action(ui, "=", has_valid_result).clicked() {
                    commit_now = true;
                }
                if secondary_button(ui, "C").clicked() {
                    state.calc_expr.clear();
                    state.calc_result.clear();
                }
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if let Some(ref err) = err_msg {
                    ui.label(
                        RichText::new(err)
                            .size(13.0)
                            .monospace()
                            .color(STATUS_DANGER),
                    );
                } else if has_valid_result {
                    ui.label(
                        RichText::new(format!("= {display_result}"))
                            .size(22.0)
                            .monospace()
                            .strong()
                            .color(active_accent()),
                    );
                } else {
                    ui.label(
                        RichText::new("Enter commits to history · Esc clears")
                            .size(12.0)
                            .color(text_muted()),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled_ui(has_valid_result, |ui| secondary_button(ui, "Copy"))
                        .inner
                        .clicked()
                    {
                        state.clipboard.write_text(&display_result);
                        state.notify(&format!("Copied {display_result}"));
                    }
                });
            });
        });

        if commit_now && has_valid_result {
            record_history(&state.calc_expr, &display_result);
            state.calc_expr = display_result.clone();
        }

        ui.add_space(10.0);

        // Calculation History List with 1-click Copy
        surface_card(ui, |ui| {
            let mut history_snapshot = calc_history().lock().unwrap().clone();
            let mut clear_history = false;

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("History")
                        .size(12.5)
                        .strong()
                        .color(text_secondary()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !history_snapshot.is_empty() && danger_button(ui, "Clear").clicked() {
                        clear_history = true;
                    }
                });
            });

            if clear_history {
                if let Ok(mut list) = calc_history().lock() {
                    list.clear();
                }
                history_snapshot.clear();
                state.notify("Cleared calculation history");
            }

            ui.add_space(6.0);

            if history_snapshot.is_empty() {
                ui.label(
                    RichText::new("Press Enter or click = to save calculations to history")
                        .size(11.5)
                        .color(text_muted()),
                );
            } else {
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for item in &history_snapshot {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&item.expr)
                                                .monospace()
                                                .size(12.0)
                                                .color(text_secondary()),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Click to recall expression")
                                    .clicked()
                                {
                                    state.calc_expr = item.expr.clone();
                                }

                                ui.label(
                                    RichText::new(format!("= {}", item.result))
                                        .monospace()
                                        .strong()
                                        .size(12.5)
                                        .color(text_primary()),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if secondary_button(ui, "Copy").clicked() {
                                            state.clipboard.write_text(&item.result);
                                            state.notify(&format!("Copied {}", item.result));
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                        }
                    });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_precedence_and_parentheses() {
        assert!((eval_expr("2 + 3 * 4").unwrap() - 14.0).abs() < 1e-9);
        assert!((eval_expr("(2 + 3) * 4").unwrap() - 20.0).abs() < 1e-9);
        assert!((eval_expr("2 * (3 + 4)^2").unwrap() - 98.0).abs() < 1e-9);
        assert!((eval_expr("2(3+4)").unwrap() - 14.0).abs() < 1e-9);
    }

    #[test]
    fn parser_unary_power_modulo_decimals() {
        assert!((eval_expr("-5 + 2.5").unwrap() - (-2.5)).abs() < 1e-9);
        assert!((eval_expr("--3").unwrap() - 3.0).abs() < 1e-9);
        assert!((eval_expr("-2^2").unwrap() - (-4.0)).abs() < 1e-9);
        assert!((eval_expr("(-2)^2").unwrap() - 4.0).abs() < 1e-9);
        assert!((eval_expr("2^3^2").unwrap() - 512.0).abs() < 1e-9);
        assert!((eval_expr("10 % 3").unwrap() - 1.0).abs() < 1e-9);
        assert!((eval_expr("sqrt(144)").unwrap() - 12.0).abs() < 1e-9);
    }

    #[test]
    fn parser_errors() {
        assert!(eval_expr("1 / 0").is_err());
        assert!(eval_expr("1 % 0").is_err());
        assert!(eval_expr("(1 + 2").is_err());
        assert!(eval_expr("1 + 2)").is_err());
        assert!(eval_expr("").is_err());
    }
}
