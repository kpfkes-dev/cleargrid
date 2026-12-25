#![forbid(unsafe_code)]

//! Clean-room modal/floating dialogs for ClearGrid v1.1:
//! - Format Cells (`Ctrl+1`)
//! - Find & Replace (`Ctrl+F` / `Ctrl+H`)

use agent_bridge::COMMAND_CATALOG;
use egui::{Color32, Context, Rect, Stroke, Vec2, Window};
use settings_engine::{AppSettings, CalcMode, RefStyle, ThemeMode as PrefTheme, WorkbookSettings};

use crate::app_model::{
    BorderPreset, CellStyle, CondFormatRule, CondOp, CondPreset, DesktopModel, HAlign, NumberFmt,
    ValidationKind, ValidationRuleDef,
};
use crate::theme::Tokens;

#[derive(Default)]
pub struct CondFmtDialogState {
    pub open: bool,
    pub op: usize,
    pub threshold: String,
    pub preset: usize,
}

#[derive(Default)]
pub struct ValidationDialogState {
    pub open: bool,
    pub kind: ValidationKind,
    pub min: String,
    pub max: String,
    pub list_csv: String,
}

#[derive(Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
}

pub struct FormatDialogState {
    pub open: bool,
    pub draft: CellStyle,
}

impl Default for FormatDialogState {
    fn default() -> Self {
        Self {
            open: false,
            draft: CellStyle::default(),
        }
    }
}

pub struct FindDialogState {
    pub open: bool,
    pub replace_mode: bool,
    pub query: String,
    pub replacement: String,
    pub match_case: bool,
    pub cursor: usize,
}

impl Default for FindDialogState {
    fn default() -> Self {
        Self {
            open: false,
            replace_mode: false,
            query: String::new(),
            replacement: String::new(),
            match_case: false,
            cursor: 0,
        }
    }
}

const FG_PRESETS: &[(&str, Option<[u8; 3]>)] = &[
    ("Auto", None),
    ("Ink", Some([0x1B, 0x20, 0x28])),
    ("Emerald", Some([0x0E, 0x6E, 0x48])),
    ("Red", Some([0xB3, 0x26, 0x1E])),
    ("Blue", Some([0x15, 0x5E, 0xB8])),
];

const BG_PRESETS: &[(&str, Option<[u8; 3]>)] = &[
    ("None", None),
    ("Mint", Some([0xD8, 0xF3, 0xE6])),
    ("Sand", Some([0xFF, 0xF3, 0xCD])),
    ("Rose", Some([0xFD, 0xE2, 0xE1])),
    ("Slate", Some([0xE4, 0xE9, 0xF0])),
];

pub fn show_format_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut FormatDialogState,
    cell_label: &str,
) -> Option<CellStyle> {
    if !state.open {
        return None;
    }
    let mut apply = None;
    let mut open = state.open;
    Window::new(format!("Format Cells — {cell_label}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 320.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

            ui.label(egui::RichText::new("Font Style").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                ui.toggle_value(&mut state.draft.bold, "Bold");
                ui.toggle_value(&mut state.draft.italic, "Italic");
                ui.toggle_value(&mut state.draft.underline, "Underline");
            });

            ui.separator();
            ui.label(egui::RichText::new("Alignment").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.draft.align, HAlign::Auto, "Auto");
                ui.selectable_value(&mut state.draft.align, HAlign::Left, "Left");
                ui.selectable_value(&mut state.draft.align, HAlign::Center, "Center");
                ui.selectable_value(&mut state.draft.align, HAlign::Right, "Right");
            });

            ui.separator();
            ui.label(egui::RichText::new("Number Format").strong().color(tokens.text_primary));
            egui::Grid::new("num_fmt_grid").num_columns(3).show(ui, |ui| {
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::General, "General");
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::Number2, "0.00");
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::Currency, "$0.00");
                ui.end_row();
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::Percent, "0.0%");
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::Date, "Date");
                ui.selectable_value(&mut state.draft.num_fmt, NumberFmt::Text, "Text");
                ui.end_row();
            });

            ui.separator();
            ui.label(egui::RichText::new("Borders").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.draft.border, BorderPreset::None, "None");
                ui.selectable_value(&mut state.draft.border, BorderPreset::All, "All");
                ui.selectable_value(&mut state.draft.border, BorderPreset::Bottom, "Bottom");
                ui.selectable_value(&mut state.draft.border, BorderPreset::ThickBox, "Box");
            });

            ui.separator();
            ui.label(egui::RichText::new("Text Color").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                for &(name, col) in FG_PRESETS {
                    let selected = state.draft.fg_rgb == col;
                    let swatch = col
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or(tokens.text_primary);
                    let btn = egui::Button::new(
                        egui::RichText::new(name).size(11.0).color(tokens.text_primary),
                    )
                    .stroke(if selected {
                        Stroke::new(2.0, tokens.accent)
                    } else {
                        Stroke::new(1.0, swatch)
                    });
                    if ui.add(btn).clicked() {
                        state.draft.fg_rgb = col;
                    }
                }
            });

            ui.label(egui::RichText::new("Fill Color").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                for &(name, col) in BG_PRESETS {
                    let selected = state.draft.bg_rgb == col;
                    let fill = col
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or(tokens.bg_input);
                    let lbl_col = if col.is_some() {
                        Color32::from_rgb(0x1B, 0x20, 0x28)
                    } else {
                        tokens.text_primary
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(name).size(11.0).color(lbl_col),
                    )
                    .fill(fill)
                    .stroke(if selected {
                        Stroke::new(2.0, tokens.accent)
                    } else {
                        Stroke::new(1.0, tokens.border)
                    });
                    if ui.add(btn).clicked() {
                        state.draft.bg_rgb = col;
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    apply = Some(state.draft);
                }
                if ui.button("Reset").clicked() {
                    state.draft = CellStyle::default();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                });
            });
        });

    if apply.is_some() {
        state.open = false;
    } else if !open {
        state.open = false;
    }
    apply
}

