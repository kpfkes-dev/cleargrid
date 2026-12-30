#![forbid(unsafe_code)]

//! Interactive embedded charts (`SheetChart`) rendered directly on the worksheet canvas.
//! Supports drag by title bar, corner resize, deletion (`×` or `Delete`), and live
//! recalculation from worksheet cells.

use egui::{Align2, Color32, Context, FontId, Frame, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use crate::app_model::DesktopModel;
use crate::theme::Tokens;

#[derive(Debug, Clone, PartialEq)]
pub struct SheetChart {
    pub id: u64,
    pub title: String,
    pub chart_type: u8, // 0=Bar, 1=Line, 2=Pie
    pub bounds: (u32, u32, u32, u32),
    pub pos: Pos2,
    pub size: Vec2,
}

impl SheetChart {
    pub fn new(id: u64, title: String, chart_type: u8, bounds: (u32, u32, u32, u32)) -> Self {
        let offset = ((id.saturating_sub(1) % 4) as f32) * 24.0;
        Self {
            id,
            title,
            chart_type,
            bounds,
            pos: Pos2::new(360.0 + offset, 210.0 + offset),
            size: Vec2::new(320.0, 210.0),
        }
    }
}

pub fn draw_sheet_charts(
    ctx: &Context,
    tokens: &Tokens,
    model: &mut DesktopModel,
    selected_id: &mut Option<u64>,
    grid_rect: Rect,
) {
    if model.sheet_charts.is_empty() {
        return;
    }
    let palette = [
        tokens.accent,
        Color32::from_rgb(0x2F, 0x7A, 0xB8),
        Color32::from_rgb(0xC8, 0x8A, 0x1E),
        Color32::from_rgb(0xB3, 0x26, 0x1E),
        Color32::from_rgb(0x6C, 0x5B, 0xA6),
    ];
    let mut to_remove: Option<u64> = None;

    for idx in 0..model.sheet_charts.len() {
        let id = model.sheet_charts[idx].id;
        let title = model.sheet_charts[idx].title.clone();
        let chart_type = model.sheet_charts[idx].chart_type;
        let bounds = model.sheet_charts[idx].bounds;
        let mut pos = model.sheet_charts[idx].pos;
        let mut size = model.sheet_charts[idx].size;
        let is_selected = *selected_id == Some(id);
        let (labels, values) = model.numeric_series_in_bounds(bounds.0, bounds.1, bounds.2, bounds.3);

        let area_resp = egui::Area::new(egui::Id::new(("sheet_chart", id)))
            .order(egui::Order::Middle)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_clip_rect(grid_rect);
                let border_col = if is_selected { tokens.accent } else { tokens.border };
                let border_w = if is_selected { 2.0_f32 } else { 1.0_f32 };
                Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(border_w, border_col))
                    .corner_radius(3.0)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_size(size);
                        ui.set_max_size(size);
                        // Title / drag bar
                        let (bar_r, bar_resp) =
                            ui.allocate_exact_size(Vec2::new(size.x, 20.0), Sense::click_and_drag());
                        ui.painter().text(
                            Pos2::new(bar_r.left() + 2.0, bar_r.center().y),
                            Align2::LEFT_CENTER,
                            &title,
                            FontId::proportional(11.5),
                            tokens.text_grid,
                        );
                        if bar_resp.clicked() || bar_resp.drag_started() {
                            *selected_id = Some(id);
                        }
                        if bar_resp.dragged() {
                            let d = bar_resp.drag_delta();
                            pos.x = (pos.x + d.x).max(grid_rect.left() + 4.0);
                            pos.y = (pos.y + d.y).max(grid_rect.top() + 4.0);
                        }
                        // Close button `×`
                        let close_r = Rect::from_min_size(
                            Pos2::new(bar_r.right() - 18.0, bar_r.top() + 1.0),
                            Vec2::splat(18.0),
                        );
                        let close_resp = ui.interact(
                            close_r,
                            egui::Id::new(("sheet_chart_close", id)),
                            Sense::click(),
                        );
                        if close_resp.hovered() {
                            ui.painter().rect_filled(close_r, 2.0, Color32::from_rgb(0xFB, 0xDC, 0xDA));
                        }
                        ui.painter().text(
                            close_r.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            FontId::proportional(13.0),
                            tokens.danger,
                        );
                        if close_resp.clicked() {
                            to_remove = Some(id);
                        }

                        let plot_h = (size.y - 30.0).max(60.0);
                        let (canvas, c_resp) =
                            ui.allocate_exact_size(Vec2::new(size.x, plot_h), Sense::click());
                        if c_resp.clicked() {
                            *selected_id = Some(id);
                        }
                        paint_chart_body(ui.painter(), canvas, chart_type, &labels, &values, &palette, tokens);

                        // Resize corner handle (bottom-right)
                        let grip = Rect::from_min_size(
                            Pos2::new(canvas.right() - 12.0, canvas.bottom() - 12.0),
                            Vec2::splat(12.0),
                        );
                        let grip_resp = ui.interact(
                            grip,
                            egui::Id::new(("sheet_chart_resize", id)),
                            Sense::drag(),
                        );
                        if grip_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                        }
                        if grip_resp.dragged() {
                            let d = grip_resp.drag_delta();
                            size.x = (size.x + d.x).clamp(180.0, 900.0);
                            size.y = (size.y + d.y).clamp(130.0, 600.0);
                            *selected_id = Some(id);
                        }
                        ui.painter().line_segment(
                            [Pos2::new(grip.left() + 3.0, grip.bottom() - 2.0), Pos2::new(grip.right() - 2.0, grip.top() + 3.0)],
                            Stroke::new(1.2_f32, tokens.border),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(grip.left() + 7.0, grip.bottom() - 2.0), Pos2::new(grip.right() - 2.0, grip.top() + 7.0)],
                            Stroke::new(1.2_f32, tokens.border),
                        );
                    });
            });
        let _ = area_resp;
        model.sheet_charts[idx].pos = pos;
        model.sheet_charts[idx].size = size;
    }

    if let Some(rm) = to_remove {
        model.sheet_charts.retain(|c| c.id != rm);
        if *selected_id == Some(rm) {
            *selected_id = None;
        }
    }
}

