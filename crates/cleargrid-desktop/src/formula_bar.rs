#![forbid(unsafe_code)]

//! Multi-line Formula Bar with auto-height (1..=5 lines), smooth transition,
//! manual expand chevron, and bottom-edge drag resize handle.

use egui::{Context, FontId, Frame, Margin, Pos2, Rect, Sense, Stroke, TopBottomPanel, Vec2};
use engine_core::col_index_to_label;

use crate::app::{cell_font_id, ClearGridApp};
use crate::grid_editor::{begin_edit, cancel_edit, commit_edit, formula_bar_input_id};
use crate::icons::{self, Icon};
use crate::widgets;

const ONE_LINE_H: f32 = 26.0;
const LINE_H: f32 = 16.0;
const MAX_AUTO_LINES: usize = 5;
const MAX_EXPANDED_LINES: usize = 10;

pub fn desired_line_count(text: &str, approx_cols: usize) -> usize {
    let cols = approx_cols.max(24);
    let mut lines = 0usize;
    for raw in text.split('\n') {
        let len = raw.chars().count();
        lines += len.div_ceil(cols).max(1);
    }
    lines.clamp(1, MAX_AUTO_LINES)
}

pub fn show(app: &mut ClearGridApp, ctx: &Context) {
    if !app.show_formula_bar {
        return;
    }
    let t = app.tokens;
    let active_text = app
        .editor
        .as_ref()
        .map(|e| e.text.clone())
        .unwrap_or_else(|| {
            app.model
                .raw_of(app.selection.active_row, app.selection.active_col)
                .to_owned()
        });
    let screen_w = ctx.screen_rect().width().max(640.0);
    let approx_cols = ((screen_w - 220.0) / 6.8).max(32.0) as usize;
    let auto_lines = desired_line_count(&active_text, approx_cols);
    let lines = if app.formula_bar_expanded {
        app.formula_bar_lines.clamp(2, MAX_EXPANDED_LINES)
    } else {
        auto_lines
    };
    let target_h = ONE_LINE_H + (lines.saturating_sub(1) as f32) * LINE_H;
    let h = ctx.animate_value_with_time(egui::Id::new("formula_bar_anim_h"), target_h, 0.10);

    let panel = TopBottomPanel::top("formula_bar")
        .exact_height(h)
        .frame(
            Frame::new()
                .fill(t.bg_window)
                .inner_margin(Margin {
                    left: 10,
                    right: 10,
                    top: 2,
                    bottom: 4,
                }),
        )
        .show(ctx, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                draw_name_box(app, ui);
                let is_editing = app.editor.is_some();
                if widgets::mini_btn(ui, &t, "X", 20.0, false)
                    .on_hover_text("Cancel edit (Esc)")
                    .clicked()
                {
                    cancel_edit(app, Some(ctx));
                }
                if widgets::mini_btn(ui, &t, "OK", 24.0, is_editing)
                    .on_hover_text("Commit edit (Enter)")
                    .clicked()
                {
                    commit_edit(app, Some(ctx), 0, 0);
                }
                let (fx_rect, fx_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                if fx_resp.hovered() {
                    ui.painter().rect_filled(fx_rect, 2.0, t.bg_hover);
                }
                icons::draw(ui.painter(), Icon::Function, fx_rect.shrink(2.0), t.accent);
                let fx_clicked = fx_resp.on_hover_text("Insert Function (Shift+F3)").clicked();

                let field_w = (ui.available_width() - 24.0).max(60.0);
                let field_h = (ui.available_height()).max(20.0);
                let field_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(field_w, field_h));
                ui.painter().rect_filled(field_rect, 4.0, t.bg_input);
                ui.painter().rect_stroke(
                    field_rect,
                    4.0,
                    Stroke::new(1.0, if is_editing { t.accent } else { t.border }),
                    egui::StrokeKind::Inside,
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new().max_rect(field_rect.shrink2(Vec2::new(2.0, 1.0))),
                );
                draw_formula_input(app, ctx, &mut child, lines);
                ui.allocate_space(Vec2::new(field_w, field_h));

                let (exp_r, exp_resp) = ui.allocate_exact_size(Vec2::new(18.0, 20.0), Sense::click());
                if exp_resp.hovered() {
                    ui.painter().rect_filled(exp_r, 2.0, t.bg_hover);
                }
                let exp_icon = if app.formula_bar_expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronDown
                };
                icons::draw(ui.painter(), exp_icon, exp_r.shrink(3.0), t.icon_primary);
                if exp_resp
                    .on_hover_text("Expand / Collapse formula bar")
                    .clicked()
                {
                    app.formula_bar_expanded = !app.formula_bar_expanded;
                    if app.formula_bar_expanded && app.formula_bar_lines < 4 {
                        app.formula_bar_lines = 4;
                    }
                }
                if fx_clicked {
                    commit_edit(app, Some(ctx), 0, 0);
                    app.insert_fn_dialog.open = true;
                }
            });
        });

    // Drag handle along bottom edge to resize manually up to MAX_EXPANDED_LINES
    let p_rect = panel.response.rect;
    let handle = Rect::from_min_max(
        Pos2::new(p_rect.left() + 140.0, p_rect.bottom() - 4.0),
        Pos2::new(p_rect.right() - 24.0, p_rect.bottom() + 2.0),
    );
    let h_resp = ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| handle.contains(p)));
    if h_resp {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if ctx.input(|i| i.pointer.any_pressed()) && h_resp {
        app.formula_bar_dragging = true;
    }
    if app.formula_bar_dragging {
        if ctx.input(|i| i.pointer.any_down()) {
            if let Some(py) = ctx.input(|i| i.pointer.interact_pos().map(|p| p.y)) {
                let want_h = (py - p_rect.top()).max(ONE_LINE_H);
                let new_lines =
                    ((want_h - ONE_LINE_H) / LINE_H).round() as usize + 1;
                app.formula_bar_lines = new_lines.clamp(1, MAX_EXPANDED_LINES);
                app.formula_bar_expanded = app.formula_bar_lines > 1;
            }
        } else {
            app.formula_bar_dragging = false;
        }
    }
}

