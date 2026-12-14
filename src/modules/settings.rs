use crate::app::{DockSide, FontStyle, HubState, ModuleConfig, SettingsTab, TabAnimStyle, AnimSpeed};
use crate::module_api::{HubModule, ModuleCategory, ModuleMeta};
use crate::modules::{danger_button, primary_action, secondary_button};
use crate::ui_kit::{
    active_accent, active_accent_bg, active_accent_border, apply_hud_style_with_theme, bg_elevated,
    bg_hover, bg_surface, border_strong, border_subtle, input_shell, pill_badge, segmented_tab,
    set_custom_accent, set_theme_bg, surface_card, text_muted, text_primary, text_secondary,
    AccentTheme,
};
use egui::{Align2, Context, FontId, RichText, Rounding, Stroke, Ui, Vec2};

pub struct SettingsModule;

const WORKSPACE_PRESETS: &[(&str, Option<&[&str]>)] = &[
    (
        "Dev",
        Some(&[
            "launcher",
            "dev-scratch",
            "ports",
            "monitor",
            "clipboard",
            "notes",
            "colorpicker",
            "agent-hud",
        ]),
    ),
    ("Gaming", Some(&["monitor", "media", "timer", "launcher"])),
    ("Focus", Some(&["timer", "notes", "media", "launcher", "agent-hud"])),
    ("All", None),
];

fn accent_swatch_button(ui: &mut Ui, theme: AccentTheme, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(108.0_f32, 34.0_f32), egui::Sense::click());
    let bg = if selected {
        theme.bg()
    } else if resp.hovered() {
        bg_hover()
    } else {
        bg_surface()
    };
    let border = Stroke::new(
        1.0_f32,
        if selected {
            theme.accent()
        } else if resp.hovered() {
            border_strong()
        } else {
            border_subtle()
        },
    );
    ui.painter().rect(rect, Rounding::same(8.0_f32), bg, border);

    let dot_center = egui::pos2(rect.left() + 16.0_f32, rect.center().y);
    ui.painter().circle_filled(dot_center, 6.5_f32, theme.accent());
    if selected {
        ui.painter()
            .circle_stroke(dot_center, 9.0_f32, Stroke::new(1.5_f32, text_primary()));
    }

    ui.painter().text(
        egui::pos2(rect.left() + 31.0_f32, rect.center().y),
        Align2::LEFT_CENTER,
        theme.name(),
        FontId::proportional(12.0_f32),
        text_primary(),
    );
    resp
}

fn divider(ui: &mut Ui) {
    ui.add_space(6.0_f32);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(
        r.left()..=r.right(),
        r.top(),
        Stroke::new(1.0_f32, border_subtle()),
    );
    ui.add_space(6.0_f32);
}

impl HubModule for SettingsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "settings",
            name: "Settings",
            description: "General, appearance, modules, and keyboard shortcuts",
            icon: "⚙",
            category: ModuleCategory::System,
            default_pinned: false,
        }
    }

    fn render(&self, ui: &mut Ui, ctx: &Context, state: &mut HubState) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Settings").size(14.5_f32).strong().color(text_primary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (tab, label) in [
                    (SettingsTab::Shortcuts, "Shortcuts"),
                    (SettingsTab::Modules, "Modules"),
                    (SettingsTab::Appearance, "Appearance"),
                    (SettingsTab::General, "General"),
                ] {
                    if segmented_tab(ui, state.settings_tab == tab, label).clicked() {
                        state.settings_tab = tab;
                    }
                }
            });
        });

        ui.add_space(10.0_f32);

        egui::ScrollArea::vertical().show(ui, |ui| match state.settings_tab {
            SettingsTab::General => render_general_tab(ui, ctx, state),
            SettingsTab::Appearance => render_appearance_tab(ui, ctx, state),
            SettingsTab::Modules => render_modules_tab(ui, state),
            SettingsTab::Shortcuts => render_shortcuts_tab(ui, state),
        });
    }
}

