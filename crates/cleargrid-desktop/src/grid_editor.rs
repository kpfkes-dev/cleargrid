#![forbid(unsafe_code)]

//! Unified in-cell / formula-bar editing state machine (`Option<EditState>`),
//! strict z-order (`Order::Middle`), clip-rect, and first-frame focus/IME safety.

use egui::{Color32, Context, FontId, Frame, Margin, Pos2, Rect, Stroke, Vec2};
use ui_grid::{Selection, MAX_COLS, MAX_ROWS};

use crate::app::{ClearGridApp, DEFAULT_ROW_H};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditState {
    pub cell: (u32, u32),
    pub text: String,
    pub original: String,
    pub from_formula_bar: bool,
    pub enter_mode: bool,
    pub request_focus: bool,
    pub seeded_this_frame: bool,
}

pub fn inline_input_id() -> egui::Id {
    egui::Id::new("inline_cell_editor_input")
}

pub fn formula_bar_input_id() -> egui::Id {
    egui::Id::new("formula_bar_editor")
}

pub fn clear_editor_focus(ctx: Option<&Context>) {
    if let Some(ctx) = ctx {
        let inline_id = inline_input_id();
        let bar_id = formula_bar_input_id();
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                if focused == inline_id || focused == bar_id {
                    m.surrender_focus(focused);
                }
            }
        });
    }
}

pub fn is_cell_hidden_by_freeze(
    app: &ClearGridApp,
    row: u32,
    col: u32,
    grid_origin: Pos2,
    sel_rect: Rect,
) -> bool {
    if !app.freeze_panes {
        return false;
    }
    let z = app.zoom.clamp(0.5, 2.0);
    let fy = grid_origin.y + app.rows.size_of(1) as f32 * z;
    let fx = grid_origin.x + app.cols.size_of(1) as f32 * z;
    (row > 1 && sel_rect.top() < fy - 0.5) || (col > 1 && sel_rect.left() < fx - 0.5)
}

pub fn begin_edit(
    app: &mut ClearGridApp,
    ctx: Option<&Context>,
    cell: (u32, u32),
    initial_text: Option<String>,
    from_formula_bar: bool,
    enter_mode: bool,
) -> bool {
    if app.protected {
        app.model.status_msg = "Sheet is protected — unprotect in Review".to_owned();
        return false;
    }
    if let Some(ref cur) = app.editor {
        if cur.cell != cell {
            commit_edit(app, ctx, 0, 0);
        } else if cur.from_formula_bar == from_formula_bar && initial_text.is_none() {
            return true;
        }
    }
    let original = app.model.raw_of(cell.0, cell.1).to_owned();
    let seeded_this_frame = initial_text.is_some() && enter_mode;
    let text = initial_text.unwrap_or_else(|| original.clone());
    app.selection = Selection::range(cell.0, cell.1, cell.0, cell.1);
    if !seeded_this_frame {
        if let Some(ctx) = ctx {
            let target_id = if from_formula_bar {
                formula_bar_input_id()
            } else {
                inline_input_id()
            };
            let mut state = egui::text_edit::TextEditState::default();
            let end = egui::text::CCursor::new(text.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ctx, target_id);
            ctx.memory_mut(|m| m.request_focus(target_id));
        }
    }
    app.editor = Some(EditState {
        cell,
        text,
        original,
        from_formula_bar,
        enter_mode,
        request_focus: true,
        seeded_this_frame,
    });
    true
}

pub fn commit_edit(app: &mut ClearGridApp, ctx: Option<&Context>, dr: i64, dc: i64) -> bool {
    let Some(ed) = app.editor.take() else {
        return false;
    };
    clear_editor_focus(ctx);
    if ed.text != ed.original {
        app.model.set_cell_raw(ed.cell.0, ed.cell.1, &ed.text);
    }
    if dr != 0 || dc != 0 {
        let nr = (ed.cell.0 as i64 + dr).clamp(1, MAX_ROWS as i64) as u32;
        let nc = (ed.cell.1 as i64 + dc).clamp(1, MAX_COLS as i64) as u32;
        app.selection = Selection::range(nr, nc, nr, nc);
    }
    true
}

pub fn cancel_edit(app: &mut ClearGridApp, ctx: Option<&Context>) -> bool {
    let had = app.editor.take().is_some();
    if had {
        clear_editor_focus(ctx);
    }
    had
}