/// Renders Find & Replace dialog. Returns `Some((row, col))` when navigating to a match.
pub fn show_find_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut FindDialogState,
    model: &mut DesktopModel,
    active_cell: (u32, u32),
) -> Option<(u32, u32)> {
    if !state.open {
        return None;
    }
    let mut jump = None;
    let mut open = state.open;
    let title = if state.replace_mode {
        "Find & Replace"
    } else {
        "Find"
    };
    Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(340.0, if state.replace_mode { 200.0 } else { 150.0 }))
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-24.0, 194.0))
        .show(ctx, |ui| {
            let hits = model.find_matches(&state.query, state.match_case);
            ui.horizontal(|ui| {
                ui.label("Find:   ");
                ui.add(egui::TextEdit::singleline(&mut state.query).desired_width(220.0));
            });
            if state.replace_mode {
                ui.horizontal(|ui| {
                    ui.label("Replace:");
                    ui.add(egui::TextEdit::singleline(&mut state.replacement).desired_width(220.0));
                });
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.match_case, "Match case");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let count_txt = if state.query.is_empty() {
                        String::new()
                    } else {
                        format!("{} match(es)", hits.len())
                    };
                    ui.label(egui::RichText::new(count_txt).size(11.0).color(tokens.text_secondary));
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Find Next").clicked() && !hits.is_empty() {
                    let idx = state.cursor % hits.len();
                    jump = Some(hits[idx]);
                    state.cursor = (idx + 1) % hits.len();
                }
                if state.replace_mode {
                    if ui.button("Replace").clicked() {
                        let target = if hits.contains(&active_cell) {
                            Some(active_cell)
                        } else {
                            hits.first().copied()
                        };
                        if let Some((r, c)) = target {
                            model.replace_cell(r, c, &state.query, &state.replacement, state.match_case);
                            jump = Some((r, c));
                        }
                    }
                    if ui.button("Replace All").clicked() {
                        model.replace_all(&state.query, &state.replacement, state.match_case);
                    }
                } else if ui.button("Replace...").clicked() {
                    state.replace_mode = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
    jump
}

pub fn show_cond_fmt_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut CondFmtDialogState,
    model: &mut DesktopModel,
    bounds: (u32, u32, u32, u32),
    range_label: &str,
) {
    if !state.open {
        return;
    }
    let ops = [CondOp::GreaterThan, CondOp::LessThan, CondOp::Equal, CondOp::Contains];
    let presets = [
        CondPreset::GreenFill,
        CondPreset::YellowFill,
        CondPreset::RedFill,
        CondPreset::AccentBold,
        CondPreset::DataBarBlue,
        CondPreset::DataBarGreen,
        CondPreset::IconSetArrows,
    ];
    let mut open = state.open;
    Window::new(format!("Conditional Formatting — {range_label}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(400.0, 240.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new("Add Rule").strong().color(tokens.text_primary));
            ui.horizontal(|ui| {
                ui.label("When cell");
                for (i, op) in ops.iter().enumerate() {
                    ui.selectable_value(&mut state.op, i, op.label());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Value:");
                ui.add(egui::TextEdit::singleline(&mut state.threshold).desired_width(140.0));
            });
            ui.horizontal(|ui| {
                ui.label("Style:");
                for (i, pr) in presets.iter().enumerate() {
                    ui.selectable_value(&mut state.preset, i, pr.label());
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Add Rule").clicked() && !state.threshold.trim().is_empty() {
                    model.cond_rules.push(CondFormatRule {
                        r0: bounds.0,
                        c0: bounds.1,
                        r1: bounds.2,
                        c1: bounds.3,
                        op: ops[state.op.min(3)],
                        threshold: state.threshold.trim().to_owned(),
                        preset: presets[state.preset.min(3)],
                    });
                    model.status_msg = format!("Added rule on {range_label}");
                }
                if ui.button("Clear All").clicked() {
                    model.cond_rules.clear();
                    model.status_msg = "Cleared conditional rules".to_owned();
                }
            });
            ui.separator();
            ui.label(
                egui::RichText::new(format!("Active Rules ({})", model.cond_rules.len()))
                    .strong()
                    .color(tokens.text_primary),
            );
            let mut remove_idx = None;
            egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                if model.cond_rules.is_empty() {
                    ui.label(egui::RichText::new("No rules yet.").size(11.5).color(tokens.text_secondary));
                } else {
                    for (idx, r) in model.cond_rules.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "R{}C{}:R{}C{}  {} \"{}\"  →  {}",
                                    r.r0, r.c0, r.r1, r.c1, r.op.label(), r.threshold, r.preset.label()
                                ))
                                .size(11.5),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Delete").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        });
                    }
                }
            });
            if let Some(i) = remove_idx {
                model.cond_rules.remove(i);
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
}

pub fn show_validation_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut ValidationDialogState,
    model: &mut DesktopModel,
    bounds: (u32, u32, u32, u32),
    range_label: &str,
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    Window::new(format!("Data Validation — {range_label}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(370.0, 230.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new("Allow:").strong().color(tokens.text_primary));
            ui.horizontal_wrapped(|ui| {
                for k in [
                    ValidationKind::Any,
                    ValidationKind::WholeNumber,
                    ValidationKind::Decimal,
                    ValidationKind::List,
                    ValidationKind::TextLength,
                ] {
                    ui.selectable_value(&mut state.kind, k, k.label());
                }
            });
            ui.separator();
            match state.kind {
                ValidationKind::Any => {
                    ui.label(
                        egui::RichText::new("Any value is permitted.")
                            .size(11.5)
                            .color(tokens.text_secondary),
                    );
                }
                ValidationKind::List => {
                    ui.label("Allowed values (comma-separated):");
                    ui.add(egui::TextEdit::singleline(&mut state.list_csv).desired_width(320.0));
                }
                ValidationKind::WholeNumber | ValidationKind::Decimal | ValidationKind::TextLength => {
                    ui.horizontal(|ui| {
                        ui.label("Min:");
                        ui.add(egui::TextEdit::singleline(&mut state.min).desired_width(90.0));
                        ui.label("Max:");
                        ui.add(egui::TextEdit::singleline(&mut state.max).desired_width(90.0));
                    });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    let rule = ValidationRuleDef {
                        kind: state.kind,
                        min: state.min.clone(),
                        max: state.max.clone(),
                        list_csv: state.list_csv.clone(),
                    };
                    for r in bounds.0..=bounds.2 {
                        for c in bounds.1..=bounds.3 {
                            if state.kind == ValidationKind::Any {
                                model.validations.remove(&(r, c));
                            } else {
                                model.validations.insert((r, c), rule.clone());
                            }
                        }
                    }
                    model.status_msg = format!("Validation '{}' on {range_label}", state.kind.label());
                    state.open = false;
                }
                if ui.button("Clear").clicked() {
                    for r in bounds.0..=bounds.2 {
                        for c in bounds.1..=bounds.3 {
                            model.validations.remove(&(r, c));
                        }
                    }
                    model.status_msg = format!("Cleared validation on {range_label}");
                    state.open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
}

pub fn show_command_palette(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut CommandPaletteState,
) -> Option<&'static str> {
    if !state.open {
        return None;
    }
    let mut picked = None;
    let mut open = state.open;
    Window::new("Command Search (Ctrl+K)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(470.0, 360.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, 14.0))
        .show(ctx, |ui| {
            let te = egui::TextEdit::singleline(&mut state.query)
                .desired_width(ui.available_width())
                .hint_text("Type a command (e.g. format, zoom, cond, xray)...");
            let r = ui.add(te);
            if state.query.is_empty() {
                r.request_focus();
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            let q = state.query.trim().to_lowercase();
            let matches: Vec<_> = COMMAND_CATALOG
                .iter()
                .filter(|c| {
                    q.is_empty()
                        || c.label.to_lowercase().contains(&q)
                        || c.id.to_lowercase().contains(&q)
                        || c.description.to_lowercase().contains(&q)
                })
                .take(9)
                .collect();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for spec in matches {
                    let row_w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 28.0), egui::Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, 4.0, tokens.bg_hover);
                    }
                    let label_galley = ui.painter().layout_no_wrap(
                        spec.label.to_owned(),
                        egui::FontId::proportional(12.0),
                        tokens.text_primary,
                    );
                    let lx = rect.left() + 10.0;
                    let cy = rect.center().y;
                    let label_w = label_galley.size().x;
                    ui.painter().galley(
                        egui::Pos2::new(lx, cy - label_galley.size().y * 0.5),
                        label_galley,
                        tokens.text_primary,
                    );
                    ui.painter().text(
                        egui::Pos2::new(lx + label_w + 10.0, cy),
                        egui::Align2::LEFT_CENTER,
                        spec.description,
                        egui::FontId::proportional(11.0),
                        tokens.text_secondary,
                    );
                    if !spec.shortcut.is_empty() {
                        ui.painter().text(
                            egui::Pos2::new(rect.right() - 10.0, cy),
                            egui::Align2::RIGHT_CENTER,
                            spec.shortcut,
                            egui::FontId::proportional(10.5),
                            tokens.text_secondary,
                        );
                    }
                    if resp.clicked() {
                        picked = Some(spec.id);
                    }
                }
            });
        });
    if picked.is_some() || !open {
        state.open = false;
    }
    picked
}

