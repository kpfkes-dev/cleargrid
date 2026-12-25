#![forbid(unsafe_code)]

//! Grid pointer & menu interaction: interactive scrollbars, column/row resize & autofit,
//! drag selection, fill-handle, right-click (commit first + context menu), same-cell
//! double-click editing, and compact mini-toolbar context menu.

use egui::{Align2, Context, FontId, Frame, Margin, Pos2, Rect, Response, Sense, Stroke, Vec2};
use ui_grid::Selection;

use crate::app::ClearGridApp;
use crate::app_model::{BorderPreset, HAlign, NumberFmt};
use crate::icons::{self, Icon};
use crate::widgets;

#[allow(clippy::too_many_arguments)]
pub fn handle_grid_interaction(
    app: &mut ClearGridApp,
    ui: &egui::Ui,
    resp: &Response,
    painter: &egui::Painter,
    rect: Rect,
    grid_origin: Pos2,
    grid_w: f32,
    grid_h: f32,
    z: f32,
    r_first: u32,
    r_last: u32,
    c_first: u32,
    c_last: u32,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    fill_handle: Rect,
) {
    let t = app.tokens;
        // Interactive vertical and horizontal scrollbars along right and bottom edges of the grid
        let sb = 8.0;
        let max_scroll_r = app.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(50).max(60);
        let max_scroll_c = app.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(20).max(24);
        let content_h = (app.rows.offset_of(max_scroll_r) as f32 + 200.0).max(grid_h / z + 1.0);
        let content_w = (app.cols.offset_of(max_scroll_c) as f32 + 200.0).max(grid_w / z + 1.0);
        let max_sy = (content_h - grid_h / z).max(1.0);
        let max_sx = (content_w - grid_w / z).max(1.0);

        let v_track = Rect::from_min_max(
            Pos2::new(rect.right() - sb, grid_origin.y),
            Pos2::new(rect.right(), rect.bottom() - sb),
        );
        let h_track = Rect::from_min_max(
            Pos2::new(grid_origin.x, rect.bottom() - sb),
            Pos2::new(rect.right() - sb, rect.bottom()),
        );
        let v_frac = ((grid_h / z) / content_h).clamp(0.12, 1.0);
        let v_th = (v_track.height() * v_frac).max(22.0);
        let v_pos = (app.scroll_y / max_sy).clamp(0.0, 1.0);
        let v_ty = v_track.top() + (v_track.height() - v_th).max(0.0) * v_pos;
        let v_thumb = Rect::from_min_size(Pos2::new(v_track.left() + 1.5, v_ty + 1.0), Vec2::new(sb - 3.0, (v_th - 2.0).max(8.0)));

        let h_frac = ((grid_w / z) / content_w).clamp(0.12, 1.0);
        let h_tw = (h_track.width() * h_frac).max(28.0);
        let h_pos = (app.scroll_x / max_sx).clamp(0.0, 1.0);
        let h_tx = h_track.left() + (h_track.width() - h_tw).max(0.0) * h_pos;
        let h_thumb = Rect::from_min_size(Pos2::new(h_tx + 1.0, h_track.top() + 1.5), Vec2::new((h_tw - 2.0).max(8.0), sb - 3.0));

        // Pointer interaction for scrollbars (thumb drag + track jump)
        let (ptr_pos, ptr_down, ptr_pressed, ptr_released) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
            )
        });
        let mut consumed_by_scrollbar = false;
        if ptr_pressed {
            if let Some(pos) = ptr_pos {
                if v_track.contains(pos) {
                    consumed_by_scrollbar = true;
                    if v_thumb.expand(2.0).contains(pos) {
                        app.scrolling_v = Some((pos.y, app.scroll_y));
                    } else {
                        let f = ((pos.y - v_track.top() - v_th * 0.5) / (v_track.height() - v_th).max(1.0)).clamp(0.0, 1.0);
                        app.scroll_y = f * max_sy;
                    }
                } else if h_track.contains(pos) {
                    consumed_by_scrollbar = true;
                    if h_thumb.expand(2.0).contains(pos) {
                        app.scrolling_h = Some((pos.x, app.scroll_x));
                    } else {
                        let f = ((pos.x - h_track.left() - h_tw * 0.5) / (h_track.width() - h_tw).max(1.0)).clamp(0.0, 1.0);
                        app.scroll_x = f * max_sx;
                    }
                }
            }
        }
        if ptr_down {
            if let Some(pos) = ptr_pos {
                if let Some((start_y, orig_sy)) = app.scrolling_v {
                    consumed_by_scrollbar = true;
                    let dy = pos.y - start_y;
                    let travel = (v_track.height() - v_th).max(1.0);
                    app.scroll_y = (orig_sy + (dy / travel) * max_sy).clamp(0.0, max_sy);
                } else if let Some((start_x, orig_sx)) = app.scrolling_h {
                    consumed_by_scrollbar = true;
                    let dx = pos.x - start_x;
                    let travel = (h_track.width() - h_tw).max(1.0);
                    app.scroll_x = (orig_sx + (dx / travel) * max_sx).clamp(0.0, max_sx);
                }
            }
        }
        if ptr_released {
            app.scrolling_v = None;
            app.scrolling_h = None;
        }

        painter.rect_filled(v_track, 0.0, t.bg_header);
        painter.rect_filled(h_track, 0.0, t.bg_header);
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.right() - sb, rect.bottom() - sb), rect.max),
            0.0,
            t.bg_header,
        );
        if v_track.height() > 16.0 {
            let col = if app.scrolling_v.is_some() { t.accent } else { t.icon_muted };
            painter.rect_filled(v_thumb, 3.0, col);
        }
        if h_track.width() > 16.0 {
            let col = if app.scrolling_h.is_some() { t.accent } else { t.icon_muted };
            painter.rect_filled(h_thumb, 3.0, col);
        }

        // Fill-handle & header resize drag handling
        if ptr_pressed && !consumed_by_scrollbar {
            if let Some(pos) = ptr_pos {
                if fill_handle.expand(4.0).contains(pos) {
                    app.fill_dragging = true;
                    app.fill_target = None;
                } else if app.show_headers && pos.x >= rect.left() && pos.x <= grid_origin.x && pos.y >= rect.top() && pos.y <= grid_origin.y {
                    let max_r = app.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
                    let max_c = app.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
                    app.selection = Selection::range(1, 1, max_r, max_c);
                } else if app.show_headers && pos.y >= rect.top() && pos.y <= grid_origin.y && pos.x > grid_origin.x {
                    for col in c_first..=c_last {
                        let edge = grid_origin.x + (app.cols.offset_of(col) + u64::from(app.cols.size_of(col))) as f32 * z - app.scroll_x * z;
                        if (pos.x - edge).abs() <= 5.0 {
                            app.resizing_col = Some((col, pos.x, app.cols.size_of(col)));
                            break;
                        }
                    }
                } else if app.show_headers && pos.x >= rect.left() && pos.x <= grid_origin.x && pos.y > grid_origin.y {
                    for row in r_first..=r_last {
                        let edge = grid_origin.y + (app.rows.offset_of(row) + u64::from(app.rows.size_of(row))) as f32 * z - app.scroll_y * z;
                        if (pos.y - edge).abs() <= 5.0 {
                            app.resizing_row = Some((row, pos.y, app.rows.size_of(row)));
                            break;
                        }
                    }
                } else if pos.x > grid_origin.x && pos.y > grid_origin.y && rect.contains(pos) {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                        app.selecting_drag = true;
                        app.select_anchor = Some((row, col));
                    }
                }
            }
        }
        if ptr_down {
            if let Some(pos) = ptr_pos {
                if let Some((col, start_x, orig_w)) = app.resizing_col {
                    let nw = (orig_w as f32 + (pos.x - start_x) / z).round().clamp(36.0, 480.0) as u32;
                    app.cols.set_size(col, nw);
                } else if let Some((row, start_y, orig_h)) = app.resizing_row {
                    let nh = (orig_h as f32 + (pos.y - start_y) / z).round().clamp(16.0, 220.0) as u32;
                    app.rows.set_size(row, nh);
                } else if app.selecting_drag && pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(ar), Some(ac)) = (app.select_anchor, app.select_anchor.map(|x| x.1)) {
                        if let (Some(row), Some(col)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                            app.selection = Selection::range(ar.0, ac, row, col);
                        }
                    }
                } else if app.fill_dragging && pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(tr), Some(tc)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                        app.fill_target = Some((tr, tc));
                        let end_r = tr.max(r1);
                        let end_c = tc.max(c1);
                        let fx = grid_origin.x + (app.cols.offset_of(c0) as f32 - app.scroll_x) * z;
                        let fy = grid_origin.y + (app.rows.offset_of(r0) as f32 - app.scroll_y) * z;
                        let fw = (app.cols.offset_of(end_c) + u64::from(app.cols.size_of(end_c)) - app.cols.offset_of(c0)) as f32 * z;
                        let fh = (app.rows.offset_of(end_r) + u64::from(app.rows.size_of(end_r)) - app.rows.offset_of(r0)) as f32 * z;
                        painter.rect_stroke(
                            Rect::from_min_size(Pos2::new(fx, fy), Vec2::new(fw, fh)),
                            0.0,
                            Stroke::new(1.5, t.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        }
        if ptr_released {
            app.resizing_col = None;
            app.resizing_row = None;
            app.selecting_drag = false;
            app.select_anchor = None;
            if app.fill_dragging {
                app.fill_dragging = false;
                if let Some((tr, tc)) = app.fill_target.take() {
                    let seed = app.model.raw_of(r0, c0).to_owned();
                    if tr > r1 && !seed.is_empty() {
                        let count = (tr - r1) as usize;
                        if let Ok(n) = seed.trim().parse::<f64>() {
                            let vals = ui_grid::autofill_numeric(&[n], count);
                            for (i, v) in vals.into_iter().enumerate() {
                                app.model.set_cell_raw(r1 + 1 + i as u32, c0, &format!("{v}"));
                            }
                        } else {
                            for rr in (r1 + 1)..=tr {
                                app.model.set_cell_raw(rr, c0, &seed);
                            }
                        }
                        app.selection = Selection::range(r0, c0, tr, c0);
                    } else if tc > c1 && !seed.is_empty() {
                        for cc in (c1 + 1)..=tc {
                            app.model.set_cell_raw(r0, cc, &seed);
                        }
                        app.selection = Selection::range(r0, c0, r0, tc);
                    }
                }
            }
        }

        // Right-click opens context menu (commits any active edit first)
        if resp.secondary_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                crate::grid_editor::commit_edit(app, Some(ui.ctx()), 0, 0);
                if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                        app.selection = Selection::range(row, col, row, col);
                    }
                }
                app.context_menu_pos = Some(pos);
            }
        }

        // Click / double-click / draw-mode handling
        if app.draw_mode == 1 && ptr_down {
            if let Some(pos) = ptr_pos {
                if pos.x > grid_origin.x && pos.y > grid_origin.y && rect.contains(pos) {
                    let rel = (pos.x - grid_origin.x, pos.y - grid_origin.y);
                    if ptr_pressed || app.model.ink_strokes.is_empty() {
                        app.model.ink_strokes.push(vec![rel]);
                    } else if let Some(last) = app.model.ink_strokes.last_mut() {
                        last.push(rel);
                    }
                }
            }
        }
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if app.show_headers && pos.y >= rect.top() && pos.y <= grid_origin.y && pos.x > grid_origin.x {
                    for col in c_first..=c_last {
                        let edge = grid_origin.x + (app.cols.offset_of(col) + u64::from(app.cols.size_of(col))) as f32 * z - app.scroll_x * z;
                        if (pos.x - edge).abs() <= 5.0 {
                            app.autofit_col(col);
                            break;
                        }
                    }
                } else if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                        // Only enter edit mode on a true same-cell double-click (not fast A1 -> B1 clicks!).
                        if app.last_click_cell == Some((row, col)) {
                            crate::grid_editor::begin_edit(app, Some(ui.ctx()), (row, col), None, false, false);
                        } else {
                            if let Some(ed_cell) = app.editor.as_ref().map(|e| e.cell) {
                                if ed_cell != (row, col) {
                                    crate::grid_editor::commit_edit(app, Some(ui.ctx()), 0, 0);
                                }
                            }
                            app.selection = Selection::range(row, col, row, col);
                            app.last_click_cell = Some((row, col));
                        }
                    }
                }
            }
        }
        if resp.clicked() && app.draw_mode == 0 {
            app.context_menu_pos = None;
            if let Some(pos) = resp.interact_pointer_pos() {
                if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (app.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (app.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (app.rows.hit_test(gy), app.cols.hit_test(gx)) {
                        if let Some(ed_cell) = app.editor.as_ref().map(|e| e.cell) {
                            if ed_cell != (row, col) {
                                crate::grid_editor::commit_edit(app, Some(ui.ctx()), 0, 0);
                            }
                        }
                        if let Some(cur) = app.model.checkboxes.get_mut(&(row, col)) {
                            *cur = !*cur;
                            app.model.status_msg = format!("Checkbox={}", *cur);
                        }
                        if let Some(painted) = app.format_painter_style.take() {
                            app.model.set_style(row, col, painted);
                            app.model.status_msg = "Applied Format Painter style".to_owned();
                        }
                        app.selection = Selection::range(row, col, row, col);
                        app.last_click_cell = Some((row, col));
                    }
                } else {
                    crate::grid_editor::commit_edit(app, Some(ui.ctx()), 0, 0);
                    app.last_click_cell = None;
                }
            }
        }
}