fn collect_early_text_events(ui: &egui::Ui) -> String {
    ui.input(|i| {
        let mut ime = String::new();
        let mut txt = String::new();
        for ev in &i.events {
            match ev {
                egui::Event::Ime(egui::ImeEvent::Commit(s)) => {
                    ime.extend(s.chars().filter(|c| !c.is_control()));
                }
                egui::Event::Text(s) => {
                    txt.extend(s.chars().filter(|c| !c.is_control()));
                }
                _ => {}
            }
        }
        if !ime.is_empty() { ime } else { txt }
    })
}

pub fn draw_inline_editor(
    app: &mut ClearGridApp,
    ui: &egui::Ui,
    rect: Rect,
    grid_origin: Pos2,
) {
    let t = app.tokens;
    let z = app.zoom.clamp(0.5, 2.0);
    let Some(ed_cell) = app.editor.as_ref().map(|e| e.cell) else {
        return;
    };
    let cell_rect = app.cell_screen_rect(ed_cell.0, ed_cell.1);
    let visible = !app.editor.as_ref().is_some_and(|e| e.from_formula_bar)
        && !app.has_blocking_overlay()
        && cell_rect.right() > grid_origin.x
        && cell_rect.bottom() > grid_origin.y
        && cell_rect.left() < rect.right()
        && cell_rect.top() < rect.bottom()
        && !is_cell_hidden_by_freeze(app, ed_cell.0, ed_cell.1, grid_origin, cell_rect);
    if !visible {
        return;
    }

    let row_h = (DEFAULT_ROW_H as f32 * z).max(18.0);
    let font_sz = (11.5 * z).clamp(9.0, 20.0);
    let ed_text_w = app
        .editor
        .as_ref()
        .map(|e| {
            ui.painter()
                .layout_no_wrap(e.text.clone(), FontId::proportional(font_sz), t.text_grid)
                .size()
                .x
        })
        .unwrap_or(0.0);
    let max_w = (rect.right() - cell_rect.left()).max(cell_rect.width());
    let edit_w = if ed_text_w + 12.0 <= cell_rect.width() {
        cell_rect.width()
    } else {
        (ed_text_w + 14.0 + font_sz).min(max_w)
    };
    let edit_h = cell_rect.height().max(row_h);
    let edit_rect = Rect::from_min_size(
        Pos2::new(cell_rect.left().max(grid_origin.x), cell_rect.top().max(grid_origin.y)),
        Vec2::new(edit_w, edit_h),
    );
    let mut clip = Rect::from_min_max(grid_origin, rect.right_bottom());
    if app.freeze_panes {
        let fy = grid_origin.y + app.rows.size_of(1) as f32 * z;
        let fx = grid_origin.x + app.cols.size_of(1) as f32 * z;
        if ed_cell.0 > 1 {
            clip.min.y = clip.min.y.max(fy);
        }
        if ed_cell.1 > 1 {
            clip.min.x = clip.min.x.max(fx);
        }
    }

    if let Some(ed) = app.editor.as_mut() {
        let input_id = inline_input_id();
        egui::Area::new(egui::Id::new("inline_cell_editor"))
            .order(egui::Order::Middle)
            .fixed_pos(edit_rect.min)
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(clip);
                Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(2.0, t.accent))
                    .inner_margin(Margin::symmetric(3, 1))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(
                            (edit_rect.width() - 6.0).max(16.0),
                            (edit_rect.height() - 2.0).max(16.0),
                        ));
                        let was_seeded = ed.seeded_this_frame;
                        let need_focus = ed.request_focus;
                        let te = egui::TextEdit::singleline(&mut ed.text)
                            .id(input_id)
                            .desired_width((edit_rect.width() - 8.0).max(16.0))
                            .frame(false)
                            .text_color(t.text_grid)
                            .font(FontId::proportional(font_sz));
                        let mut out = te.show(ui);
                        let has_focus_after = ui.memory(|m| m.has_focus(input_id));
                        if need_focus {
                            if !was_seeded && !has_focus_after && !out.response.changed() {
                                let early = collect_early_text_events(ui);
                                if !early.is_empty() {
                                    ed.text.push_str(&early);
                                }
                            }
                            out.response.request_focus();
                            let end = egui::text::CCursor::new(ed.text.chars().count());
                            out.state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(end)));
                            out.state.store(ui.ctx(), input_id);
                            ed.request_focus = false;
                        }
                        ed.seeded_this_frame = false;
                    });
            });
    }
}