pub const SETTINGS_CATEGORY_KEYS: &[&str] = &[
    "opt_cat_general",
    "opt_cat_formulas",
    "opt_cat_data",
    "opt_cat_proofing",
    "opt_cat_save",
    "opt_cat_language",
    "opt_cat_accessibility",
    "opt_cat_advanced",
    "opt_cat_ribbon",
    "opt_cat_qat",
    "opt_cat_addins",
    "opt_cat_trust",
];

#[derive(Debug, Clone)]
pub struct SettingsDialogState {
    pub open: bool,
    pub category: usize,
    pub app: AppSettings,
    pub wb: WorkbookSettings,
    pub allow_plugins: bool,
    pub allow_vba: bool,
    pub spell_check: bool,
    pub a11y_hints: bool,
}

impl Default for SettingsDialogState {
    fn default() -> Self {
        Self {
            open: false,
            category: 0,
            app: AppSettings::default(),
            wb: WorkbookSettings::default(),
            allow_plugins: true,
            allow_vba: false,
            spell_check: true,
            a11y_hints: true,
        }
    }
}

/// Two-pane Options modal backed by `settings-engine`. Returns `true` on OK.
pub fn show_settings_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut SettingsDialogState,
) -> bool {
    if !state.open {
        return false;
    }
    let mut accepted = false;
    let mut open = state.open;
    let loc = i18n_locales::locale_spec(&state.app.locale).code;
    let tr = |k: &'static str| i18n_locales::ui_text(loc, k);
    Window::new(tr("options_title"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(680.0, 440.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let (acc, close) = draw_settings_pane(ui, tokens, state, false);
            if acc {
                accepted = true;
            }
            if close {
                state.open = false;
            }
        });
    if !open {
        state.open = false;
    }
    accepted
}

/// Reusable two-pane 12-category Options panel (used in both modal and `File Backstage -> Options`).
/// Returns `(applied, close_requested)`.
pub fn draw_settings_pane(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut SettingsDialogState,
    embedded: bool,
) -> (bool, bool) {
    let mut accepted = false;
    let mut close_req = false;
    let loc = i18n_locales::locale_spec(&state.app.locale).code;
    let tr = |k: &'static str| i18n_locales::ui_text(loc, k);
    let cats: Vec<&'static str> = SETTINGS_CATEGORY_KEYS.iter().map(|k| tr(k)).collect();
    let pane_h = if embedded { 470.0 } else { 352.0 };
    ui.horizontal(|ui| {
        // Left category rail
        egui::Frame::new()
            .fill(tokens.bg_card)
            .stroke(Stroke::new(1.0, tokens.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.set_min_width(196.0);
                ui.set_min_height(pane_h);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (idx, cat) in cats.iter().enumerate() {
                        let active = state.category == idx;
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(192.0, 26.0),
                            egui::Sense::click(),
                        );
                        if active {
                            ui.painter().rect_filled(rect, 3.0, tokens.bg_active);
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 5.0),
                                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 5.0),
                                ],
                                Stroke::new(2.0, tokens.accent),
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 3.0, tokens.bg_hover);
                        }
                        ui.painter().text(
                            egui::Pos2::new(rect.left() + 10.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            *cat,
                            egui::FontId::proportional(11.5),
                            if active { tokens.text_primary } else { tokens.text_secondary },
                        );
                        if resp.clicked() {
                            state.category = idx;
                        }
                    }
                });
            });

        ui.add_space(12.0);

        // Right scrollable settings pane
        ui.vertical(|ui| {
            ui.set_min_width(if embedded { 560.0 } else { 430.0 });
            ui.set_min_height(pane_h);
            let heading = cats.get(state.category).copied().unwrap_or(cats[0]);
            ui.label(
                egui::RichText::new(heading)
                    .size(16.0)
                    .strong()
                    .color(tokens.text_primary),
            );
            ui.separator();
            ui.add_space(4.0);

            egui::ScrollArea::vertical().max_height(pane_h - 42.0).show(ui, |ui| {
                match state.category {
                            0 => {
                                ui.label(egui::RichText::new(tr("opt_theme")).strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::System, tr("opt_theme_system"));
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::Light, tr("opt_theme_light"));
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::Dark, tr("opt_theme_dark"));
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(tr("opt_default_font")).strong());
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut state.app.default_font).desired_width(170.0));
                                    ui.label(tr("opt_size"));
                                    let mut sz = state.app.default_font_size as u32;
                                    if ui.add(egui::DragValue::new(&mut sz).range(6..=72)).changed() {
                                        state.app.default_font_size = settings_engine::clamp_font_size(sz);
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(tr("opt_sheets_new")).strong());
                                let mut sc = state.app.default_sheet_count as u32;
                                if ui.add(egui::DragValue::new(&mut sc).range(1..=32)).changed() {
                                    state.app.default_sheet_count = settings_engine::clamp_sheet_count(sc);
                                }
                            }
                            1 => {
                                ui.label(egui::RichText::new(tr("opt_calc_mode")).strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::Automatic, tr("opt_calc_auto"));
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::AutomaticExceptTables, tr("opt_calc_except_tables"));
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::Manual, tr("opt_calc_manual"));
                                });
                                ui.add_space(8.0);
                                ui.checkbox(&mut state.wb.iterative, tr("opt_iterative"));
                                ui.horizontal(|ui| {
                                    ui.label(tr("opt_max_iter"));
                                    ui.add(egui::DragValue::new(&mut state.wb.max_iter).range(1..=10000));
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("opt_max_delta"));
                                    ui.add(egui::DragValue::new(&mut state.wb.max_change).speed(0.0001));
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(tr("opt_ref_style")).strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.wb.ref_style, RefStyle::A1, "A1");
                                    ui.selectable_value(&mut state.wb.ref_style, RefStyle::R1C1, "R1C1");
                                });
                            }
                            2 => {
                                ui.checkbox(&mut state.wb.precision_as_displayed, tr("opt_precision_displayed"));
                                ui.label(
                                    egui::RichText::new("CSV/TSV import and Data Validation run in an offline sandbox without network requests.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            3 => {
                                ui.checkbox(&mut state.spell_check, tr("opt_spell_check"));
                                ui.label(
                                    egui::RichText::new("Dictionary follows the selected interface language.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            4 => {
                                ui.checkbox(&mut state.app.autosave_enabled, tr("opt_autosave"));
                                ui.horizontal(|ui| {
                                    ui.label(tr("opt_autosave_interval"));
                                    let mut iv = state.app.autosave_interval_secs;
                                    if ui.add(egui::DragValue::new(&mut iv).range(10..=3600)).changed() {
                                        state.app.autosave_interval_secs = settings_engine::clamp_autosave_secs(iv);
                                    }
                                });
                            }
                            5 => {
                                ui.label(egui::RichText::new(tr("opt_language_label")).strong());
                                ui.add_space(4.0);
                                for code in i18n_locales::supported_locales() {
                                    ui.selectable_value(
                                        &mut state.app.locale,
                                        (*code).to_owned(),
                                        i18n_locales::locale_display_name(code),
                                    );
                                }
                            }
                            6 => {
                                ui.checkbox(&mut state.a11y_hints, tr("opt_a11y_hints"));
                                ui.label(
                                    egui::RichText::new("Text contrast >= 4.5:1 and icon contrast >= 3.0:1 are enforced by automated tests.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            7 => {
                                ui.label(
                                    egui::RichText::new("Engine: native Rust, #![forbid(unsafe_code)], virtualized 1,048,576 x 16,384 grid.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new("Budgets: desktop RAM < 100 MB, core/CLI < 40 MB, binary < 25 MB.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            8 | 9 => {
                                ui.label(
                                    egui::RichText::new("All commands route through the unified agent-bridge::commands catalog (UI / CLI / MCP).")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new("Quick Access: AutoSave, Save, Undo, Redo, Command Search (Ctrl+K).")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            10 => {
                                ui.checkbox(&mut state.allow_plugins, tr("opt_allow_plugins"));
                                ui.label(
                                    egui::RichText::new("Plugins pass WASM header validation with WASI access blocked.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            11 => {
                                ui.label(egui::RichText::new(tr("opt_macro_security")).strong());
                                ui.checkbox(&mut state.allow_vba, tr("opt_allow_vba"));
                                ui.checkbox(&mut state.allow_plugins, tr("opt_allow_udf"));
                                ui.label(
                                    egui::RichText::new("VBA is disabled by default; network formulas run in a fail-closed offline sandbox.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                _ => {}
            }
            });
        });
    });

    ui.separator();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !embedded && ui.button(tr("options_cancel")).clicked() {
                close_req = true;
            }
            let ok_lbl = if embedded { "Apply Settings" } else { "OK" };
            let ok_btn = egui::Button::new(
                egui::RichText::new(ok_lbl).color(tokens.text_on_accent),
            )
            .fill(tokens.accent)
            .corner_radius(4.0);
            if ui.add(ok_btn).clicked() {
                state.app.normalize();
                accepted = true;
                if !embedded {
                    close_req = true;
                }
            }
        });
    });
    (accepted, close_req)
}

#[derive(Debug, Clone)]
pub struct InsertFnDialogState {
    pub open: bool,
    pub query: String,
    pub category: usize,
    pub selected: String,
}

impl Default for InsertFnDialogState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            category: 0,
            selected: "SUM".to_owned(),
        }
    }
}

/// Live searchable catalog of all 505 built-in `functions-core` functions.
pub fn show_insert_fn_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut InsertFnDialogState,
) -> Option<String> {
    if !state.open {
        return None;
    }
    let mut chosen = None;
    let mut open = state.open;
    let total = crate::fn_catalog::FUNCTION_CATALOG.len();
    Window::new(format!("Insert Function ({total} functions)"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(540.0, 420.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .desired_width(ui.available_width())
                    .hint_text("Search function name (e.g. XLOOKUP, PMT, LINEST, GROUPBY)..."),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for (i, cat) in crate::fn_catalog::CATEGORIES.iter().enumerate() {
                    let active = state.category == i;
                    let btn = egui::Button::new(
                        egui::RichText::new(*cat)
                            .size(11.0)
                            .color(if active { tokens.text_on_accent } else { tokens.text_secondary }),
                    )
                    .fill(if active { tokens.accent } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(3.0);
                    if ui.add(btn).clicked() {
                        state.category = i;
                    }
                }
            });
            ui.separator();

            let q = state.query.trim().to_ascii_uppercase();
            let active_cat = crate::fn_catalog::CATEGORIES.get(state.category).copied().unwrap_or("All");
            let matches: Vec<_> = crate::fn_catalog::FUNCTION_CATALOG
                .iter()
                .filter(|e| {
                    (active_cat == "All" || e.category == active_cat)
                        && (q.is_empty() || e.name.contains(&q))
                })
                .collect();

            ui.label(
                egui::RichText::new(format!("Matches: {}", matches.len()))
                    .size(10.5)
                    .color(tokens.text_secondary),
            );
            egui::ScrollArea::vertical().max_height(225.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for entry in matches.iter().take(120) {
                    let active = state.selected == entry.name;
                    let rw = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(rw, 24.0), egui::Sense::click());
                    if active {
                        ui.painter().rect_filled(rect, 3.0, tokens.bg_active);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 3.0, tokens.bg_hover);
                    }
                    ui.painter().text(
                        egui::Pos2::new(rect.left() + 8.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        entry.name,
                        egui::FontId::monospace(11.5),
                        if active { tokens.accent } else { tokens.text_primary },
                    );
                    ui.painter().text(
                        egui::Pos2::new(rect.right() - 10.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        entry.category,
                        egui::FontId::proportional(10.5),
                        tokens.text_secondary,
                    );
                    if resp.double_clicked() {
                        chosen = Some(entry.name.to_owned());
                    } else if resp.clicked() {
                        state.selected = entry.name.to_owned();
                    }
                }
            });

            ui.separator();
            let hint = crate::fn_catalog::syntax_hint(&state.selected);
            ui.label(egui::RichText::new(hint).monospace().size(11.5).color(tokens.text_primary));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                    if ui.button("Insert").clicked() {
                        chosen = Some(state.selected.clone());
                    }
                });
            });
        });
    if chosen.is_some() || !open {
        state.open = false;
    }
    chosen
}