fn paint_chart_body(
    p: &egui::Painter,
    canvas: Rect,
    chart_type: u8,
    labels: &[String],
    values: &[f64],
    palette: &[Color32; 5],
    tokens: &Tokens,
) {
    let plot = Rect::from_min_max(
        Pos2::new(canvas.left() + 18.0, canvas.top() + 8.0),
        Pos2::new(canvas.right() - 12.0, canvas.bottom() - 20.0),
    );
    if values.is_empty() {
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "No numeric cells",
            FontId::proportional(11.0),
            tokens.text_secondary,
        );
        return;
    }
    let max_v = values.iter().copied().map(f64::abs).fold(1.0_f64, f64::max);
    let axis_col = Color32::from_rgb(0x9A, 0xA4, 0xB2);
    match chart_type {
        0 => paint_bars(p, plot, labels, values, max_v, palette, axis_col, tokens.text_grid),
        1 => paint_line(p, plot, labels, values, max_v, tokens.accent, axis_col, tokens.text_grid),
        _ => paint_pie(p, plot, labels, values, palette, tokens.text_grid),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_bars(
    p: &egui::Painter,
    plot: Rect,
    labels: &[String],
    values: &[f64],
    max_v: f64,
    palette: &[Color32; 5],
    axis_col: Color32,
    text_col: Color32,
) {
    p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0_f32, axis_col));
    p.line_segment([plot.left_top(), plot.left_bottom()], Stroke::new(1.0_f32, axis_col));
    let slot = plot.width() / values.len() as f32;
    let bw = (slot * 0.62).max(8.0);
    for (i, &v) in values.iter().enumerate() {
        let h = ((v.abs() / max_v) as f32 * plot.height()).max(2.0);
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let bar = Rect::from_min_max(
            Pos2::new(cx - bw * 0.5, plot.bottom() - h),
            Pos2::new(cx + bw * 0.5, plot.bottom()),
        );
        p.rect_filled(bar, 2.0, palette[i % palette.len()]);
        if let Some(lbl) = labels.get(i) {
            p.text(
                Pos2::new(cx, plot.bottom() + 10.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(9.5),
                text_col,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_line(
    p: &egui::Painter,
    plot: Rect,
    labels: &[String],
    values: &[f64],
    max_v: f64,
    line_col: Color32,
    axis_col: Color32,
    text_col: Color32,
) {
    p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0_f32, axis_col));
    let step = if values.len() > 1 {
        plot.width() / (values.len() - 1) as f32
    } else {
        plot.width() * 0.5
    };
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            Pos2::new(
                plot.left() + step * i as f32,
                plot.bottom() - (v.abs() / max_v) as f32 * plot.height(),
            )
        })
        .collect();
    if pts.len() >= 2 {
        p.line(pts.clone(), Stroke::new(2.0_f32, line_col));
    }
    for (i, &pt) in pts.iter().enumerate() {
        p.circle_filled(pt, 3.2, line_col);
        if let Some(lbl) = labels.get(i) {
            p.text(
                Pos2::new(pt.x, plot.bottom() + 10.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(9.5),
                text_col,
            );
        }
    }
}

fn paint_pie(
    p: &egui::Painter,
    plot: Rect,
    labels: &[String],
    values: &[f64],
    palette: &[Color32; 5],
    text_col: Color32,
) {
    let sum: f64 = values.iter().map(|v| v.abs()).sum::<f64>().max(1e-9);
    let radius = (plot.height().min(plot.width()) * 0.44).max(18.0);
    let center = Pos2::new(plot.left() + radius + 16.0, plot.center().y);
    let mut ang = -std::f32::consts::FRAC_PI_2;
    for (i, &v) in values.iter().enumerate() {
        let sweep = ((v.abs() / sum) as f32) * std::f32::consts::TAU;
        let steps = ((sweep * 20.0).ceil() as usize).max(4);
        let mut pts = Vec::with_capacity(steps + 2);
        pts.push(center);
        for s in 0..=steps {
            let a = ang + sweep * (s as f32 / steps as f32);
            pts.push(Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius));
        }
        p.add(egui::Shape::convex_polygon(pts, palette[i % palette.len()], Stroke::new(0.8_f32, Color32::WHITE)));
        ang += sweep;
    }
    let lx = center.x + radius + 14.0;
    for (i, lbl) in labels.iter().take(6).enumerate() {
        let ly = plot.top() + 8.0 + i as f32 * 15.0;
        if ly < plot.bottom() {
            p.rect_filled(Rect::from_min_size(Pos2::new(lx, ly - 4.0), Vec2::splat(8.0)), 1.0, palette[i % palette.len()]);
            p.text(Pos2::new(lx + 12.0, ly), Align2::LEFT_CENTER, lbl, FontId::proportional(9.5), text_col);
        }
    }
}
