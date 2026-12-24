#![forbid(unsafe_code)]

//! Clean-room modal/floating dialogs for ClearGrid v1.1:
//! - Format Cells (`Ctrl+1`)
//! - Find & Replace (`Ctrl+F` / `Ctrl+H`)

use egui::{Color32, Context, Stroke, Vec2, Window};

use crate::app_model::{BorderPreset, CellStyle, DesktopModel, HAlign, NumberFmt};
use crate::theme::Tokens;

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
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-24.0, 140.0))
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