#[derive(Debug, Clone, Default)]
pub struct NameManagerState {
    pub open: bool,
    pub new_name: String,
    pub new_ref: String,
}

pub fn show_name_manager_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut NameManagerState,
    model: &mut DesktopModel,
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    Window::new("Name Manager")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(460.0, 310.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut state.new_name).desired_width(140.0).hint_text("Name (e.g. TaxRate)"));
                ui.add(egui::TextEdit::singleline(&mut state.new_ref).desired_width(180.0).hint_text("Sheet1!$A$1:$A$10"));
                if ui.button("Add").clicked() && !state.new_name.trim().is_empty() && !state.new_ref.trim().is_empty() {
                    let k = state.new_name.trim().to_owned();
                    let v = state.new_ref.trim().to_owned();
                    model.named_ranges.insert(k.clone(), v);
                    model.status_msg = format!("Defined name: {k}");
                    state.new_name.clear();
                    state.new_ref.clear();
                }
            });
            ui.separator();
            let mut del_key = None;
            egui::ScrollArea::vertical().max_height(185.0).show(ui, |ui| {
                if model.named_ranges.is_empty() {
                    ui.label(egui::RichText::new("No defined names yet.").color(tokens.text_secondary));
                } else {
                    for (k, v) in &model.named_ranges {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(k).strong().size(11.5));
                            ui.label(egui::RichText::new("→").color(tokens.text_secondary));
                            ui.label(egui::RichText::new(v).monospace().size(11.5).color(tokens.text_secondary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Delete").clicked() {
                                    del_key = Some(k.clone());
                                }
                            });
                        });
                    }
                }
            });
            if let Some(k) = del_key {
                model.named_ranges.remove(&k);
                model.status_msg = format!("Deleted name: {k}");
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone)]
pub struct GoalSeekDialogState {
    pub open: bool,
    pub target_cell: String,
    pub goal_value: String,
    pub changing_cell: String,
    pub result_msg: String,
}

