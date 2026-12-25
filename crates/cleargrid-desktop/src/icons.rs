#![forbid(unsafe_code)]

//! Minimalist vector icons rendered directly via `egui::Painter` using theme colors.
//! Zero external PNG/SVG assets.

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    NewFile,
    Open,
    Save,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Painter,
    Merge,
    CondFmt,
    StylePreset,
    Bold,
    Italic,
    Underline,
    Clear,
    Sum,
    Search,
    Palette,
    Borders,
    AlignTop,
    AlignMid,
    AlignBot,
    AlignLeft,
    AlignCenter,
    AlignRight,
    RowInsert,
    Trash,
    Margins,
    Orientation,
    PageSize,
    Table,
    Chart,
    Pivot,
    Function,
    Comment,
    SortAsc,
    SortDesc,
    Filter,
    Validate,
    Dedupe,
    Recalc,
    XRay,
    Heatmap,
    PrDiff,
    Accept,
    Reject,
    Shield,
    SunMoon,
    ZoomIn,
    ZoomOut,
    Gridlines,
    Headers,
    Freeze,
    Plus,
    Recent,
    ChevronDown,
    Link,
    Sparkline,
    GoalSeek,
    CursorSelect,
    Keyboard,
    Home,
    Info,
    Export,
    Settings,
    Print,
}

/// Draw `icon` with semantic multi-tone accent color chosen from `Tokens`.
pub fn draw_semantic(painter: &Painter, icon: Icon, rect: Rect, tokens: &Tokens) {
    let accent = match icon {
        Icon::Chart
        | Icon::Filter
        | Icon::SortAsc
        | Icon::SortDesc
        | Icon::Link
        | Icon::Sparkline
        | Icon::GoalSeek
        | Icon::CursorSelect
        | Icon::XRay
        | Icon::Recalc
        | Icon::ZoomIn
        | Icon::ZoomOut
        | Icon::PrDiff => tokens.icon_blue,
        Icon::Comment
        | Icon::CondFmt
        | Icon::StylePreset
        | Icon::Shield
        | Icon::SunMoon
        | Icon::Keyboard
        | Icon::Heatmap => tokens.icon_amber,
        Icon::Trash | Icon::Reject | Icon::Clear | Icon::Dedupe => tokens.icon_danger,
        _ => tokens.accent,
    };
    draw_accented(painter, icon, rect, tokens.icon_primary, accent);
}

/// Draw `icon` centered inside `rect` with stroke/fill color `color`.
pub fn draw(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    draw_accented(painter, icon, rect, color, color);
}