fn render_general_tab(ui: &mut Ui, ctx: &Context, state: &mut HubState) {
    surface_card(ui, |ui| {
        // Pin to Top
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Pin to Top (Always on Top)").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Keep Aladen Hub floating above other windows and apps")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.checkbox(&mut state.always_on_top, "").changed() {
                    let level = if state.always_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    };
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                    state.save_settings();
                }
            });
        });

        divider(ui);

        // Mini Mode Edge Pin
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Mini Mode Edge Pin").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Choose dock rail side & snap to screen edge as a slim mini bar")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (side, label) in [
                    (DockSide::Bottom, "Bottom"),
                    (DockSide::Top, "Top"),
                    (DockSide::Right, "Right"),
                    (DockSide::Left, "Left"),
                ] {
                    if segmented_tab(ui, state.dock_side == side, label).clicked() {
                        state.dock_side = side;
                        state.save_settings();
                        state.notify(&format!("Docked to {label} edge"));
                    }
                }
            });
        });

        divider(ui);

        // Lock Modules Tab Position
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Fix Modules Tab Position").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Keep the modules tab bar fixed on the selected side when dragging")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if state.dock_side_locked { "Fixed" } else { "Auto on Drag" };
                if segmented_tab(ui, state.dock_side_locked, lbl).clicked() {
                    state.dock_side_locked = !state.dock_side_locked;
                    state.save_settings();
                    state.notify(if state.dock_side_locked {
                        "Modules tab position fixed"
                    } else {
                        "Modules tab position unlocked"
                    });
                }
            });
        });

        divider(ui);

        // Launch on Startup
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Launch on Startup").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Automatically start Aladen Hub when you sign into Windows")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.checkbox(&mut state.auto_launch, "").changed() {
                    if let Err(e) = state.apply_auto_launch(state.auto_launch) {
                        state.notify(&format!("Startup setting failed: {e}"));
                    } else {
                        state.save_settings();
                        state.notify(if state.auto_launch {
                            "Enabled launch on Windows startup"
                        } else {
                            "Disabled launch on Windows startup"
                        });
                    }
                }
            });
        });
    });

    ui.add_space(10.0_f32);

    surface_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Reset All Settings").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Restore default theme, opacity, animation, pin state, and module order")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if danger_button(ui, "↺ Reset Defaults").clicked() {
                    state.reset_all_settings(ctx);
                    state.notify("Restored default settings");
                }
            });
        });
    });
}

const SURFACE_PRESETS: &[(&str, [u8; 3])] = &[
    ("Charcoal", [22, 24, 29]),
    ("Obsidian", [13, 15, 20]),
    ("Midnight", [15, 23, 42]),
    ("Forest", [16, 28, 24]),
    ("Burgundy", [28, 18, 22]),
];