impl Default for GoalSeekDialogState {
    fn default() -> Self {
        Self {
            open: false,
            target_cell: "B4".to_owned(),
            goal_value: "100".to_owned(),
            changing_cell: "B2".to_owned(),
            result_msg: String::new(),
        }
    }
}

pub fn show_goal_seek_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut GoalSeekDialogState,
    model: &mut DesktopModel,
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    Window::new("Goal Seek / Solver")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 225.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Grid::new("goal_seek_grid")
                .num_columns(2)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    ui.label("Set cell:");
                    ui.add(egui::TextEdit::singleline(&mut state.target_cell).desired_width(140.0));
                    ui.end_row();
                    ui.label("To value:");
                    ui.add(egui::TextEdit::singleline(&mut state.goal_value).desired_width(140.0));
                    ui.end_row();
                    ui.label("By changing:");
                    ui.add(egui::TextEdit::singleline(&mut state.changing_cell).desired_width(140.0));
                    ui.end_row();
                });
            if !state.result_msg.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&state.result_msg).size(11.5).color(tokens.accent));
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Solve").clicked() {
                    let t_rc = crate::app_model::parse_a1_ref(&state.target_cell);
                    let c_rc = crate::app_model::parse_a1_ref(&state.changing_cell);
                    let g = state.goal_value.trim().parse::<f64>();
                    match (t_rc, c_rc, g) {
                        (Some(trc), Some(crc), Ok(goal)) => {
                            match model.run_goal_seek(trc, goal, crc) {
                                Ok(v) => state.result_msg = format!("Converged: {} = {v:.4}", state.changing_cell),
                                Err(e) => state.result_msg = e,
                            }
                        }
                        _ => state.result_msg = "Invalid cell reference or target number".to_owned(),
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone)]
pub struct TextToColsDialogState {
    pub open: bool,
    pub delim_idx: usize,
    pub custom: String,
}

impl Default for TextToColsDialogState {
    fn default() -> Self {
        Self {
            open: false,
            delim_idx: 0,
            custom: "|".to_owned(),
        }
    }
}

pub fn show_text_to_cols_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut TextToColsDialogState,
    model: &mut DesktopModel,
    bounds: (u32, u32, u32, u32),
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    let labels = ["Comma (,)", "Semicolon (;)", "Tab (\\t)", "Space", "Custom"];
    let active_delim = match state.delim_idx {
        0 => ',',
        1 => ';',
        2 => '\t',
        3 => ' ',
        _ => state.custom.chars().next().unwrap_or(','),
    };
    Window::new("Text to Columns")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(410.0, 235.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new("Delimiter:").strong());
            ui.horizontal_wrapped(|ui| {
                for (i, lbl) in labels.iter().enumerate() {
                    ui.selectable_value(&mut state.delim_idx, i, *lbl);
                }
            });
            if state.delim_idx == 4 {
                ui.horizontal(|ui| {
                    ui.label("Character:");
                    ui.add(egui::TextEdit::singleline(&mut state.custom).desired_width(48.0));
                });
            }
            ui.separator();
            ui.label(egui::RichText::new("Preview:").size(11.0).color(tokens.text_secondary));
            for r in bounds.0..=bounds.2.min(bounds.0 + 2) {
                let raw = model.raw_of(r, bounds.1);
                let cols: Vec<&str> = raw.split(active_delim).map(str::trim).collect();
                ui.label(
                    egui::RichText::new(format!("R{r}: {}", cols.join("  |  ")))
                        .monospace()
                        .size(11.0)
                        .color(tokens.text_primary),
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply Split").clicked() {
                    model.text_to_columns(bounds.0, bounds.1, bounds.2, active_delim);
                    state.open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone)]
pub struct ChartBuilderDialogState {
    pub open: bool,
    pub chart_type: u8, // 0=Bar, 1=Line, 2=Pie
    pub title: String,
}

impl Default for ChartBuilderDialogState {
    fn default() -> Self {
        Self {
            open: false,
            chart_type: 0,
            title: "Series Summary".to_owned(),
        }
    }
}

pub enum ChartDialogAction {
    None,
    InsertOnSheet,
}

