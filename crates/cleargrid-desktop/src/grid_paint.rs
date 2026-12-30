#![forbid(unsafe_code)]

//! Virtualized grid painter: cells, Excel-style auto-alignment, `[Red]` negative
//! masks, `###` numeric overflow, conditional formatting, headers, Freeze Panes,
//! trace arrows, and ink overlay.

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use engine_core::col_index_to_label;

use crate::app::{cell_font_id, cell_font_id_with_family, ClearGridApp, COL_HEADER_H, ROW_HEADER_W};
use crate::app_model::{BorderPreset, CellValueKind, CondPreset, HAlign};
use crate::icons::{self, Icon};

/// Excel-compatible default horizontal alignment when user leaves alignment as `Auto`.
pub fn effective_halign(explicit: HAlign, kind: CellValueKind) -> HAlign {
    match explicit {
        HAlign::Auto => match kind {
            CellValueKind::Numeric => HAlign::Right,
            CellValueKind::BoolOrError => HAlign::Center,
            CellValueKind::Text | CellValueKind::Empty => HAlign::Left,
        },
        other => other,
    }
}

/// Returns `###...` when a formatted numeric string overflows the cell's inner width.
pub fn numeric_overflow_text(text: &str, text_width: f32, inner_width: f32) -> String {
    if text_width <= inner_width + 0.5 {
        text.to_owned()
    } else {
        let count = ((inner_width / 6.5).floor() as usize).clamp(1, 24);
        "#".repeat(count)
    }
}

    pub fn draw_grid(app: &mut ClearGridApp, ui: &mut egui::Ui) {
        let t = app.tokens;
        let rect = ui.max_rect();
        app.last_grid_rect = rect;
        let resp = ui.allocate_rect(rect, Sense::click());
        let painter = ui.painter_at(rect);

        let rh_w = if app.show_headers { ROW_HEADER_W } else { 0.0 };
        let ch_h = if app.show_headers { COL_HEADER_H } else { 0.0 };
        let z = app.zoom.clamp(0.5, 2.0);
        let grid_origin = Pos2::new(rect.left() + rh_w, rect.top() + ch_h);
        let grid_w = (rect.width() - rh_w).max(1.0);
        let grid_h = (rect.height() - ch_h).max(1.0);

        // Mouse wheel scroll
        if resp.hovered() || ui.rect_contains_pointer(rect) {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            app.scroll_y = (app.scroll_y - delta.y / z).max(0.0);
            app.scroll_x = (app.scroll_x - delta.x / z).max(0.0);
        }

        let vis_w = (grid_w / z) as u64 + 1;
        let vis_h = (grid_h / z) as u64 + 1;
        let Some((r_first, r_last)) = app.rows.visible_range(app.scroll_y as u64, vis_h) else {
            return;
        };
        let Some((c_first, c_last)) = app.cols.visible_range(app.scroll_x as u64, vis_w) else {
            return;
        };

        // Background
        painter.rect_filled(rect, 0.0, t.bg_grid);
        if app.show_headers {
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), ch_h)), 0.0, t.bg_header);
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rh_w, rect.height())), 0.0, t.bg_header);
        }

        let font = FontId::proportional((11.5 * z).clamp(9.0, 20.0));
        let hfont = FontId::proportional((10.5 * z).clamp(8.5, 16.0));

        let (r0, c0, r1, c1) = app.selection.bounds();
        let mut filter_click_hit: Option<(u32, Pos2)> = None;

        // Rows, gridlines, active row highlight, and cell values
        let mut screen_row_offset = 0.0f32;
        for row in r_first..=r_last {
            if app.filter_active && app.model.is_row_hidden_by_filter(row) {
                continue;
            }
            let rh = app.rows.size_of(row) as f32 * z;
            let ry = if app.filter_active && !app.model.column_filters.is_empty() {
                let y = grid_origin.y + screen_row_offset;
                screen_row_offset += rh;
                y
            } else {
                grid_origin.y + (app.rows.offset_of(row) as f32 - app.scroll_y) * z
            };
            if ry > rect.bottom() {
                break;
            }
            if app.show_gridlines {
                painter.line_segment(
                    [Pos2::new(rect.left(), ry + rh), Pos2::new(rect.right(), ry + rh)],
                    Stroke::new(1.0_f32, t.grid_line),
                );
            }
            if app.show_headers {
                let active_r = row >= r0 && row <= r1;
                if active_r {
                    let hr = Rect::from_min_size(Pos2::new(rect.left(), ry), Vec2::new(rh_w, rh));
                    painter.rect_filled(hr, 0.0, t.bg_active);
                    painter.line_segment(
                        [Pos2::new(grid_origin.x - 1.0, ry), Pos2::new(grid_origin.x - 1.0, ry + rh)],
                        Stroke::new(2.0_f32, t.accent),
                    );
                }
                painter.text(
                    Pos2::new(rect.left() + rh_w * 0.5, ry + rh * 0.5),
                    Align2::CENTER_CENTER,
                    row.to_string(),
                    hfont.clone(),
                    if active_r { t.accent } else { t.text_secondary },
                );
            }
            for col in c_first..=c_last {
                let cx = grid_origin.x + (app.cols.offset_of(col) as f32 - app.scroll_x) * z;
                let cw = app.cols.size_of(col) as f32 * z;
                if cx > rect.right() {
                    break;
                }
                let st = app.model.style_of(row, col);
                let cell_rect = Rect::from_min_size(Pos2::new(cx, ry), Vec2::new(cw, rh));
                let cond_hit = app.model.eval_cond_format(row, col);
                let cond_vis = app.model.eval_cond_visual(row, col);
                let cond_bg = cond_hit
                    .and_then(|p| p.bg_rgb())
                    .map(|[br, bg, bb]| Color32::from_rgb(br, bg, bb));
                if let Some(bg) = cond_bg.or_else(|| st.bg_rgb.map(|[br, bg, bb]| Color32::from_rgb(br, bg, bb))) {
                    painter.rect_filled(cell_rect, 0.0, bg);
                }
                if let Some((frac, [br, bg, bb])) = cond_vis.bar {
                    let max_w = (cw - 4.0).max(1.0);
                    let bw = (max_w * frac).max(if frac > 0.0 { 2.0 } else { 0.0 });
                    if bw > 0.5 {
                        let bar_r = Rect::from_min_size(
                            Pos2::new(cx + 2.0, ry + 2.0),
                            Vec2::new(bw, (rh - 4.0).max(2.0)),
                        );
                        painter.rect_filled(bar_r, 1.0, Color32::from_rgba_unmultiplied(br, bg, bb, 150));
                        painter.rect_stroke(
                            bar_r,
                            1.0,
                            Stroke::new(0.8_f32, Color32::from_rgb(br, bg, bb)),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if let Some(tier) = cond_vis.icon_tier {
                    let icx = cx + 8.0;
                    let icy = ry + rh * 0.5;
                    let d = (rh * 0.22).clamp(3.0, 5.0);
                    let (pts, col) = if tier > 0 {
                        (
                            vec![Pos2::new(icx, icy - d), Pos2::new(icx - d, icy + d * 0.8), Pos2::new(icx + d, icy + d * 0.8)],
                            Color32::from_rgb(0x10, 0x7C, 0x41),
                        )
                    } else if tier < 0 {
                        (
                            vec![Pos2::new(icx, icy + d), Pos2::new(icx - d, icy - d * 0.8), Pos2::new(icx + d, icy - d * 0.8)],
                            Color32::from_rgb(0xC4, 0x2B, 0x1C),
                        )
                    } else {
                        (
                            vec![Pos2::new(icx + d, icy), Pos2::new(icx - d * 0.8, icy - d), Pos2::new(icx - d * 0.8, icy + d)],
                            Color32::from_rgb(0xD9, 0x91, 0x00),
                        )
                    };
                    painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                }
                match st.border {
                    BorderPreset::None => {}
                    BorderPreset::All => {
                        painter.rect_stroke(cell_rect, 0.0, Stroke::new(1.0_f32, Color32::from_rgb(0x88, 0x92, 0xA0)), egui::StrokeKind::Inside);
                    }
                    BorderPreset::Bottom => {
                        painter.line_segment(
                            [Pos2::new(cx, ry + rh), Pos2::new(cx + cw, ry + rh)],
                            Stroke::new(1.5_f32, t.text_grid),
                        );
                    }
                    BorderPreset::ThickBox => {
                        painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0_f32, t.text_grid), egui::StrokeKind::Inside);
                    }
                }
                let (disp, fmt_color, val_kind) = if app.show_formulas {
                    let raw = app.model.raw_of(row, col).to_owned();
                    (raw, None, CellValueKind::Text)
                } else {
                    app.model.display_styled_meta(row, col)
                };
                if !disp.is_empty() {
                    let inner_w = (cw - 8.0).max(1.0);
                    let clip = Rect::from_min_size(Pos2::new(cx + 4.0, ry), Vec2::new(inner_w, rh));
                    let cp = painter.with_clip_rect(clip);
                    let fg = cond_hit
                        .map(|p| {
                            if p == CondPreset::AccentBold {
                                t.accent
                            } else {
                                let [fr, fg, fb] = p.fg_rgb();
                                Color32::from_rgb(fr, fg, fb)
                            }
                        })
                        .or_else(|| fmt_color.map(|[fr, fg, fb]| Color32::from_rgb(fr, fg, fb)))
                        .unwrap_or_else(|| {
                            st.fg_rgb
                                .map(|[fr, fg, fb]| Color32::from_rgb(fr, fg, fb))
                                .unwrap_or(t.text_grid)
                        });
                    let eff_align = effective_halign(st.align, val_kind);
                    let (tx, align) = match eff_align {
                        HAlign::Left | HAlign::Auto => (cx + 6.0, Align2::LEFT_CENTER),
                        HAlign::Center => (cx + cw * 0.5, Align2::CENTER_CENTER),
                        HAlign::Right => (cx + cw - 6.0, Align2::RIGHT_CENTER),
                    };
                    let is_bold = st.bold || cond_hit == Some(CondPreset::AccentBold);
                    let sz = if st.font_size == 0 { 11.5 } else { st.font_size as f32 };
                    let f = if is_bold || st.italic || st.font_family != 0 {
                        cell_font_id_with_family((sz * z).clamp(9.0, 24.0), is_bold, st.italic, st.font_family)
                    } else {
                        font.clone()
                    };
                    let shown = if val_kind == CellValueKind::Numeric && !app.show_formulas {
                        let tw = painter.layout_no_wrap(disp.clone(), f.clone(), fg).size().x;
                        numeric_overflow_text(&disp, tw, inner_w)
                    } else {
                        disp
                    };
                    let galley = cp.text(Pos2::new(tx, ry + rh * 0.5), align, shown, f, fg);
                    if st.underline {
                        cp.line_segment(
                            [Pos2::new(galley.left(), galley.bottom()), Pos2::new(galley.right(), galley.bottom())],
                            Stroke::new(1.0_f32, fg),
                        );
                    }
                }
                if app.model.is_valid_cell(row, col).is_err() {
                    let dot = Pos2::new(cell_rect.right() - 4.0, cell_rect.top() + 4.0);
                    painter.circle_filled(dot, 2.5, t.danger);
                }
                if app.model.trace_precedents.contains(&(row, col)) {
                    painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0_f32, Color32::from_rgb(0x2F, 0x7A, 0xB8)), egui::StrokeKind::Inside);
                } else if app.model.trace_dependents.contains(&(row, col)) {
                    painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0_f32, Color32::from_rgb(0xC8, 0x8A, 0x1E)), egui::StrokeKind::Inside);
                }
                if app.model.comments.contains_key(&(row, col)) {
                    let tri = vec![
                        Pos2::new(cell_rect.right() - 7.0, cell_rect.top()),
                        Pos2::new(cell_rect.right(), cell_rect.top()),
                        Pos2::new(cell_rect.right(), cell_rect.top() + 7.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(tri, Color32::from_rgb(0xC8, 0x8A, 0x1E), Stroke::NONE));
                }
                if let Some(&checked) = app.model.checkboxes.get(&(row, col)) {
                    let box_r = Rect::from_center_size(cell_rect.center(), Vec2::splat((13.0 * z).clamp(9.0, 18.0)));
                    painter.rect_filled(box_r, 2.0, if checked { t.accent } else { Color32::WHITE });
                    painter.rect_stroke(box_r, 2.0, Stroke::new(1.2_f32, if checked { t.accent } else { Color32::from_rgb(0x6C, 0x75, 0x82) }), egui::StrokeKind::Inside);
                    if checked {
                        painter.line(
                            vec![
                                Pos2::new(box_r.left() + 3.0, box_r.center().y),
                                Pos2::new(box_r.center().x - 0.5, box_r.bottom() - 3.0),
                                Pos2::new(box_r.right() - 2.5, box_r.top() + 3.0),
                            ],
                            Stroke::new(1.6_f32, Color32::WHITE),
                        );
                    }
                }
                if let Some(series) = app.model.sparklines.get(&(row, col))
                    && !series.is_empty() {
                        let inner = cell_rect.shrink2(Vec2::new(5.0, 4.0));
                        let max_v = series.iter().copied().map(f64::abs).fold(1.0_f64, f64::max);
                        let bw = (inner.width() / series.len() as f32).max(2.0);
                        for (si, &sv) in series.iter().enumerate() {
                            let h = ((sv.abs() / max_v) as f32 * inner.height()).max(2.0);
                            let br = Rect::from_min_max(
                                Pos2::new(inner.left() + si as f32 * bw + 1.0, inner.bottom() - h),
                                Pos2::new(inner.left() + (si + 1) as f32 * bw - 1.0, inner.bottom()),
                            );
                            painter.rect_filled(br, 1.0, t.accent);
                        }
                    }
                if app.model.hyperlinks.contains_key(&(row, col)) {
                    painter.line_segment(
                        [Pos2::new(cell_rect.left() + 5.0, cell_rect.bottom() - 4.0), Pos2::new(cell_rect.right() - 5.0, cell_rect.bottom() - 4.0)],
                        Stroke::new(1.0_f32, Color32::from_rgb(0x2F, 0x7A, 0xB8)),
                    );
                }
                // AutoFilter dropdown chevron in header row 1
                if app.filter_active && row == 1 && col <= 12 {
                    let fb = Rect::from_min_size(
                        Pos2::new(cell_rect.right() - 15.0, cell_rect.top() + 3.0),
                        Vec2::new(13.0, (cell_rect.height() - 6.0).max(10.0)),
                    );
                    let is_filtered = app.model.column_filters.contains_key(&col);
                    painter.rect_filled(fb, 2.0, if is_filtered { t.accent } else { t.bg_header });
                    painter.rect_stroke(fb, 2.0, Stroke::new(1.0_f32, if is_filtered { t.accent } else { t.border }), egui::StrokeKind::Inside);
                    icons::draw(
                        &painter,
                        Icon::ChevronDown,
                        fb.shrink(2.0),
                        if is_filtered { t.text_on_accent } else { t.icon_primary },
                    );
                    if resp.clicked()
                        && let Some(p) = resp.interact_pointer_pos()
                            && fb.expand(3.0).contains(p) {
                                filter_click_hit = Some((col, fb.left_bottom()));
                            }
                }
            }
        }
        if let Some(hit) = filter_click_hit {
            crate::grid_editor::commit_edit(app, Some(ui.ctx()), 0, 0);
            app.filter_menu_col = if app.filter_menu_col.map(|x| x.0) == Some(hit.0) {
                None
            } else {
                Some(hit)
            };
        }

        // Vertical lines & column headers
        for col in c_first..=c_last {
            let cx = grid_origin.x + (app.cols.offset_of(col) as f32 - app.scroll_x) * z;
            let cw = app.cols.size_of(col) as f32 * z;
            if cx > rect.right() {
                break;
            }
            if app.show_gridlines {
                painter.line_segment(
                    [Pos2::new(cx + cw, rect.top()), Pos2::new(cx + cw, rect.bottom())],
                    Stroke::new(1.0_f32, t.grid_line),
                );
            }
            if app.show_headers {
                let active_c = col >= c0 && col <= c1;
                if active_c {
                    let hc = Rect::from_min_size(Pos2::new(cx, rect.top()), Vec2::new(cw, ch_h));
                    painter.rect_filled(hc, 0.0, t.bg_active);
                    painter.line_segment(
                        [Pos2::new(cx, grid_origin.y - 1.0), Pos2::new(cx + cw, grid_origin.y - 1.0)],
                        Stroke::new(2.0_f32, t.accent),
                    );
                }
                let label = col_index_to_label(col).unwrap_or_default();
                painter.text(
                    Pos2::new(cx + cw * 0.5, rect.top() + ch_h * 0.5),
                    Align2::CENTER_CENTER,
                    label,
                    hfont.clone(),
                    if active_c { t.accent } else { t.text_secondary },
                );
            }
        }

        if app.show_headers {
            // Corner Select-All button with subtle diagonal triangle
            let corner = Rect::from_min_size(rect.min, Vec2::new(rh_w, ch_h));
            painter.rect_filled(corner, 0.0, t.bg_header);
            let tri = vec![
                Pos2::new(corner.right() - 5.0, corner.bottom() - 4.0),
                Pos2::new(corner.right() - 14.0, corner.bottom() - 4.0),
                Pos2::new(corner.right() - 5.0, corner.bottom() - 13.0),
            ];
            painter.add(egui::Shape::convex_polygon(tri, t.icon_muted, Stroke::NONE));

            painter.line_segment(
                [Pos2::new(rect.left(), grid_origin.y), Pos2::new(rect.right(), grid_origin.y)],
                Stroke::new(1.0_f32, t.border),
            );
            painter.line_segment(
                [Pos2::new(grid_origin.x, rect.top()), Pos2::new(grid_origin.x, rect.bottom())],
                Stroke::new(1.0_f32, t.border),
            );
        }

        // Selection box
        let sx = grid_origin.x + (app.cols.offset_of(c0) as f32 - app.scroll_x) * z;
        let sy = grid_origin.y + (app.rows.offset_of(r0) as f32 - app.scroll_y) * z;
        let sw = (app.cols.offset_of(c1) + u64::from(app.cols.size_of(c1)) - app.cols.offset_of(c0)) as f32 * z;
        let sh = (app.rows.offset_of(r1) + u64::from(app.rows.size_of(r1)) - app.rows.offset_of(r0)) as f32 * z;
        let sel_rect = Rect::from_min_size(Pos2::new(sx, sy), Vec2::new(sw, sh));
        let fill_handle = Rect::from_center_size(Pos2::new(sel_rect.right(), sel_rect.bottom()), Vec2::splat(7.0));
        if sel_rect.right() > grid_origin.x && sel_rect.bottom() > grid_origin.y {
            painter.rect_filled(sel_rect, 0.0, t.accent_soft);
            painter.rect_stroke(sel_rect, 0.0, Stroke::new(2.0_f32, t.accent), egui::StrokeKind::Inside);
            painter.rect_filled(fill_handle.expand(1.0), 0.0, Color32::WHITE);
            painter.rect_filled(fill_handle, 0.0, t.accent);
        }

        // Visual Print Area outline
        if let Some((pr0, pc0, pr1, pc1)) = app.model.print_area {
            let px = grid_origin.x + (app.cols.offset_of(pc0) as f32 - app.scroll_x) * z;
            let py = grid_origin.y + (app.rows.offset_of(pr0) as f32 - app.scroll_y) * z;
            let pw = (app.cols.offset_of(pc1) + u64::from(app.cols.size_of(pc1)) - app.cols.offset_of(pc0)) as f32 * z;
            let ph = (app.rows.offset_of(pr1) + u64::from(app.rows.size_of(pr1)) - app.rows.offset_of(pr0)) as f32 * z;
            painter.rect_stroke(
                Rect::from_min_size(Pos2::new(px, py), Vec2::new(pw, ph)),
                0.0,
                Stroke::new(1.5_f32, Color32::from_rgb(0x2F, 0x7A, 0xB8)),
                egui::StrokeKind::Inside,
            );
        }

        // Real split-scroll Freeze Panes (pins row 1 & column A over scrolled grid)
        if app.freeze_panes {
            let fy_h = app.rows.size_of(1) as f32 * z;
            let fx_w = app.cols.size_of(1) as f32 * z;
            let fy = grid_origin.y + fy_h;
            let fx = grid_origin.x + fx_w;
            // Pin row 1 across visible columns
            let row1_band = Rect::from_min_max(Pos2::new(rect.left(), grid_origin.y), Pos2::new(rect.right(), fy));
            painter.rect_filled(row1_band, 0.0, t.bg_grid);
            if app.show_headers {
                painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), grid_origin.y), Vec2::new(rh_w, fy_h)), 0.0, t.bg_header);
                painter.text(Pos2::new(rect.left() + rh_w * 0.5, grid_origin.y + fy_h * 0.5), Align2::CENTER_CENTER, "1", hfont.clone(), t.text_secondary);
            }
            for col in c_first..=c_last {
                let cx = grid_origin.x + (app.cols.offset_of(col) as f32 - app.scroll_x) * z;
                let cw = app.cols.size_of(col) as f32 * z;
                if cx > rect.right() { break; }
                let cr = Rect::from_min_size(Pos2::new(cx, grid_origin.y), Vec2::new(cw, fy_h));
                if app.show_gridlines {
                    painter.rect_stroke(cr, 0.0, Stroke::new(1.0_f32, t.grid_line), egui::StrokeKind::Inside);
                }
                let txt = app.model.display_styled(1, col);
                if !txt.is_empty() {
                    let cp = painter.with_clip_rect(cr.shrink2(Vec2::new(4.0, 0.0)));
                    cp.text(Pos2::new(cx + 6.0, cr.center().y), Align2::LEFT_CENTER, txt, cell_font_id(11.5 * z, true, false), t.text_grid);
                }
            }
            // Pin column A across visible rows
            let col1_band = Rect::from_min_max(Pos2::new(grid_origin.x, grid_origin.y), Pos2::new(fx, rect.bottom()));
            painter.rect_filled(col1_band, 0.0, t.bg_grid);
            for row in r_first..=r_last {
                if app.filter_active && app.model.is_row_hidden_by_filter(row) {
                    continue;
                }
                let rh = app.rows.size_of(row) as f32 * z;
                let ry = grid_origin.y + (app.rows.offset_of(row) as f32 - app.scroll_y) * z;
                if ry < fy - 1.0 || ry > rect.bottom() { continue; }
                let cr = Rect::from_min_size(Pos2::new(grid_origin.x, ry), Vec2::new(fx_w, rh));
                if app.show_gridlines {
                    painter.rect_stroke(cr, 0.0, Stroke::new(1.0_f32, t.grid_line), egui::StrokeKind::Inside);
                }
                let txt = app.model.display_styled(row, 1);
                if !txt.is_empty() {
                    let cp = painter.with_clip_rect(cr.shrink2(Vec2::new(4.0, 0.0)));
                    cp.text(Pos2::new(grid_origin.x + 6.0, cr.center().y), Align2::LEFT_CENTER, txt, font.clone(), t.text_grid);
                }
            }
            // Frozen A1 corner cell & pinned column A header
            if app.show_headers {
                let col_a_hdr = Rect::from_min_size(Pos2::new(grid_origin.x, rect.top()), Vec2::new(fx_w, ch_h));
                painter.rect_filled(col_a_hdr, 0.0, t.bg_header);
                painter.text(col_a_hdr.center(), Align2::CENTER_CENTER, "A", hfont.clone(), t.text_secondary);
            }
            let a1_r = Rect::from_min_size(grid_origin, Vec2::new(fx_w, fy_h));
            painter.rect_filled(a1_r, 0.0, t.bg_grid);
            if app.show_gridlines {
                painter.rect_stroke(a1_r, 0.0, Stroke::new(1.0_f32, t.grid_line), egui::StrokeKind::Inside);
            }
            let a1_txt = app.model.display_styled(1, 1);
            if !a1_txt.is_empty() {
                let cp = painter.with_clip_rect(a1_r.shrink2(Vec2::new(4.0, 0.0)));
                cp.text(Pos2::new(a1_r.left() + 6.0, a1_r.center().y), Align2::LEFT_CENTER, a1_txt, cell_font_id(11.5 * z, true, false), t.text_grid);
            }
            painter.line_segment([Pos2::new(rect.left(), fy), Pos2::new(rect.right(), fy)], Stroke::new(2.0_f32, Color32::from_rgb(0x4A, 0x54, 0x62)));
            painter.line_segment([Pos2::new(fx, rect.top()), Pos2::new(fx, rect.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(0x4A, 0x54, 0x62)));
        }

        // Vector Trace Precedents / Dependents arrows
        if let Some((or, oc)) = app.model.trace_origin {
            let cell_center = |rr: u32, cc: u32| -> Pos2 {
                let x = grid_origin.x + (app.cols.offset_of(cc) as f32 + app.cols.size_of(cc) as f32 * 0.5 - app.scroll_x) * z;
                let y = grid_origin.y + (app.rows.offset_of(rr) as f32 + app.rows.size_of(rr) as f32 * 0.5 - app.scroll_y) * z;
                Pos2::new(x, y)
            };
            let draw_arrow = |from: Pos2, to: Pos2, color: Color32| {
                painter.circle_filled(from, 3.5, color);
                painter.line_segment([from, to], Stroke::new(1.8_f32, color));
                let dir = to - from;
                let len = dir.length();
                if len > 6.0 {
                    let u = dir / len;
                    let n = Vec2::new(-u.y, u.x);
                    let tip = to;
                    let left = to - u * 8.0 + n * 4.0;
                    let right = to - u * 8.0 - n * 4.0;
                    painter.add(egui::Shape::convex_polygon(vec![tip, left, right], color, Stroke::NONE));
                }
            };
            let origin_pt = cell_center(or, oc);
            for &(pr, pc) in &app.model.trace_precedents {
                draw_arrow(cell_center(pr, pc), origin_pt, t.icon_blue);
            }
            for &(dr, dc) in &app.model.trace_dependents {
                draw_arrow(origin_pt, cell_center(dr, dc), t.accent);
            }
        }

        // Ink overlay strokes (Draw tab)
        for stroke_pts in &app.model.ink_strokes {
            if stroke_pts.len() >= 2 {
                let pts: Vec<Pos2> = stroke_pts.iter().map(|&(dx, dy)| Pos2::new(grid_origin.x + dx, grid_origin.y + dy)).collect();
                painter.line(pts, Stroke::new(2.2_f32, t.accent));
            }
        }


        crate::grid_editor::draw_inline_editor(app, ui, rect, grid_origin);
        crate::grid_interact::handle_grid_interaction(
            app,
            ui,
            &resp,
            &painter,
            rect,
            grid_origin,
            grid_w,
            grid_h,
            z,
            r_first,
            r_last,
            c_first,
            c_last,
            r0,
            c0,
            r1,
            c1,
            fill_handle,
        );
    }
