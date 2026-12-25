#![forbid(unsafe_code)]

//! Clean-room modal/floating dialogs for ClearGrid v1.1:
//! - Format Cells (`Ctrl+1`)
//! - Find & Replace (`Ctrl+F` / `Ctrl+H`)

use agent_bridge::COMMAND_CATALOG;
use egui::{Color32, Context, Stroke, Vec2, Window};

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
        .fixed_size(Vec2::new(450.0, 320.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, 12.0))
        .show(ctx, |ui| {
            let te = egui::TextEdit::singleline(&mut state.query)
                .desired_width(ui.available_width())
                .hint_text("Type a command (e.g. format, zoom, cond, xray)...");
            let r = ui.add(te);
            if state.query.is_empty() {
                r.request_focus();
            }
            ui.separator();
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
                for spec in matches {
                    let row_resp = ui.horizontal(|ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new(format!("{}  —  {}", spec.label, spec.description))
                                .size(11.5),
                        )
                        .min_size(Vec2::new(340.0, 24.0));
                        let clicked = ui.add(btn).clicked();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(spec.shortcut)
                                    .size(10.5)
                                    .color(tokens.text_secondary),
                            );
                        });
                        clicked
                    });
                    if row_resp.inner {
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