/// Live Bar / Line / Pie chart preview rendered purely via `egui::Painter`.
pub fn show_chart_builder_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut ChartBuilderDialogState,
    model: &DesktopModel,
    bounds: (u32, u32, u32, u32),
) -> ChartDialogAction {
    if !state.open {
        return ChartDialogAction::None;
    }
    let mut action = ChartDialogAction::None;
    let mut open = state.open;
    let (labels, values) = model.numeric_series_in_bounds(bounds.0, bounds.1, bounds.2, bounds.3);
    let palette = [
        tokens.accent,
        Color32::from_rgb(0x2F, 0x7A, 0xB8),
        Color32::from_rgb(0xC8, 0x8A, 0x1E),
        Color32::from_rgb(0xB3, 0x26, 0x1E),
        Color32::from_rgb(0x6C, 0x5B, 0xA6),
    ];
    Window::new("Chart Builder")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(500.0, 360.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Title:");
                ui.add(egui::TextEdit::singleline(&mut state.title).desired_width(180.0));
                ui.separator();
                for (i, lbl) in ["Bar", "Line", "Pie"].iter().enumerate() {
                    let active = state.chart_type as usize == i;
                    let b = egui::Button::new(
                        egui::RichText::new(*lbl)
                            .size(11.5)
                            .color(if active { tokens.text_on_accent } else { tokens.text_primary }),
                    )
                    .fill(if active { tokens.accent } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(3.0);
                    if ui.add(b).clicked() {
                        state.chart_type = i as u8;
                    }
                }
            });
            ui.separator();
            let cw = ui.available_width().max(240.0);
            let (canvas, _) = ui.allocate_exact_size(Vec2::new(cw, 240.0), egui::Sense::hover());
            let p = ui.painter_at(canvas);
            p.rect_filled(canvas, 4.0, tokens.bg_grid);
            p.rect_stroke(canvas, 4.0, Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
            p.text(
                egui::Pos2::new(canvas.center().x, canvas.top() + 16.0),
                egui::Align2::CENTER_CENTER,
                &state.title,
                egui::FontId::proportional(13.0),
                tokens.text_grid,
            );
            let plot = Rect::from_min_max(
                egui::Pos2::new(canvas.left() + 42.0, canvas.top() + 34.0),
                egui::Pos2::new(canvas.right() - 20.0, canvas.bottom() - 28.0),
            );
            if values.is_empty() {
                p.text(
                    plot.center(),
                    egui::Align2::CENTER_CENTER,
                    "No numeric cells in selection",
                    egui::FontId::proportional(12.0),
                    tokens.text_secondary,
                );
            } else {
                let max_v = values.iter().copied().map(f64::abs).fold(1.0_f64, f64::max);
                match state.chart_type {
                    0 => {
                        p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, Color32::from_rgb(0x9A, 0xA4, 0xB2)));
                        p.line_segment([plot.left_top(), plot.left_bottom()], Stroke::new(1.0, Color32::from_rgb(0x9A, 0xA4, 0xB2)));
                        let slot = plot.width() / values.len() as f32;
                        let bw = (slot * 0.62).max(10.0);
                        for (i, &v) in values.iter().enumerate() {
                            let h = ((v.abs() / max_v) as f32 * plot.height()).max(3.0);
                            let cx = plot.left() + slot * (i as f32 + 0.5);
                            let bar = Rect::from_min_max(
                                egui::Pos2::new(cx - bw * 0.5, plot.bottom() - h),
                                egui::Pos2::new(cx + bw * 0.5, plot.bottom()),
                            );
                            p.rect_filled(bar, 2.0, palette[i % palette.len()]);
                            if let Some(lbl) = labels.get(i) {
                                p.text(
                                    egui::Pos2::new(cx, plot.bottom() + 12.0),
                                    egui::Align2::CENTER_CENTER,
                                    lbl,
                                    egui::FontId::proportional(10.0),
                                    tokens.text_grid,
                                );
                            }
                        }
                    }
                    1 => {
                        p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, Color32::from_rgb(0x9A, 0xA4, 0xB2)));
                        let step = if values.len() > 1 {
                            plot.width() / (values.len() - 1) as f32
                        } else {
                            plot.width() * 0.5
                        };
                        let pts: Vec<egui::Pos2> = values
                            .iter()
                            .enumerate()
                            .map(|(i, &v)| {
                                let x = plot.left() + step * i as f32;
                                let y = plot.bottom() - (v.abs() / max_v) as f32 * plot.height();
                                egui::Pos2::new(x, y)
                            })
                            .collect();
                        if pts.len() >= 2 {
                            p.line(pts.clone(), Stroke::new(2.2, tokens.accent));
                        }
                        for (i, &pt) in pts.iter().enumerate() {
                            p.circle_filled(pt, 3.8, tokens.accent);
                            if let Some(lbl) = labels.get(i) {
                                p.text(
                                    egui::Pos2::new(pt.x, plot.bottom() + 12.0),
                                    egui::Align2::CENTER_CENTER,
                                    lbl,
                                    egui::FontId::proportional(10.0),
                                    tokens.text_grid,
                                );
                            }
                        }
                    }
                    _ => {
                        let sum: f64 = values.iter().map(|v| v.abs()).sum::<f64>().max(1e-9);
                        let radius = (plot.height().min(plot.width()) * 0.44).max(20.0);
                        let center = egui::Pos2::new(plot.left() + radius + 30.0, plot.center().y);
                        let mut ang = -std::f32::consts::FRAC_PI_2;
                        for (i, &v) in values.iter().enumerate() {
                            let sweep = ((v.abs() / sum) as f32) * std::f32::consts::TAU;
                            let segs = 16usize;
                            let mut poly = vec![center];
                            for s in 0..=segs {
                                let a = ang + sweep * (s as f32 / segs as f32);
                                poly.push(egui::Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius));
                            }
                            p.add(egui::Shape::convex_polygon(poly, palette[i % palette.len()], Stroke::new(1.0, Color32::WHITE)));
                            // Legend item
                            let ly = plot.top() + 16.0 + (i as f32) * 18.0;
                            let lx = center.x + radius + 32.0;
                            p.rect_filled(Rect::from_min_size(egui::Pos2::new(lx, ly - 5.0), Vec2::splat(10.0)), 2.0, palette[i % palette.len()]);
                            let txt = format!("{}: {:.0}%", labels.get(i).map(String::as_str).unwrap_or(""), (v.abs() / sum) * 100.0);
                            p.text(egui::Pos2::new(lx + 16.0, ly), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(10.5), tokens.text_grid);
                            ang += sweep;
                        }
                    }
                }
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
                let ins_btn = egui::Button::new(
                    egui::RichText::new("Insert on Sheet")
                        .color(tokens.text_on_accent)
                        .strong(),
                )
                .fill(tokens.accent);
                if ui.add(ins_btn).clicked() {
                    action = ChartDialogAction::InsertOnSheet;
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
    action
}

#[derive(Debug, Clone)]
pub struct PivotPaneState {
    pub open: bool,
    pub row_col: usize,
    pub val_col: usize,
    pub agg: usize, // 0=Sum, 1=Count, 2=Avg
}

impl Default for PivotPaneState {
    fn default() -> Self {
        Self {
            open: false,
            row_col: 0,
            val_col: 1,
            agg: 0,
        }
    }
}

impl PivotPaneState {
    pub fn auto_pick_value_col(&mut self, model: &DesktopModel) {
        let max_r = model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
        for c in 1..=6u32 {
            let has_num = (2..=max_r).any(|r| model.display_of(r, c).trim().parse::<f64>().is_ok());
            if has_num {
                self.val_col = (c - 1) as usize;
                return;
            }
        }
    }
}