fn draw_name_box(app: &ClearGridApp, ui: &mut egui::Ui) {
    let t = app.tokens;
    let active_addr = format!(
        "{}{}",
        col_index_to_label(app.selection.active_col).unwrap_or_default(),
        app.selection.active_row
    );
    Frame::new()
        .fill(t.bg_input)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(4.0)
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.set_min_width(52.0);
            ui.label(
                egui::RichText::new(active_addr)
                    .font(cell_font_id(11.5, true, false))
                    .color(t.text_primary),
            );
        });
}

fn draw_formula_input(app: &mut ClearGridApp, ctx: &Context, ui: &mut egui::Ui, lines: usize) {
    let bar_id = formula_bar_input_id();
    let w = ui.available_width().max(40.0);
    if let Some(ed) = app.editor.as_mut() {
        let te = if lines > 1 {
            egui::TextEdit::multiline(&mut ed.text)
                .id(bar_id)
                .desired_width(w)
                .desired_rows(lines)
                .frame(false)
                .font(FontId::proportional(11.5))
                .margin(Margin::symmetric(4, 1))
        } else {
            egui::TextEdit::singleline(&mut ed.text)
                .id(bar_id)
                .desired_width(w)
                .frame(false)
                .font(FontId::proportional(11.5))
                .margin(Margin::symmetric(4, 1))
        };
        let resp = ui.add(te);
        if ed.from_formula_bar && ed.request_focus {
            resp.request_focus();
            ed.request_focus = false;
        }
    } else {
        let mut view_buf = app
            .model
            .raw_of(app.selection.active_row, app.selection.active_col)
            .to_owned();
        let te = if lines > 1 {
            egui::TextEdit::multiline(&mut view_buf)
                .id(bar_id)
                .desired_width(w)
                .desired_rows(lines)
                .frame(false)
                .font(FontId::proportional(11.5))
                .margin(Margin::symmetric(4, 1))
        } else {
            egui::TextEdit::singleline(&mut view_buf)
                .id(bar_id)
                .desired_width(w)
                .frame(false)
                .font(FontId::proportional(11.5))
                .margin(Margin::symmetric(4, 1))
        };
        let resp = ui.add(te);
        if resp.gained_focus() || resp.changed() {
            let rc = (app.selection.active_row, app.selection.active_col);
            let seed = if resp.changed() { Some(view_buf) } else { None };
            if begin_edit(app, Some(ctx), rc, seed, true, false) {
                if let Some(ed) = app.editor.as_mut() {
                    ed.request_focus = false;
                }
            }
        }
    }
}