/// Draw `icon` with a neutral primary color and an optional subtle two-tone accent color.
pub fn draw_accented(painter: &Painter, icon: Icon, rect: Rect, color: Color32, accent: Color32) {
    let s = rect.width().min(rect.height()).max(8.0);
    let c = rect.center();
    let p = |dx: f32, dy: f32| Pos2::new(c.x + dx * s * 0.5, c.y + dy * s * 0.5);
    let stroke = Stroke::new((s * 0.08).clamp(1.0, 1.8), color);
    let thin = Stroke::new((s * 0.065).clamp(0.9, 1.4), color);
    let acc_stroke = Stroke::new((s * 0.085).clamp(1.1, 1.9), accent);

    match icon {
        Icon::NewFile => {
            let pts = [
                p(-0.52, -0.78),
                p(0.18, -0.78),
                p(0.54, -0.42),
                p(0.54, 0.78),
                p(-0.52, 0.78),
                p(-0.52, -0.78),
            ];
            painter.line(pts.to_vec(), stroke);
            painter.line_segment([p(0.18, -0.78), p(0.18, -0.42)], thin);
            painter.line_segment([p(0.18, -0.42), p(0.54, -0.42)], thin);
            painter.line_segment([p(-0.22, 0.16), p(0.24, 0.16)], thin);
            painter.line_segment([p(0.01, -0.07), p(0.01, 0.39)], thin);
        }
        Icon::Open => {
            let body = Rect::from_min_max(p(-0.78, -0.25), p(0.78, 0.65));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Inside);
            let tab = [
                p(-0.78, -0.25),
                p(-0.78, -0.58),
                p(-0.12, -0.58),
                p(0.06, -0.25),
            ];
            painter.line(tab.to_vec(), stroke);
        }
        Icon::Save => {
            let r = Rect::from_min_max(p(-0.68, -0.68), p(0.68, 0.68));
            painter.rect_stroke(r, 1.5, stroke, egui::StrokeKind::Inside);
            let top = Rect::from_min_max(p(-0.38, -0.68), p(0.26, -0.22));
            painter.rect_stroke(top, 0.5, thin, egui::StrokeKind::Inside);
            let bot = Rect::from_min_max(p(-0.42, 0.14), p(0.42, 0.68));
            painter.rect_stroke(bot, 0.5, thin, egui::StrokeKind::Inside);
        }
        Icon::Undo => {
            painter.line_segment([p(-0.62, -0.05), p(-0.22, -0.45)], stroke);
            painter.line_segment([p(-0.62, -0.05), p(-0.22, 0.35)], stroke);
            painter.line(
                vec![p(-0.56, -0.05), p(0.32, -0.05), p(0.62, 0.25), p(0.45, 0.58)],
                stroke,
            );
        }
        Icon::Redo => {
            painter.line_segment([p(0.62, -0.05), p(0.22, -0.45)], stroke);
            painter.line_segment([p(0.62, -0.05), p(0.22, 0.35)], stroke);
            painter.line(
                vec![p(0.56, -0.05), p(-0.32, -0.05), p(-0.62, 0.25), p(-0.45, 0.58)],
                stroke,
            );
        }
        Icon::Cut => {
            painter.circle_stroke(p(-0.36, 0.42), s * 0.14, acc_stroke);
            painter.circle_stroke(p(0.36, 0.42), s * 0.14, acc_stroke);
            painter.line_segment([p(-0.25, 0.28), p(0.42, -0.62)], stroke);
            painter.line_segment([p(0.25, 0.28), p(-0.42, -0.62)], stroke);
        }
        Icon::Copy => {
            let back = Rect::from_min_max(p(-0.65, -0.68), p(0.22, 0.36));
            painter.rect_stroke(back, 1.0, thin, egui::StrokeKind::Inside);
            let front = Rect::from_min_max(p(-0.22, -0.28), p(0.65, 0.72));
            painter.rect_stroke(front, 1.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::Paste => {
            let board = Rect::from_min_max(p(-0.56, -0.48), p(0.56, 0.74));
            painter.rect_filled(board.shrink(1.0), 1.5, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36));
            painter.rect_stroke(board, 1.5, stroke, egui::StrokeKind::Inside);
            let clip = Rect::from_min_max(p(-0.26, -0.72), p(0.26, -0.34));
            painter.rect_filled(clip, 1.2, accent);
            let sheet = Rect::from_min_max(p(-0.30, -0.14), p(0.32, 0.48));
            painter.rect_filled(sheet, 0.5, Color32::WHITE);
            painter.rect_stroke(sheet, 0.5, thin, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.16, 0.08), p(0.18, 0.08)], acc_stroke);
            painter.line_segment([p(-0.16, 0.28), p(0.10, 0.28)], thin);
        }
        Icon::Painter => {
            let brush = Rect::from_min_max(p(-0.48, -0.72), p(0.48, -0.18));
            painter.rect_stroke(brush, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(0.0, -0.18), p(0.0, 0.16)], stroke);
            let handle = Rect::from_min_max(p(-0.14, 0.16), p(0.14, 0.72));
            painter.rect_filled(handle, 1.0, accent);
        }
        Icon::Merge => {
            let r = Rect::from_min_max(p(-0.7, -0.46), p(0.7, 0.46));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.46, 0.0), p(-0.12, 0.0)], acc_stroke);
            painter.line_segment([p(-0.24, -0.18), p(-0.12, 0.0)], acc_stroke);
            painter.line_segment([p(-0.24, 0.18), p(-0.12, 0.0)], acc_stroke);
            painter.line_segment([p(0.46, 0.0), p(0.12, 0.0)], acc_stroke);
            painter.line_segment([p(0.24, -0.18), p(0.12, 0.0)], acc_stroke);
            painter.line_segment([p(0.24, 0.18), p(0.12, 0.0)], acc_stroke);
        }
        Icon::CondFmt => {
            let r = Rect::from_min_max(p(-0.68, -0.62), p(0.68, 0.62));
            painter.rect_stroke(r, 1.0, thin, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(-0.56, -0.48), p(-0.08, -0.12)), 0.5, accent);
            painter.rect_filled(Rect::from_min_max(p(-0.56, 0.08), p(0.28, 0.44)), 0.5, Color32::from_rgb(0xC8, 0x8A, 0x1E));
            painter.line_segment([p(0.08, -0.3), p(0.56, -0.3)], thin);
        }
        Icon::StylePreset => {
            let r = Rect::from_min_max(p(-0.68, -0.58), p(0.68, 0.58));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(-0.68, -0.58), p(0.68, -0.18)), 0.0, accent);
            painter.line_segment([p(-0.42, 0.18), p(0.42, 0.18)], thin);
        }
        Icon::Bold => {
            painter.line_segment([p(-0.35, -0.65), p(-0.35, 0.65)], Stroke::new(stroke.width * 1.4, color));
            painter.line(
                vec![p(-0.35, -0.62), p(0.22, -0.62), p(0.36, -0.32), p(0.2, -0.02), p(-0.35, -0.02)],
                stroke,
            );
            painter.line(
                vec![p(-0.35, -0.02), p(0.28, -0.02), p(0.42, 0.32), p(0.26, 0.64), p(-0.35, 0.64)],
                stroke,
            );
        }
        Icon::Italic => {
            painter.line_segment([p(-0.1, -0.62), p(0.36, -0.62)], thin);
            painter.line_segment([p(0.14, -0.62), p(-0.14, 0.62)], stroke);
            painter.line_segment([p(-0.36, 0.62), p(0.1, 0.62)], thin);
        }
        Icon::Underline => {
            painter.line(
                vec![p(-0.38, -0.6), p(-0.38, 0.08), p(-0.2, 0.34), p(0.2, 0.34), p(0.38, 0.08), p(0.38, -0.6)],
                stroke,
            );
            painter.line_segment([p(-0.52, 0.66), p(0.52, 0.66)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(p(-0.12, -0.12), s * 0.27, stroke);
            painter.line_segment([p(0.26, 0.26), p(0.68, 0.68)], acc_stroke);
        }
        Icon::Palette => {
            // Crisp spreadsheet cell/table with accented header bar and corner edit tab
            let r = Rect::from_min_max(p(-0.68, -0.62), p(0.68, 0.62));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(-0.68, -0.62), p(0.68, -0.26)), 0.5, accent);
            painter.line_segment([p(-0.68, 0.16), p(0.68, 0.16)], thin);
            painter.line_segment([p(-0.1, -0.26), p(-0.1, 0.62)], thin);
            let corner = vec![p(0.28, 0.62), p(0.68, 0.62), p(0.68, 0.22)];
            painter.add(egui::Shape::convex_polygon(corner, accent, Stroke::NONE));
        }
        Icon::Borders => {
            let r = Rect::from_min_max(p(-0.68, -0.68), p(0.68, 0.68));
            painter.rect_stroke(r, 0.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.68, 0.0), p(0.68, 0.0)], acc_stroke);
            painter.line_segment([p(0.0, -0.68), p(0.0, 0.68)], acc_stroke);
        }
        Icon::AlignTop => {
            painter.line_segment([p(-0.62, -0.52), p(0.62, -0.52)], stroke);
            painter.line_segment([p(-0.42, -0.14), p(0.42, -0.14)], thin);
            painter.line_segment([p(-0.56, 0.24), p(0.56, 0.24)], thin);
        }
        Icon::AlignMid => {
            painter.line_segment([p(-0.62, -0.34), p(0.62, -0.34)], thin);
            painter.line_segment([p(-0.42, 0.0), p(0.42, 0.0)], stroke);
            painter.line_segment([p(-0.56, 0.34), p(0.56, 0.34)], thin);
        }
        Icon::AlignBot => {
            painter.line_segment([p(-0.56, -0.24), p(0.56, -0.24)], thin);
            painter.line_segment([p(-0.42, 0.14), p(0.42, 0.14)], thin);
            painter.line_segment([p(-0.62, 0.52), p(0.62, 0.52)], stroke);
        }
        Icon::AlignLeft => {
            painter.line_segment([p(-0.62, -0.44), p(0.62, -0.44)], stroke);
            painter.line_segment([p(-0.62, 0.0), p(0.18, 0.0)], thin);
            painter.line_segment([p(-0.62, 0.44), p(0.46, 0.44)], stroke);
        }
        Icon::AlignCenter => {
            painter.line_segment([p(-0.62, -0.44), p(0.62, -0.44)], stroke);
            painter.line_segment([p(-0.36, 0.0), p(0.36, 0.0)], thin);
            painter.line_segment([p(-0.52, 0.44), p(0.52, 0.44)], stroke);
        }
        Icon::AlignRight => {
            painter.line_segment([p(-0.62, -0.44), p(0.62, -0.44)], stroke);
            painter.line_segment([p(-0.18, 0.0), p(0.62, 0.0)], thin);
            painter.line_segment([p(-0.46, 0.44), p(0.62, 0.44)], stroke);
        }
        Icon::RowInsert => {
            let r = Rect::from_min_max(p(-0.68, -0.3), p(0.68, 0.3));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.22, 0.0), p(0.22, 0.0)], thin);
            painter.line_segment([p(0.0, -0.2), p(0.0, 0.2)], thin);
        }
        Icon::Trash => {
            painter.line_segment([p(-0.58, -0.45), p(0.58, -0.45)], stroke);
            painter.line_segment([p(-0.22, -0.66), p(0.22, -0.66)], thin);
            let body = Rect::from_min_max(p(-0.44, -0.35), p(0.44, 0.68));
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.15, -0.12), p(-0.15, 0.44)], thin);
            painter.line_segment([p(0.15, -0.12), p(0.15, 0.44)], thin);
        }
        Icon::Margins => {
            let outer = Rect::from_min_max(p(-0.62, -0.72), p(0.62, 0.72));
            painter.rect_stroke(outer, 1.0, stroke, egui::StrokeKind::Inside);
            let inner = Rect::from_min_max(p(-0.34, -0.42), p(0.34, 0.42));
            painter.rect_stroke(inner, 0.5, thin, egui::StrokeKind::Inside);
        }
        Icon::Orientation => {
            let doc = Rect::from_min_max(p(-0.46, -0.68), p(0.46, 0.68));
            painter.rect_stroke(doc, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.16, -0.22), p(0.22, 0.16)], thin);
            painter.line_segment([p(0.22, -0.22), p(0.22, 0.16)], thin);
            painter.line_segment([p(-0.16, 0.16), p(0.22, 0.16)], thin);
        }
        Icon::PageSize => {
            let doc = Rect::from_min_max(p(-0.56, -0.72), p(0.56, 0.72));
            painter.rect_stroke(doc, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.32, 0.0), p(0.32, 0.0)], thin);
            painter.line_segment([p(0.0, -0.42), p(0.0, 0.42)], thin);
        }
        Icon::Clear => {
            painter.line_segment([p(-0.52, -0.52), p(0.52, 0.52)], acc_stroke);
            painter.line_segment([p(0.52, -0.52), p(-0.52, 0.52)], acc_stroke);
        }
        Icon::Sum => {
            painter.line(
                vec![
                    p(0.48, -0.68),
                    p(-0.48, -0.68),
                    p(0.16, 0.0),
                    p(-0.48, 0.68),
                    p(0.48, 0.68),
                ],
                acc_stroke,
            );
        }
        Icon::Table => {
            let r = Rect::from_min_max(p(-0.7, -0.58), p(0.7, 0.62));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(-0.7, -0.58), p(0.7, -0.18)), 0.0, accent);
            painter.line_segment([p(-0.7, 0.22), p(0.7, 0.22)], thin);
            painter.line_segment([p(-0.12, -0.18), p(-0.12, 0.62)], thin);
            painter.line_segment([p(0.3, -0.18), p(0.3, 0.62)], thin);
        }
        Icon::Chart => {
            painter.line_segment([p(-0.68, -0.68), p(-0.68, 0.65)], thin);
            painter.line_segment([p(-0.68, 0.65), p(0.72, 0.65)], thin);
            painter.rect_filled(Rect::from_min_max(p(-0.44, 0.1), p(-0.18, 0.62)), 0.5, Color32::from_rgb(0x2F, 0x7A, 0xB8));
            painter.rect_filled(Rect::from_min_max(p(-0.04, -0.32), p(0.22, 0.62)), 0.5, accent);
            painter.rect_filled(Rect::from_min_max(p(0.36, -0.58), p(0.62, 0.62)), 0.5, Color32::from_rgb(0xC8, 0x8A, 0x1E));
        }
        Icon::Pivot => {
            let r = Rect::from_min_max(p(-0.68, -0.6), p(0.68, 0.6));
            painter.rect_filled(Rect::from_min_max(p(-0.68, -0.6), p(0.68, -0.12)), 0.5, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 64));
            painter.rect_filled(Rect::from_min_max(p(-0.68, -0.12), p(-0.15, 0.6)), 0.5, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.68, -0.12), p(0.68, -0.12)], stroke);
            painter.line_segment([p(-0.15, -0.6), p(-0.15, 0.6)], stroke);
            painter.line_segment([p(0.14, 0.3), p(0.50, 0.3)], acc_stroke);
            painter.line_segment([p(0.50, 0.3), p(0.32, 0.12)], acc_stroke);
        }
        Icon::Function => {
            let badge = Rect::from_center_size(c, Vec2::splat(s * 0.88));
            painter.rect_filled(badge, 3.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 26));
            painter.line(
                vec![p(0.24, -0.68), p(-0.04, -0.68), p(-0.22, 0.68), p(-0.48, 0.68)],
                acc_stroke,
            );
            painter.line_segment([p(-0.44, -0.1), p(0.16, -0.1)], acc_stroke);
            painter.line_segment([p(0.22, 0.12), p(0.6, 0.56)], stroke);
            painter.line_segment([p(0.6, 0.12), p(0.22, 0.56)], stroke);
        }
        Icon::Comment => {
            let b = Rect::from_min_max(p(-0.68, -0.58), p(0.68, 0.28));
            painter.rect_filled(b.shrink(1.0), 1.5, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 52));
            painter.rect_stroke(b, 2.0, acc_stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.25, 0.28), p(-0.42, 0.68)], acc_stroke);
            painter.line_segment([p(-0.42, 0.68), p(0.06, 0.28)], acc_stroke);
            painter.line_segment([p(-0.4, -0.26), p(0.4, -0.26)], thin);
            painter.line_segment([p(-0.4, 0.02), p(0.2, 0.02)], thin);
        }
        Icon::SortAsc => {
            painter.line_segment([p(-0.25, -0.62), p(-0.25, 0.62)], acc_stroke);
            painter.line_segment([p(-0.55, 0.28), p(-0.25, 0.62)], acc_stroke);
            painter.line_segment([p(0.05, 0.28), p(-0.25, 0.62)], acc_stroke);
            painter.line_segment([p(0.24, -0.46), p(0.68, -0.46)], thin);
            painter.line_segment([p(0.24, -0.05), p(0.56, -0.05)], thin);
            painter.line_segment([p(0.24, 0.36), p(0.42, 0.36)], thin);
        }
        Icon::SortDesc => {
            painter.line_segment([p(-0.25, -0.62), p(-0.25, 0.62)], acc_stroke);
            painter.line_segment([p(-0.55, -0.28), p(-0.25, -0.62)], acc_stroke);
            painter.line_segment([p(0.05, -0.28), p(-0.25, -0.62)], acc_stroke);
            painter.line_segment([p(0.24, -0.46), p(0.42, -0.46)], thin);
            painter.line_segment([p(0.24, -0.05), p(0.56, -0.05)], thin);
            painter.line_segment([p(0.24, 0.36), p(0.68, 0.36)], thin);
        }
        Icon::Filter => {
            let funnel = vec![
                p(-0.68, -0.58),
                p(0.68, -0.58),
                p(0.16, 0.08),
                p(0.16, 0.68),
                p(-0.16, 0.52),
                p(-0.16, 0.08),
            ];
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.64, -0.54), p(0.64, -0.54), p(0.14, 0.06), p(-0.14, 0.06)],
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 52),
                Stroke::NONE,
            ));
            let mut outline = funnel;
            outline.push(p(-0.68, -0.58));
            painter.line(outline, acc_stroke);
        }
        Icon::Validate => {
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.line(vec![p(-0.28, 0.04), p(-0.06, 0.28), p(0.32, -0.22)], stroke);
        }
        Icon::Dedupe => {
            painter.line_segment([p(-0.65, -0.42), p(0.65, -0.42)], stroke);
            painter.line_segment([p(-0.65, 0.02), p(0.2, 0.02)], thin);
            painter.line_segment([p(-0.65, 0.44), p(0.65, 0.44)], stroke);
            painter.line_segment([p(0.34, -0.14), p(0.66, 0.18)], thin);
            painter.line_segment([p(0.66, -0.14), p(0.34, 0.18)], thin);
        }
        Icon::Recalc => {
            painter.circle_stroke(c, s * 0.31, stroke);
            painter.line_segment([p(0.34, -0.62), p(0.66, -0.22)], stroke);
            painter.line_segment([p(0.66, -0.22), p(0.24, -0.18)], stroke);
        }
        Icon::XRay => {
            painter.circle_stroke(p(-0.12, -0.12), s * 0.26, stroke);
            painter.line_segment([p(0.25, 0.25), p(0.68, 0.68)], stroke);
            painter.line_segment([p(-0.34, -0.12), p(0.1, -0.12)], thin);
        }
        Icon::Heatmap => {
            for r in 0..3 {
                for cl in 0..3 {
                    let x0 = -0.62 + (cl as f32) * 0.45;
                    let y0 = -0.62 + (r as f32) * 0.45;
                    let cell = Rect::from_min_size(p(x0, y0), Vec2::splat(s * 0.16));
                    let alpha = ((r + cl + 1) * 45).min(255) as u8;
                    let fc = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
                    painter.rect_filled(cell, 1.0, fc);
                }
            }
        }
        Icon::PrDiff => {
            painter.circle_stroke(p(-0.42, -0.45), s * 0.1, thin);
            painter.circle_stroke(p(-0.42, 0.45), s * 0.1, thin);
            painter.circle_stroke(p(0.42, 0.18), s * 0.1, thin);
            painter.line_segment([p(-0.42, -0.25), p(-0.42, 0.25)], stroke);
            painter.line(vec![p(-0.42, -0.18), p(0.42, -0.18), p(0.42, -0.02)], stroke);
        }
        Icon::Accept => {
            painter.line(vec![p(-0.56, 0.04), p(-0.16, 0.46), p(0.58, -0.44)], stroke);
        }
        Icon::Reject => {
            painter.line_segment([p(-0.48, -0.48), p(0.48, 0.48)], stroke);
            painter.line_segment([p(0.48, -0.48), p(-0.48, 0.48)], stroke);
        }
        Icon::Shield => {
            painter.line(
                vec![
                    p(0.0, -0.74),
                    p(0.58, -0.48),
                    p(0.52, 0.16),
                    p(0.0, 0.72),
                    p(-0.52, 0.16),
                    p(-0.58, -0.48),
                    p(0.0, -0.74),
                ],
                stroke,
            );
        }
        Icon::SunMoon => {
            painter.circle_stroke(c, s * 0.26, stroke);
            painter.line_segment([p(0.0, -0.74), p(0.0, -0.56)], thin);
            painter.line_segment([p(0.0, 0.56), p(0.0, 0.74)], thin);
            painter.line_segment([p(-0.74, 0.0), p(-0.56, 0.0)], thin);
            painter.line_segment([p(0.56, 0.0), p(0.74, 0.0)], thin);
        }
        Icon::ZoomIn => {
            painter.circle_stroke(p(-0.12, -0.12), s * 0.25, stroke);
            painter.line_segment([p(0.24, 0.24), p(0.68, 0.68)], stroke);
            painter.line_segment([p(-0.34, -0.12), p(0.1, -0.12)], thin);
            painter.line_segment([p(-0.12, -0.34), p(-0.12, 0.1)], thin);
        }
        Icon::ZoomOut => {
            painter.circle_stroke(p(-0.12, -0.12), s * 0.25, stroke);
            painter.line_segment([p(0.24, 0.24), p(0.68, 0.68)], stroke);
            painter.line_segment([p(-0.34, -0.12), p(0.1, -0.12)], thin);
        }
        Icon::Gridlines => {
            let r = Rect::from_min_max(p(-0.65, -0.65), p(0.65, 0.65));
            painter.rect_stroke(r, 0.5, thin, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.65, -0.22), p(0.65, -0.22)], thin);
            painter.line_segment([p(-0.65, 0.22), p(0.65, 0.22)], thin);
            painter.line_segment([p(-0.22, -0.65), p(-0.22, 0.65)], thin);
            painter.line_segment([p(0.22, -0.65), p(0.22, 0.65)], thin);
        }
        Icon::Headers => {
            let r = Rect::from_min_max(p(-0.65, -0.65), p(0.65, 0.65));
            painter.rect_stroke(r, 0.5, thin, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(-0.65, -0.65), p(0.65, -0.26)), 0.0, color);
            painter.rect_filled(Rect::from_min_max(p(-0.65, -0.65), p(-0.26, 0.65)), 0.0, color);
        }
        Icon::Freeze => {
            let r = Rect::from_min_max(p(-0.65, -0.65), p(0.65, 0.65));
            painter.rect_stroke(r, 0.5, thin, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.65, -0.15), p(0.65, -0.15)], stroke);
            painter.line_segment([p(-0.15, -0.65), p(-0.15, 0.65)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(-0.56, 0.0), p(0.56, 0.0)], stroke);
            painter.line_segment([p(0.0, -0.56), p(0.0, 0.56)], stroke);
        }
        Icon::Recent => {
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.line(vec![p(0.0, -0.38), p(0.0, 0.02), p(0.28, 0.22)], stroke);
        }
        Icon::ChevronDown => {
            painter.line(vec![p(-0.42, -0.16), p(0.0, 0.26), p(0.42, -0.16)], thin);
        }
        Icon::Link => {
            // Interlocking two-link chain
            let a = Rect::from_min_max(p(-0.72, -0.28), p(0.08, 0.32));
            let b = Rect::from_min_max(p(-0.08, -0.32), p(0.72, 0.28));
            painter.rect_stroke(a, s * 0.14, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(b, s * 0.14, acc_stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.22, 0.0), p(0.22, 0.0)], acc_stroke);
        }
        Icon::Sparkline => {
            // Compact framed mini trend line with accented peak dot
            let frame = Rect::from_min_max(p(-0.72, -0.52), p(0.72, 0.52));
            painter.rect_stroke(frame, 1.0, thin, egui::StrokeKind::Inside);
            painter.line(
                vec![
                    p(-0.56, 0.28),
                    p(-0.24, -0.06),
                    p(0.04, 0.16),
                    p(0.32, -0.28),
                    p(0.56, -0.08),
                ],
                acc_stroke,
            );
            painter.circle_filled(p(0.32, -0.28), s * 0.08, accent);
        }
        Icon::GoalSeek => {
            // Bullseye target with converging arrow
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.circle_stroke(c, s * 0.18, acc_stroke);
            painter.circle_filled(c, s * 0.07, accent);
            painter.line_segment([p(0.22, -0.22), p(0.72, -0.72)], acc_stroke);
            painter.line_segment([p(0.22, -0.22), p(0.22, -0.46)], acc_stroke);
            painter.line_segment([p(0.22, -0.22), p(0.46, -0.22)], acc_stroke);
        }
        Icon::CursorSelect => {
            // Clean pointer arrow
            let pts = vec![
                p(-0.36, -0.68),
                p(-0.36, 0.52),
                p(-0.08, 0.26),
                p(0.18, 0.68),
                p(0.36, 0.58),
                p(0.1, 0.16),
                p(0.44, 0.16),
                p(-0.36, -0.68),
            ];
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.34, -0.62), p(-0.34, 0.44), p(0.36, 0.14)],
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 64),
                Stroke::NONE,
            ));
            painter.line(pts, stroke);
        }
        Icon::Keyboard => {
            // Compact keyboard frame with keycaps
            let body = Rect::from_min_max(p(-0.74, -0.46), p(0.74, 0.46));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Inside);
            for col in 0..4 {
                let x = -0.52 + col as f32 * 0.3;
                painter.rect_filled(Rect::from_min_size(p(x, -0.26), Vec2::splat(s * 0.09)), 0.5, accent);
                painter.rect_filled(Rect::from_min_size(p(x, -0.02), Vec2::splat(s * 0.09)), 0.5, color);
            }
            painter.line_segment([p(-0.36, 0.24), p(0.36, 0.24)], acc_stroke);
        }
        Icon::Home => {
            let roof = vec![p(-0.72, -0.02), p(0.0, -0.68), p(0.72, -0.02)];
            painter.line(roof, stroke);
            let body = Rect::from_min_max(p(-0.52, -0.02), p(0.52, 0.68));
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Inside);
            let door = Rect::from_min_max(p(-0.16, 0.22), p(0.16, 0.68));
            painter.rect_stroke(door, 0.5, thin, egui::StrokeKind::Inside);
        }
        Icon::Info => {
            painter.circle_stroke(c, s * 0.36, stroke);
            painter.circle_filled(p(0.0, -0.32), s * 0.07, color);
            painter.line_segment([p(0.0, -0.04), p(0.0, 0.40)], stroke);
        }
        Icon::Export => {
            let box_r = Rect::from_min_max(p(-0.64, -0.22), p(0.64, 0.66));
            painter.rect_stroke(box_r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(0.0, 0.28), p(0.0, -0.66)], acc_stroke);
            painter.line_segment([p(-0.30, -0.36), p(0.0, -0.66)], acc_stroke);
            painter.line_segment([p(0.30, -0.36), p(0.0, -0.66)], acc_stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.30, stroke);
            painter.circle_stroke(c, s * 0.13, thin);
            for (dx, dy) in [(0.0, -0.66), (0.0, 0.66), (-0.66, 0.0), (0.66, 0.0)] {
                painter.line_segment([p(dx * 0.68, dy * 0.68), p(dx, dy)], stroke);
            }
        }
        Icon::Print => {
            let top = Rect::from_min_max(p(-0.42, -0.68), p(0.42, -0.22));
            painter.rect_stroke(top, 0.5, thin, egui::StrokeKind::Inside);
            let body = Rect::from_min_max(p(-0.68, -0.22), p(0.68, 0.36));
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Inside);
            let sheet = Rect::from_min_max(p(-0.40, 0.10), p(0.40, 0.68));
            painter.rect_stroke(sheet, 0.5, thin, egui::StrokeKind::Inside);
        }
    }
}