/// Interactive PivotTable field picker side panel.
pub fn show_pivot_pane(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut PivotPaneState,
    model: &mut DesktopModel,
) {
    if !state.open {
        return;
    }
    egui::SidePanel::right("pivot_pane")
        .exact_width(256.0)
        .resizable(false)
        .frame(egui::Frame::new().fill(tokens.bg_panel).inner_margin(egui::Margin::same(12)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("PivotTable Fields").strong().size(13.0).color(tokens.text_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("X").clicked() {
                        state.open = false;
                    }
                });
            });
            ui.separator();
            ui.label(egui::RichText::new("Rows Field").size(11.0).color(tokens.text_secondary));
            ui.horizontal(|ui| {
                for (idx, lbl) in ["Col A", "Col B", "Col C"].iter().enumerate() {
                    ui.selectable_value(&mut state.row_col, idx, *lbl);
                }
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Values Field").size(11.0).color(tokens.text_secondary));
            ui.horizontal(|ui| {
                for (idx, lbl) in ["Col A", "Col B", "Col C"].iter().enumerate() {
                    ui.selectable_value(&mut state.val_col, idx, *lbl);
                }
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Aggregation").size(11.0).color(tokens.text_secondary));
            ui.horizontal(|ui| {
                for (idx, lbl) in ["Sum", "Count", "Avg"].iter().enumerate() {
                    ui.selectable_value(&mut state.agg, idx, *lbl);
                }
            });
            ui.separator();
            let mut groups: std::collections::BTreeMap<String, Vec<f64>> = std::collections::BTreeMap::new();
            let max_r = model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
            for r in 2..=max_r {
                let k = model.display_of(r, (state.row_col + 1) as u32);
                if k.is_empty() {
                    continue;
                }
                let v = model.display_of(r, (state.val_col + 1) as u32).trim().parse::<f64>().unwrap_or(0.0);
                groups.entry(k).or_default().push(v);
            }
            ui.label(egui::RichText::new("Live Summary").strong().size(11.5));
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (k, vals) in &groups {
                    let res = match state.agg {
                        1 => vals.len() as f64,
                        2 => vals.iter().sum::<f64>() / vals.len().max(1) as f64,
                        _ => vals.iter().sum::<f64>(),
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(k).size(11.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{res:.2}")).monospace().size(11.0).color(tokens.accent));
                        });
                    });
                }
            });
            ui.add_space(8.0);
            let dst_c = model.first_empty_col_right_of(4);
            let c1_lbl = engine_core::col_index_to_label(dst_c).unwrap_or_else(|_| "E".to_owned());
            let c2_lbl = engine_core::col_index_to_label(dst_c + 1).unwrap_or_else(|_| "F".to_owned());
            if ui.button(format!("Write to Columns {c1_lbl}:{c2_lbl}")).clicked() {
                model.set_cell_raw(1, dst_c, "Pivot Key");
                model.set_cell_raw(1, dst_c + 1, "Value");
                for (i, (k, vals)) in groups.iter().enumerate() {
                    let res = match state.agg {
                        1 => vals.len() as f64,
                        2 => vals.iter().sum::<f64>() / vals.len().max(1) as f64,
                        _ => vals.iter().sum::<f64>(),
                    };
                    model.set_cell_raw((i + 2) as u32, dst_c, k);
                    model.set_cell_raw((i + 2) as u32, dst_c + 1, &format!("{res:.2}"));
                }
                model.status_msg = format!("Wrote {} pivot rows to {c1_lbl}:{c2_lbl}", groups.len());
            }
        });
}

#[derive(Debug, Clone, Default)]
pub struct PrintPreviewDialogState {
    pub open: bool,
}

pub fn show_print_preview_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut PrintPreviewDialogState,
    model: &mut DesktopModel,
    landscape: &mut bool,
    print_grid: &mut bool,
    print_headers: &mut bool,
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    Window::new("Print Preview / Page Setup")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(620.0, 420.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Controls left
                ui.vertical(|ui| {
                    ui.set_min_width(196.0);
                    ui.label(egui::RichText::new("Orientation").strong());
                    ui.horizontal(|ui| {
                        ui.selectable_value(landscape, false, "Portrait");
                        ui.selectable_value(landscape, true, "Landscape");
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Paper Size").strong());
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut model.page_size, 0, "A4");
                        ui.selectable_value(&mut model.page_size, 1, "Letter");
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Margins").strong());
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut model.page_margins, 0, "Normal");
                        ui.selectable_value(&mut model.page_margins, 1, "Narrow");
                        ui.selectable_value(&mut model.page_margins, 2, "Wide");
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Scale (%)").strong());
                    ui.add(egui::Slider::new(&mut model.print_scale, 25..=200));
                    ui.checkbox(print_grid, "Print gridlines");
                    ui.checkbox(print_headers, "Print headings");
                    ui.add_space(6.0);
                    ui.label("Header:");
                    ui.add(egui::TextEdit::singleline(&mut model.header_text).desired_width(180.0));
                    ui.label("Footer:");
                    ui.add(egui::TextEdit::singleline(&mut model.footer_text).desired_width(180.0));
                });
                ui.separator();
                // White paper preview right
                let paper_sz = if *landscape {
                    Vec2::new(360.0, 260.0)
                } else {
                    Vec2::new(260.0, 340.0)
                };
                let (paper, _) = ui.allocate_exact_size(Vec2::new(380.0, 348.0), egui::Sense::hover());
                let page = Rect::from_center_size(paper.center(), paper_sz);
                let p = ui.painter_at(paper);
                p.rect_filled(page.translate(Vec2::new(2.0, 3.0)), 2.0, Color32::from_rgba_premultiplied(0, 0, 0, 30));
                p.rect_filled(page, 2.0, Color32::WHITE);
                p.rect_stroke(page, 2.0, Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
                let m = match model.page_margins {
                    1 => 10.0,
                    2 => 28.0,
                    _ => 18.0,
                };
                let inner = page.shrink(m);
                p.rect_stroke(inner, 0.0, Stroke::new(0.5, Color32::from_rgb(0xC5, 0xCC, 0xD6)), egui::StrokeKind::Inside);
                if !model.header_text.is_empty() {
                    p.text(egui::Pos2::new(inner.center().x, page.top() + 8.0), egui::Align2::CENTER_CENTER, &model.header_text, egui::FontId::proportional(9.0), Color32::DARK_GRAY);
                }
                if !model.footer_text.is_empty() {
                    p.text(egui::Pos2::new(inner.center().x, page.bottom() - 8.0), egui::Align2::CENTER_CENTER, &model.footer_text, egui::FontId::proportional(9.0), Color32::DARK_GRAY);
                }
                let cols = 4u32;
                let rows = 5u32;
                let cw = inner.width() / cols as f32;
                let ch = 18.0;
                for r in 1..=rows {
                    for c in 1..=cols {
                        let cr = Rect::from_min_size(
                            egui::Pos2::new(inner.left() + (c - 1) as f32 * cw, inner.top() + (r - 1) as f32 * ch),
                            Vec2::new(cw, ch),
                        );
                        if *print_grid {
                            p.rect_stroke(cr, 0.0, Stroke::new(0.5, Color32::from_rgb(0xD0, 0xD7, 0xE2)), egui::StrokeKind::Inside);
                        }
                        let txt = model.display_of(r, c);
                        if !txt.is_empty() {
                            p.text(cr.left_center() + Vec2::new(3.0, 0.0), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(8.5), tokens.text_grid);
                        }
                    }
                }
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone, Default)]
pub struct CommentDialogState {
    pub open: bool,
    pub text: String,
}