fn render_appearance_tab(ui: &mut Ui, ctx: &Context, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.label(RichText::new("Accent Color").size(13.0_f32).strong().color(text_primary()));
        ui.add_space(8.0_f32);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0_f32, 8.0_f32);
            for theme in AccentTheme::ALL {
                let selected = state.custom_accent.is_none() && state.accent_theme == theme;
                if accent_swatch_button(ui, theme, selected).clicked() && !selected {
                    state.accent_theme = theme;
                    state.custom_accent = None;
                    set_custom_accent(None);
                    apply_hud_style_with_theme(ctx, theme);
                    state.save_settings();
                    state.notify(&format!("Theme set to {}", theme.name()));
                }
            }
        });

        ui.add_space(8.0_f32);
        ui.horizontal(|ui| {
            let cur = active_accent();
            let mut custom_rgb = state.custom_accent.unwrap_or([cur.r(), cur.g(), cur.b()]);
            ui.label(RichText::new("Custom Accent").size(12.0_f32).color(text_secondary()));
            if ui.color_edit_button_srgb(&mut custom_rgb).changed() {
                state.custom_accent = Some(custom_rgb);
                set_custom_accent(Some(custom_rgb));
                apply_hud_style_with_theme(ctx, state.accent_theme);
                state.save_settings();
            }
            ui.label(
                RichText::new(format!(
                    "#{:02X}{:02X}{:02X}",
                    custom_rgb[0], custom_rgb[1], custom_rgb[2]
                ))
                .size(11.5_f32)
                .monospace()
                .color(text_muted()),
            );
            if state.custom_accent.is_some() && secondary_button(ui, "Reset").clicked() {
                state.custom_accent = None;
                set_custom_accent(None);
                apply_hud_style_with_theme(ctx, state.accent_theme);
                state.save_settings();
            }
        });

        divider(ui);

        ui.label(
            RichText::new("Background & Surface")
                .size(13.0_f32)
                .strong()
                .color(text_primary()),
        );
        ui.add_space(6.0_f32);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0_f32, 6.0_f32);
            for &(label, rgb) in SURFACE_PRESETS {
                let selected = state.theme_bg == rgb;
                if segmented_tab(ui, selected, label).clicked() && !selected {
                    state.theme_bg = rgb;
                    set_theme_bg(rgb);
                    apply_hud_style_with_theme(ctx, state.accent_theme);
                    state.save_settings();
                    state.notify(&format!("Surface set to {label}"));
                }
            }
        });

        ui.add_space(8.0_f32);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Custom Background")
                    .size(12.0_f32)
                    .color(text_secondary()),
            );
            if ui.color_edit_button_srgb(&mut state.theme_bg).changed() {
                set_theme_bg(state.theme_bg);
                apply_hud_style_with_theme(ctx, state.accent_theme);
                state.save_settings();
            }
            ui.label(
                RichText::new(format!(
                    "#{:02X}{:02X}{:02X}",
                    state.theme_bg[0], state.theme_bg[1], state.theme_bg[2]
                ))
                .size(11.5_f32)
                .monospace()
                .color(text_muted()),
            );
            if state.theme_bg != [22, 24, 29] && secondary_button(ui, "Reset").clicked() {
                state.theme_bg = [22, 24, 29];
                set_theme_bg(state.theme_bg);
                apply_hud_style_with_theme(ctx, state.accent_theme);
                state.save_settings();
            }
        });

        divider(ui);

        // Window Opacity
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Window Opacity").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Adjust glass background opacity (30%–100%)")
                        .size(11.5_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}%", state.window_opacity))
                        .size(12.0_f32)
                        .monospace()
                        .color(text_secondary()),
                );
                if ui
                    .add(egui::Slider::new(&mut state.window_opacity, 30..=100).show_value(false))
                    .changed()
                {
                    state.save_settings();
                }
            });
        });

        divider(ui);

        ui.label(RichText::new("Typography").size(13.0_f32).strong().color(text_primary()));
        ui.add_space(6.0_f32);

        // Font Style
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Font Style").size(12.5_f32).strong());
                ui.label(
                    RichText::new("Switch primary typeface across the HUD")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for style in [
                    FontStyle::Classic,
                    FontStyle::Mono,
                    FontStyle::System,
                    FontStyle::Inter,
                ] {
                    if segmented_tab(ui, state.font_style == style, style.label()).clicked() {
                        state.font_style = style;
                        state.save_settings();
                    }
                }
            });
        });

        ui.add_space(6.0_f32);

        // Font Size (staged via draft + Apply so dragging does not rescale under cursor)
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Font Size").size(12.5_f32).strong());
                ui.label(
                    RichText::new("Scale UI text and controls (85%–145%)")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let pending = state.font_size_draft != state.font_size_pct;
                if primary_action(ui, "Apply", pending).clicked() {
                    state.font_size_pct = state.font_size_draft;
                    state.save_settings();
                    state.notify(&format!("Font size set to {}%", state.font_size_pct));
                }
                if secondary_button(ui, "Reset").clicked()
                    && (state.font_size_draft != 100 || state.font_size_pct != 100)
                {
                    state.font_size_draft = 100;
                    state.font_size_pct = 100;
                    state.save_settings();
                }
                ui.label(
                    RichText::new(format!("{}%", state.font_size_draft))
                        .size(12.0_f32)
                        .monospace()
                        .color(if pending {
                            state.accent_theme.accent()
                        } else {
                            text_secondary()
                        }),
                );
                ui.add(
                    egui::Slider::new(&mut state.font_size_draft, 85..=145)
                        .step_by(5.0)
                        .show_value(false),
                );
            });
        });

        divider(ui);

        ui.label(RichText::new("Animations").size(13.0_f32).strong().color(text_primary()));
        ui.add_space(6.0_f32);

        // Tab Switch Style
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Tab Switch Style").size(12.5_f32).strong());
                ui.label(
                    RichText::new("Motion when switching between modules")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (style, label) in [
                    (TabAnimStyle::None, "None"),
                    (TabAnimStyle::Fade, "Fade"),
                    (TabAnimStyle::Slide, "Slide"),
                    (TabAnimStyle::Lamp, "Magic Lamp"),
                ] {
                    if segmented_tab(ui, state.tab_anim_style == style, label).clicked() {
                        state.tab_anim_style = style;
                        state.save_settings();
                    }
                }
            });
        });

        ui.add_space(6.0_f32);

        // Animation Speed
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Animation Speed").size(12.5_f32).strong());
                ui.label(
                    RichText::new("Duration multiplier for UI transitions")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (spd, label) in [
                    (AnimSpeed::Smooth, "Smooth"),
                    (AnimSpeed::Normal, "Normal"),
                    (AnimSpeed::Fast, "Fast"),
                ] {
                    if segmented_tab(ui, state.anim_speed == spd, label).clicked() {
                        state.anim_speed = spd;
                        state.save_settings();
                    }
                }
            });
        });

        ui.add_space(6.0_f32);

        // Reduce Motion
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Reduce Motion").size(12.5_f32).strong());
                ui.label(
                    RichText::new("Disable tab and window animations for instant transitions")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.checkbox(&mut state.reduce_motion, "").changed() {
                    state.save_settings();
                }
            });
        });
    });
}