pub fn draw_context_menu(app: &mut ClearGridApp, ctx: &Context) {
    let t = app.tokens;
        // Right-click Compact Mini-Toolbar + Vertical Context Menu
        if let Some(pos) = app.context_menu_pos {
            let mut close_menu = false;
            let mut pending_cmd: Option<&'static str> = None;
            let (ar, ac) = (app.selection.active_row, app.selection.active_col);
            let mut st = app.model.style_of(ar, ac);
            let mut style_dirty = false;

            egui::Area::new(egui::Id::new("cell_context_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        // Compact Mini-Toolbar above the context menu
                        Frame::new()
                            .fill(t.bg_card)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(6.0)
                            .inner_margin(Margin::symmetric(6, 5))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal(|ui| {
                                        let fsize = if st.font_size == 0 { 12 } else { st.font_size };
                                        Frame::new()
                                            .fill(t.bg_input)
                                            .stroke(Stroke::new(1.0, t.border))
                                            .corner_radius(3.0)
                                            .inner_margin(Margin::symmetric(5, 2))
                                            .show(ui, |ui| {
                                                ui.set_min_width(54.0);
                                                ui.label(egui::RichText::new("Sans").size(10.5).color(t.text_primary));
                                            });
                                        Frame::new()
                                            .fill(t.bg_input)
                                            .stroke(Stroke::new(1.0, t.border))
                                            .corner_radius(3.0)
                                            .inner_margin(Margin::symmetric(4, 2))
                                            .show(ui, |ui| {
                                                ui.set_min_width(20.0);
                                                ui.label(egui::RichText::new(format!("{fsize}")).size(10.5).color(t.text_primary));
                                            });
                                        if widgets::mini_btn(ui, &t, "B", 20.0, st.bold).clicked() {
                                            st.bold = !st.bold;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_btn(ui, &t, "I", 20.0, st.italic).clicked() {
                                            st.italic = !st.italic;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_btn(ui, &t, "Fill", 26.0, st.bg_rgb.is_some()).clicked() {
                                            pending_cmd = Some("home.format_cells");
                                            close_menu = true;
                                        }
                                        if widgets::mini_btn(ui, &t, "A", 20.0, st.fg_rgb.is_some()).clicked() {
                                            pending_cmd = Some("home.format_cells");
                                            close_menu = true;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        if widgets::mini_icon_btn(ui, &t, Icon::AlignLeft, 22.0, st.align == HAlign::Left).clicked() {
                                            st.align = HAlign::Left;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_icon_btn(ui, &t, Icon::AlignCenter, 22.0, st.align == HAlign::Center).clicked() {
                                            st.align = HAlign::Center;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_icon_btn(ui, &t, Icon::AlignRight, 22.0, st.align == HAlign::Right).clicked() {
                                            st.align = HAlign::Right;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_icon_btn(ui, &t, Icon::Borders, 22.0, st.border != BorderPreset::None).clicked() {
                                            st.border = if st.border == BorderPreset::None {
                                                BorderPreset::All
                                            } else {
                                                BorderPreset::None
                                            };
                                            style_dirty = true;
                                        }
                                        if widgets::mini_btn(ui, &t, "%", 22.0, st.num_fmt == NumberFmt::Percent).clicked() {
                                            st.num_fmt = NumberFmt::Percent;
                                            style_dirty = true;
                                        }
                                        if widgets::mini_btn(ui, &t, "000", 28.0, st.thousands).clicked() {
                                            if st.num_fmt == NumberFmt::General {
                                                st.num_fmt = NumberFmt::Number2;
                                            }
                                            st.thousands = !st.thousands;
                                            style_dirty = true;
                                        }
                                    });
                                });
                            });

                        // Vertical Context Menu
                        Frame::new()
                            .fill(t.bg_card)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(6.0)
                            .inner_margin(Margin::same(5))
                            .show(ui, |ui| {
                                ui.set_min_width(196.0);
                                let loc = app.model.app_settings.locale.as_str();
                                let tr = |k: &'static str| i18n_locales::ui_text(loc, k);
                                let items: &[(&str, &str, Option<Icon>)] = &[
                                    (tr("ctx_cut"), "home.cut", Some(Icon::Cut)),
                                    (tr("ctx_copy"), "home.copy", Some(Icon::Copy)),
                                    (tr("ctx_paste"), "home.paste", Some(Icon::Paste)),
                                    ("---", "", None),
                                    (tr("ctx_insert_row"), "home.insert_row", Some(Icon::RowInsert)),
                                    (tr("ctx_delete_row"), "home.delete_row", Some(Icon::Trash)),
                                    (tr("ctx_clear"), "home.clear", Some(Icon::Clear)),
                                    ("---", "", None),
                                    (tr("ctx_filter"), "data.filter", Some(Icon::Filter)),
                                    (tr("ctx_sort_asc"), "data.sort_asc", Some(Icon::SortAsc)),
                                    (tr("ctx_comment"), "insert.comment", Some(Icon::Comment)),
                                    (tr("ctx_format_cells"), "home.format_cells", Some(Icon::Palette)),
                                    (tr("ctx_xray"), "formulas.xray", Some(Icon::XRay)),
                                ];
                                for &(label, cmd, ic) in items {
                                    if label == "---" {
                                        ui.separator();
                                    } else {
                                        let (rr, rr_resp) = ui.allocate_exact_size(Vec2::new(196.0, 24.0), Sense::click());
                                        if rr_resp.hovered() {
                                            ui.painter().rect_filled(rr, 4.0, t.bg_hover);
                                        }
                                        if let Some(icon) = ic {
                                            let ir = Rect::from_center_size(Pos2::new(rr.left() + 14.0, rr.center().y), Vec2::splat(14.0));
                                            icons::draw_accented(ui.painter(), icon, ir, t.icon_primary, t.accent);
                                        }
                                        ui.painter().text(
                                            Pos2::new(rr.left() + 30.0, rr.center().y),
                                            Align2::LEFT_CENTER,
                                            label,
                                            FontId::proportional(11.5),
                                            t.text_primary,
                                        );
                                        if rr_resp.clicked() {
                                            pending_cmd = Some(cmd);
                                            close_menu = true;
                                        }
                                    }
                                }
                            });
                    });
                });
            if style_dirty {
                app.model.set_style(ar, ac, st);
            }
            if let Some(cmd) = pending_cmd {
                let _ = app.run_command(ctx, cmd, "");
            }
            if close_menu {
                app.context_menu_pos = None;
            }
        }
}