pub fn show_comment_dialog(
    ctx: &Context,
    _tokens: &Tokens,
    state: &mut CommentDialogState,
    model: &mut DesktopModel,
    rc: (u32, u32),
    cell_label: &str,
) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    Window::new(format!("Comment / Note — {cell_label}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 200.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut state.text)
                    .desired_width(336.0)
                    .desired_rows(5)
                    .hint_text("Write a note for this cell..."),
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Save Note").clicked() {
                    if state.text.trim().is_empty() {
                        model.comments.remove(&rc);
                    } else {
                        model.comments.insert(rc, state.text.trim().to_owned());
                    }
                    model.status_msg = format!("Updated note on {cell_label}");
                    state.open = false;
                }
                if ui.button("Delete").clicked() {
                    model.comments.remove(&rc);
                    model.status_msg = format!("Deleted note on {cell_label}");
                    state.open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone, Default)]
pub struct HelpDialogState {
    pub open: bool,
    pub mode: u8, // 0=Shortcuts, 1=Parity, 2=About
}

pub fn show_help_dialog(ctx: &Context, tokens: &Tokens, state: &mut HelpDialogState) {
    if !state.open {
        return;
    }
    let mut open = state.open;
    let title = match state.mode {
        1 => "ClearGrid Parity Summary",
        2 => "About ClearGrid",
        _ => "Keyboard Shortcuts",
    };
    Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(420.0, 290.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            match state.mode {
                1 => {
                    ui.label(egui::RichText::new("ECMA-376 / Spreadsheet Parity").strong());
                    ui.label("Built-in functions indexed: 505");
                    ui.label("Live EXCEL.EXE v16.0 sweep: 490 / 497 (98.6%)");
                    ui.label("Error set: #NULL! #DIV/0! #VALUE! #REF! #NAME? #NUM! #N/A #SPILL! #CALC!");
                    ui.label("Grid: 1,048,576 x 16,384 virtualized");
                }
                2 => {
                    ui.label(egui::RichText::new("ClearGrid v1.1").size(16.0).strong());
                    ui.label("Native Rust clean-room spreadsheet engine.");
                    ui.label("Zero Electron, zero Chromium, #![forbid(unsafe_code)].");
                    ui.label(egui::RichText::new("Budgets: binary < 25 MB | desktop RAM < 100 MB | core/CLI < 40 MB").color(tokens.text_secondary));
                }
                _ => {
                    for (k, d) in [
                        ("F2 / Double-click", "Inline edit active cell"),
                        ("Ctrl+K", "Command Search palette"),
                        ("Ctrl+1", "Format Cells dialog"),
                        ("Ctrl+F / Ctrl+H", "Find / Replace"),
                        ("Ctrl+D", "X-Ray Formula Debugger"),
                        ("Ctrl+B", "Agent Sandbox PR-diff"),
                        ("F9", "Recalculate workbook"),
                        ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                        ("Ctrl+O / Ctrl+S", "Open / Save .xlsx or .cgrid"),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(k).monospace().strong().size(11.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(d).size(11.0).color(tokens.text_secondary));
                            });
                        });
                    }
                }
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
}

#[derive(Debug, Clone, Default)]
pub struct LinkDialogState {
    pub open: bool,
    pub url: String,
    pub display_text: String,
    pub error: String,
}

/// Compact hyperlink editor dialog. Returns `Some((url, display_text))` on OK.
pub fn show_link_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut LinkDialogState,
) -> Option<(String, String)> {
    if !state.open {
        return None;
    }
    let mut open = state.open;
    let mut result = None;
    Window::new("Insert Hyperlink")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 175.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Grid::new("link_dlg_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Text to display:");
                    ui.add(egui::TextEdit::singleline(&mut state.display_text).desired_width(220.0));
                    ui.end_row();
                    ui.label("URL / Address:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.url)
                            .desired_width(220.0)
                            .hint_text("https://example.com"),
                    );
                    ui.end_row();
                });
            if !state.error.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&state.error).size(11.0).color(tokens.danger));
            }
            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        state.open = false;
                        state.error.clear();
                    }
                    if ui.button("OK").clicked() {
                        let u = state.url.trim();
                        let valid = u.starts_with("http://")
                            || u.starts_with("https://")
                            || u.starts_with("mailto:")
                            || u.starts_with('#');
                        if valid && u.len() > 3 {
                            let label = if state.display_text.trim().is_empty() {
                                u.to_owned()
                            } else {
                                state.display_text.trim().to_owned()
                            };
                            result = Some((u.to_owned(), label));
                            state.open = false;
                            state.error.clear();
                        } else {
                            state.error = "Enter a valid http://, https://, mailto:, or # anchor.".to_owned();
                        }
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
    result
}

#[derive(Debug, Clone, Default)]
pub struct SymbolDialogState {
    pub open: bool,
    pub category: usize,
}

const SYMBOL_GROUPS: &[(&str, &[&str])] = &[
    ("Math", &["±", "×", "÷", "≠", "≤", "≥", "≈", "∞", "√", "∑", "∏", "∫", "∆", "∂", "°", "‰"]),
    ("Currency", &["$", "€", "£", "¥", "₴", "¢", "₹", "₩", "₽", "₺", "₪", "₫"]),
    ("Greek", &["α", "β", "γ", "δ", "ε", "θ", "λ", "μ", "π", "σ", "τ", "φ", "ω", "Δ", "Σ", "Ω"]),
    ("Arrows", &["←", "→", "↑", "↓", "↔", "↕", "⇐", "⇒", "⇑", "⇓", "↵", "↻"]),
    ("Signs", &["©", "®", "™", "§", "¶", "•", "…", "—", "–", "✓", "✗", "★", "♦", "♥", "♣", "♠"]),
];

/// Grid picker dialog for common math, currency, Greek, arrow, and punctuation symbols.
pub fn show_symbol_dialog(
    ctx: &Context,
    tokens: &Tokens,
    state: &mut SymbolDialogState,
) -> Option<String> {
    if !state.open {
        return None;
    }
    let mut open = state.open;
    let mut picked = None;
    Window::new("Insert Symbol")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(360.0, 225.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (idx, (cat, _)) in SYMBOL_GROUPS.iter().enumerate() {
                    let active = state.category == idx;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(*cat)
                                    .size(11.0)
                                    .color(if active { tokens.text_on_accent } else { tokens.text_primary }),
                            )
                            .fill(if active { tokens.accent } else { tokens.bg_ribbon }),
                        )
                        .clicked()
                    {
                        state.category = idx;
                    }
                }
            });
            ui.separator();
            ui.add_space(4.0);
            let syms = SYMBOL_GROUPS.get(state.category).map(|(_, s)| *s).unwrap_or(SYMBOL_GROUPS[0].1);
            for row in syms.chunks(8) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for &sym in row {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
                        ui.painter().rect_filled(
                            r,
                            2.0,
                            if resp.hovered() { tokens.bg_hover } else { tokens.bg_card },
                        );
                        ui.painter().rect_stroke(
                            r,
                            2.0,
                            Stroke::new(1.0, tokens.border),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            sym,
                            egui::FontId::proportional(15.0),
                            tokens.text_primary,
                        );
                        if resp.clicked() {
                            picked = Some(sym.to_owned());
                            state.open = false;
                        }
                    }
                });
                ui.add_space(4.0);
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    state.open = false;
                }
            });
        });
    if !open {
        state.open = false;
    }
    picked
}