fn render_modules_tab(ui: &mut Ui, state: &mut HubState) {
    if let Some(res) = state.ai_ask.take_group_result() {
        match res {
            Ok(pairs) if !pairs.is_empty() => {
                let count = pairs.len();
                for (id, grp) in pairs {
                    let default_pinned = state
                        .registered_modules
                        .iter()
                        .find(|m| m.id == id)
                        .map(|m| m.default_pinned)
                        .unwrap_or(false);
                    let entry = state
                        .module_configs
                        .entry(id)
                        .or_insert_with(|| ModuleConfig::default_for(default_pinned));
                    entry.group = grp;
                }
                state.dock_grouped = true;
                state.save_settings();
                state.notify(&format!("AI grouped {count} modules"));
            }
            Ok(_) => state.notify("AI returned no valid module groups"),
            Err(e) => state.notify(&format!("AI Group failed: {e}")),
        }
    }
    let ai_grouping = state.ai_ask.is_grouping();
    if ai_grouping {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }

    surface_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Workspace Presets").size(13.0_f32).strong());
                ui.label(
                    RichText::new("Apply curated pinned dock layouts in one click")
                        .size(11.0_f32)
                        .color(text_muted()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for &(name, ids) in WORKSPACE_PRESETS.iter().rev() {
                    if secondary_button(ui, name).clicked() {
                        for m in &state.registered_modules {
                            if m.id == "settings" {
                                continue;
                            }
                            let pin = ids.map(|list| list.contains(&m.id)).unwrap_or(true);
                            let entry = state
                                .module_configs
                                .entry(m.id.to_string())
                                .or_insert_with(|| ModuleConfig::default_for(m.default_pinned));
                            entry.pinned = pin;
                            if pin {
                                entry.enabled = true;
                            }
                        }
                        state.save_settings();
                        state.notify(&format!("Applied \"{name}\" dock layout"));
                    }
                }
            });
        });
    });

    ui.add_space(8.0_f32);

    ui.horizontal(|ui| {
        let has_q = !state.settings_modules_filter.is_empty();
        let right_reserve = if has_q { 336.0_f32 } else { 274.0_f32 };
        let search_w = (ui.available_width() - right_reserve).max(100.0_f32);
        ui.allocate_ui(egui::vec2(search_w, 0.0_f32), |ui| {
            input_shell(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.settings_modules_filter)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("Filter modules..."),
                );
            });
        });
        if has_q && secondary_button(ui, "Clear").clicked() {
            state.settings_modules_filter.clear();
        }
        if segmented_tab(ui, state.dock_grouped, "Group Dock")
            .on_hover_text("Cluster & separate dock icons by their assigned group")
            .clicked()
        {
            state.dock_grouped = !state.dock_grouped;
            state.save_settings();
        }
        if secondary_button(ui, if ai_grouping { "AI..." } else { "✨ AI Group" })
            .on_hover_text("Use local 0.5B AI model to auto-group modules")
            .clicked()
            && !ai_grouping
        {
            let mods: Vec<(String, String)> = state
                .registered_modules
                .iter()
                .filter(|m| m.id != "settings")
                .map(|m| (m.id.to_string(), m.description.to_string()))
                .collect();
            state.ai_ask.auto_group_modules_async(
                mods,
                &state.ai_endpoint,
                &state.ai_model,
                &state.ai_api_key,
            );
            state.notify("Running local AI module grouping...");
        }
        if secondary_button(ui, "Auto Group")
            .on_hover_text("Assign default groups (Core, Dev, Tools, System)")
            .clicked()
        {
            for m in &state.registered_modules {
                if m.id == "settings" {
                    continue;
                }
                let grp = match m.id {
                    "launcher" | "agent-hud" | "ai-ask" | "notes" => "Core",
                    "dev-scratch" | "ports" | "tasks" | "api-tester" | "diff-regex" => "Dev",
                    "monitor" | "bluetooth" | "quick-actions" => "System",
                    _ => "Tools",
                };
                let entry = state
                    .module_configs
                    .entry(m.id.to_string())
                    .or_insert_with(|| ModuleConfig::default_for(m.default_pinned));
                entry.group = grp.to_string();
            }
            state.dock_grouped = true;
            state.save_settings();
            state.notify("Assigned default dock groups");
        }
    });

    ui.add_space(8.0_f32);

    let q = state.settings_modules_filter.trim().to_lowercase();
    const GROUP_CYCLE: &[&str] = &["", "Core", "Dev", "Tools", "System"];

    surface_card(ui, |ui| {
        let mut swap_req: Option<(usize, usize)> = None;
        let order_len = state.module_order.len();
        let order_snapshot = state.module_order.clone();
        let mut shown = 0usize;
        let pointer_pos = ui.ctx().input(|i| i.pointer.interact_pos());
        let pointer_down = ui.ctx().input(|i| i.pointer.primary_down());
        if !pointer_down && state.dragging_module_id.is_some() {
            state.dragging_module_id = None;
            state.save_settings();
        }
        let mut row_rects: Vec<(usize, String, egui::Rect)> = Vec::new();

        for (idx, mod_id) in order_snapshot.iter().enumerate() {
            if mod_id == "settings" {
                continue;
            }
            let Some(meta) = state.registered_modules.iter().find(|m| m.id == mod_id.as_str()).cloned() else {
                continue;
            };
            let cfg_group = state
                .module_configs
                .get(mod_id.as_str())
                .map(|c| c.group.as_str())
                .unwrap_or("");
            if !q.is_empty()
                && !meta.name.to_lowercase().contains(&q)
                && !meta.id.to_lowercase().contains(&q)
                && !meta.description.to_lowercase().contains(&q)
                && !cfg_group.to_lowercase().contains(&q)
            {
                continue;
            }
            let cfg = state
                .module_configs
                .entry(mod_id.clone())
                .or_insert_with(|| ModuleConfig::default_for(meta.default_pinned));
            let mut changed = false;

            if shown > 0 {
                divider(ui);
            }
            shown += 1;

            let is_dragging = state.dragging_module_id.as_deref() == Some(mod_id.as_str());
            let row_resp = egui::Frame::none()
                .fill(if is_dragging {
                    active_accent_bg()
                } else {
                    egui::Color32::TRANSPARENT
                })
                .stroke(if is_dragging {
                    Stroke::new(1.0_f32, active_accent_border())
                } else {
                    Stroke::NONE
                })
                .rounding(Rounding::same(6.0_f32))
                .inner_margin(egui::Margin::symmetric(4.0_f32, 2.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Drag handle (⋮⋮)
                        let (handle_rect, handle_resp) = ui.allocate_exact_size(
                            Vec2::new(18.0_f32, 28.0_f32),
                            egui::Sense::drag(),
                        );
                        if handle_resp.hovered() || is_dragging {
                            ui.ctx().set_cursor_icon(if is_dragging {
                                egui::CursorIcon::Grabbing
                            } else {
                                egui::CursorIcon::Grab
                            });
                        }
                        if handle_resp.drag_started() {
                            state.dragging_module_id = Some(mod_id.clone());
                        }
                        let dot_col = if is_dragging || handle_resp.hovered() {
                            active_accent()
                        } else {
                            text_muted()
                        };
                        for dy in [-5.0_f32, 0.0_f32, 5.0_f32] {
                            for dx in [-2.5_f32, 2.5_f32] {
                                ui.painter().circle_filled(
                                    egui::pos2(handle_rect.center().x + dx, handle_rect.center().y + dy),
                                    1.3_f32,
                                    dot_col,
                                );
                            }
                        }

                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(meta.name)
                                    .size(12.5_f32)
                                    .strong()
                                    .color(text_primary()),
                            );
                            ui.label(
                                RichText::new(meta.description)
                                    .size(11.0_f32)
                                    .color(text_muted()),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.checkbox(&mut cfg.enabled, "Show").changed() {
                                changed = true;
                            }
                            if segmented_tab(ui, cfg.mini_pinned, "Mini").clicked() {
                                cfg.mini_pinned = !cfg.mini_pinned;
                                changed = true;
                            }
                            if segmented_tab(ui, cfg.pinned, "Pin").clicked() {
                                cfg.pinned = !cfg.pinned;
                                changed = true;
                            }
                            let grp_lbl = if cfg.group.is_empty() {
                                "Group: —".to_string()
                            } else {
                                cfg.group.clone()
                            };
                            if segmented_tab(ui, !cfg.group.is_empty(), &grp_lbl)
                                .on_hover_text("Click to cycle dock group (None / Core / Dev / Tools / System)")
                                .clicked()
                            {
                                let cur_pos = GROUP_CYCLE
                                    .iter()
                                    .position(|&g| g.eq_ignore_ascii_case(&cfg.group))
                                    .unwrap_or(0);
                                cfg.group = GROUP_CYCLE[(cur_pos + 1) % GROUP_CYCLE.len()].to_string();
                                changed = true;
                            }
                            if idx + 1 < order_len && secondary_button(ui, "↓").clicked() {
                                swap_req = Some((idx, idx + 1));
                            }
                            if idx > 0 && secondary_button(ui, "↑").clicked() {
                                swap_req = Some((idx, idx - 1));
                            }
                        });
                    });
                });

            row_rects.push((idx, mod_id.clone(), row_resp.response.rect));

            if changed {
                state.save_settings();
            }
        }

        if let (Some(drag_id), Some(pos)) = (state.dragging_module_id.clone(), pointer_pos) {
            if let Some(drag_idx) = state.module_order.iter().position(|id| id == &drag_id) {
                for (target_idx, target_id, rect) in row_rects {
                    if target_id != drag_id && rect.contains(pos) {
                        swap_req = Some((drag_idx, target_idx));
                        break;
                    }
                }
            }
        }

        if shown == 0 {
            ui.label(
                RichText::new("No modules match your filter.")
                    .size(12.0_f32)
                    .color(text_muted()),
            );
        }

        if let Some((a, b)) = swap_req {
            let item = state.module_order.remove(a);
            state.module_order.insert(b, item);
            state.save_settings();
        }
    });
}

