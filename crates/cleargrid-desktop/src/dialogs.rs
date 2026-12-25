#![forbid(unsafe_code)]

//! Clean-room modal/floating dialogs for ClearGrid v1.1:
//! - Format Cells (`Ctrl+1`)
//! - Find & Replace (`Ctrl+F` / `Ctrl+H`)

use agent_bridge::COMMAND_CATALOG;
use egui::{Color32, Context, Stroke, Vec2, Window};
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

pub const SETTINGS_CATEGORIES: &[&str] = &[
    "Общие",
    "Формулы",
    "Данные",
    "Правописание",
    "Сохранение",
    "Язык",
    "Специальные возможности",
    "Дополнительно",
    "Настройка ленты",
    "Панель быстрого доступа",
    "Надстройки",
    "Безопасность",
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
    Window::new("Параметры")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(680.0, 440.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Left category rail
                egui::Frame::new()
                    .fill(tokens.bg_panel)
                    .stroke(Stroke::new(1.0, tokens.border))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(196.0);
                        ui.set_min_height(352.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (idx, cat) in SETTINGS_CATEGORIES.iter().enumerate() {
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

                ui.add_space(10.0);

                // Right scrollable settings pane
                ui.vertical(|ui| {
                    ui.set_min_width(430.0);
                    ui.set_min_height(352.0);
                    let heading = SETTINGS_CATEGORIES.get(state.category).copied().unwrap_or("Общие");
                    ui.label(
                        egui::RichText::new(heading)
                            .size(15.0)
                            .strong()
                            .color(tokens.text_primary),
                    );
                    ui.separator();
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical().max_height(312.0).show(ui, |ui| {
                        match state.category {
                            0 => {
                                ui.label(egui::RichText::new("Тема оформления").strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::System, "Системная");
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::Light, "Светлая");
                                    ui.selectable_value(&mut state.app.theme, PrefTheme::Dark, "Тёмная");
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("Шрифт по умолчанию").strong());
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut state.app.default_font).desired_width(170.0));
                                    ui.label("Размер:");
                                    let mut sz = state.app.default_font_size as u32;
                                    if ui.add(egui::DragValue::new(&mut sz).range(6..=72)).changed() {
                                        state.app.default_font_size = settings_engine::clamp_font_size(sz);
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("Листов в новой книге").strong());
                                let mut sc = state.app.default_sheet_count as u32;
                                if ui.add(egui::DragValue::new(&mut sc).range(1..=32)).changed() {
                                    state.app.default_sheet_count = settings_engine::clamp_sheet_count(sc);
                                }
                            }
                            1 => {
                                ui.label(egui::RichText::new("Режим вычислений").strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::Automatic, "Автоматически");
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::AutomaticExceptTables, "Кроме таблиц");
                                    ui.selectable_value(&mut state.wb.calc_mode, CalcMode::Manual, "Вручную");
                                });
                                ui.add_space(8.0);
                                ui.checkbox(&mut state.wb.iterative, "Включить итеративные вычисления");
                                ui.horizontal(|ui| {
                                    ui.label("Макс. итераций:");
                                    ui.add(egui::DragValue::new(&mut state.wb.max_iter).range(1..=10000));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Точность (delta):");
                                    ui.add(egui::DragValue::new(&mut state.wb.max_change).speed(0.0001));
                                });
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("Стиль ссылок").strong());
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut state.wb.ref_style, RefStyle::A1, "A1");
                                    ui.selectable_value(&mut state.wb.ref_style, RefStyle::R1C1, "R1C1");
                                });
                            }
                            2 => {
                                ui.checkbox(&mut state.wb.precision_as_displayed, "Точность как на экране");
                                ui.label(
                                    egui::RichText::new("Импорт CSV/TSV и Data Validation работают в offline-sandbox без внешних сетевых запросов.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            3 => {
                                ui.checkbox(&mut state.spell_check, "Проверять орфографию при вводе");
                                ui.label(
                                    egui::RichText::new("Словарь следует выбранному языку интерфейса.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            4 => {
                                ui.checkbox(&mut state.app.autosave_enabled, "Включить автосохранение");
                                ui.horizontal(|ui| {
                                    ui.label("Интервал (сек):");
                                    let mut iv = state.app.autosave_interval_secs;
                                    if ui.add(egui::DragValue::new(&mut iv).range(10..=3600)).changed() {
                                        state.app.autosave_interval_secs = settings_engine::clamp_autosave_secs(iv);
                                    }
                                });
                            }
                            5 => {
                                ui.label(egui::RichText::new("Язык интерфейса (i18n-locales)").strong());
                                for (code, name) in [("ru", "Русский (ru)"), ("en", "English (en)"), ("uk", "Українська (uk)")] {
                                    ui.selectable_value(&mut state.app.locale, code.to_owned(), name);
                                }
                            }
                            6 => {
                                ui.checkbox(&mut state.a11y_hints, "Показывать подсказки клавиш и фокуса (WCAG 2.x AA)");
                                ui.label(
                                    egui::RichText::new("Контрастность текста ≥ 4.5:1 и иконок ≥ 3.0:1 проверяется автотестами.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            7 => {
                                ui.label(
                                    egui::RichText::new("Движок: native Rust, #![forbid(unsafe_code)], виртуализация 1,048,576 × 16,384.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new("Бюджеты: desktop RAM < 100 MB, core/CLI < 40 MB, бинарник < 25 MB.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            8 | 9 => {
                                ui.label(
                                    egui::RichText::new("Все команды привязаны к единому каталогу agent-bridge::commands (UI / CLI / MCP).")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new("Быстрый доступ: AutoSave, Save, Undo, Redo, Command Search (Ctrl+K).")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            10 => {
                                ui.checkbox(&mut state.allow_plugins, "Разрешить локальные WASM-плагины (sandbox)");
                                ui.label(
                                    egui::RichText::new("Плагины проходят проверку заголовка WASM и блокировку WASI-доступа.")
                                        .size(11.5)
                                        .color(tokens.text_secondary),
                                );
                            }
                            11 => {
                                ui.label(egui::RichText::new("Безопасность макросов и надстроек").strong());
                                ui.checkbox(&mut state.allow_vba, "Разрешить безопасное исполнение VBA-скриптов");
                                ui.checkbox(&mut state.allow_plugins, "Разрешить доверенные UDF-надстройки");
                                ui.label(
                                    egui::RichText::new("По умолчанию VBA отключён; сетевые формулы работают в fail-closed offline-sandbox.")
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
                    if ui.button("Отмена").clicked() {
                        state.open = false;
                    }
                    if ui.button("OK").clicked() {
                        state.app.normalize();
                        accepted = true;
                        state.open = false;
                    }
                });
            });
        });
    if !open {
        state.open = false;
    }
    accepted
}