fn render_shortcuts_tab(ui: &mut Ui, state: &mut HubState) {
    surface_card(ui, |ui| {
        ui.label(RichText::new("System-Wide Global Hotkeys (Any App)").size(13.0_f32).strong());
        ui.add_space(6.0_f32);
        let system_wide = [
            ("Summon / Tuck HUD", "Ctrl + Shift + Space"),
            ("Open Color Picker", "Ctrl + Shift + C"),
            ("Open OCR", "Ctrl + Shift + O"),
            ("Open AI Ask", "Ctrl + Shift + A"),
        ];
        for (idx, (label, keys)) in system_wide.iter().enumerate() {
            if idx > 0 {
                divider(ui);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(*label).size(12.5_f32).color(text_secondary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill_badge(ui, keys, bg_elevated(), state.accent_theme.accent());
                });
            });
        }
    });

    ui.add_space(8.0_f32);

    surface_card(ui, |ui| {
        ui.label(RichText::new("In-App Shortcuts").size(13.0_f32).strong());
        ui.add_space(6.0_f32);
        let globals = [
            ("Open Command Palette", "Ctrl + K"),
            ("Quick Switch Dock Tab", "Alt + 1..9"),
            ("Cancel Eyedropper / Close Palette", "Esc"),
        ];
        for (idx, (label, keys)) in globals.iter().enumerate() {
            if idx > 0 {
                divider(ui);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(*label).size(12.5_f32).color(text_secondary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill_badge(ui, keys, bg_elevated(), state.accent_theme.accent());
                });
            });
        }
    });

    ui.add_space(8.0_f32);

    surface_card(ui, |ui| {
        ui.label(RichText::new("Module Shortcuts").size(13.0_f32).strong());
        ui.add_space(6.0_f32);
        let mut slot = 1usize;
        for mod_id in &state.module_order {
            if mod_id == "settings" {
                continue;
            }
            if let Some(meta) = state.registered_modules.iter().find(|m| m.id == mod_id.as_str()) {
                if slot > 1 {
                    divider(ui);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(meta.name).size(12.5_f32).color(text_secondary()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let key_lbl = if slot <= 9 {
                            format!("Alt + {slot}")
                        } else {
                            "—".to_string()
                        };
                        pill_badge(ui, &key_lbl, bg_elevated(), text_muted());
                    });
                });
                slot += 1;
            }
        }
    });
}
