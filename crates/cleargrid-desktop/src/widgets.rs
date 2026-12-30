#![forbid(unsafe_code)]

//! Unified ribbon widgets (`big_button`, `small_button`, `split_button`, `toggle_button`)
//! and `RibbonOverflow` layout validator guaranteeing no ribbon tab clips or overflows.

use egui::{Align2, FontId, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::icons::{self, Icon};
use crate::theme::Tokens;

pub const BIG_BTN_W: f32 = 50.0;
pub const BIG_BTN_H: f32 = 60.0;
pub const SMALL_BTN_H: f32 = 20.0;
pub const SPLIT_CHEVRON_W: f32 = 14.0;
#[allow(dead_code)]
pub const RIBBON_GAP: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonItemKind {
    Big,
    Small,
    Split,
    Toggle,
    Separator,
}

#[derive(Debug, Clone, Copy)]
pub struct RibbonItemSpec {
    pub command_id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub kind: RibbonItemKind,
    pub width_hint: f32,
}

impl RibbonItemSpec {
    pub const fn big(command_id: &'static str, label: &'static str, icon: Icon) -> Self {
        Self {
            command_id,
            label,
            icon,
            kind: RibbonItemKind::Big,
            width_hint: BIG_BTN_W,
        }
    }

    pub const fn small(command_id: &'static str, label: &'static str, icon: Icon, w: f32) -> Self {
        Self {
            command_id,
            label,
            icon,
            kind: RibbonItemKind::Small,
            width_hint: w,
        }
    }

    pub const fn split(command_id: &'static str, label: &'static str, icon: Icon) -> Self {
        Self {
            command_id,
            label,
            icon,
            kind: RibbonItemKind::Split,
            width_hint: BIG_BTN_W + SPLIT_CHEVRON_W,
        }
    }

    pub const fn toggle(command_id: &'static str, label: &'static str, icon: Icon, w: f32) -> Self {
        Self {
            command_id,
            label,
            icon,
            kind: RibbonItemKind::Toggle,
            width_hint: w,
        }
    }

    pub const fn sep() -> Self {
        Self {
            command_id: "",
            label: "",
            icon: Icon::Plus,
            kind: RibbonItemKind::Separator,
            width_hint: 9.0,
        }
    }
}

/// Deterministic overflow check for one ribbon tab strip.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct RibbonOverflow {
    pub tab: &'static str,
    pub required_width: f32,
    pub available_width: f32,
    pub overflows: bool,
    pub overflow_px: f32,
}

#[allow(dead_code)]
impl RibbonOverflow {
    pub fn check(tab: &'static str, items: &[RibbonItemSpec], available_width: f32) -> Self {
        let mut req = 12.0; // left+right padding
        for (idx, it) in items.iter().enumerate() {
            if idx > 0 {
                req += RIBBON_GAP;
            }
            req += it.width_hint;
        }
        let overflow_px = (req - available_width).max(0.0);
        Self {
            tab,
            required_width: req,
            available_width,
            overflows: overflow_px > 0.0,
            overflow_px,
        }
    }
}

/// Tall icon-over-label ribbon button.
pub fn big_button(ui: &mut Ui, tokens: &Tokens, icon: Icon, label: &str, active: bool) -> Response {
    let size = Vec2::new(BIG_BTN_W, BIG_BTN_H);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if active {
            tokens.bg_active
        } else if resp.hovered() {
            tokens.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4.0, bg);
        let icon_rect = Rect::from_center_size(
            egui::Pos2::new(rect.center().x, rect.top() + 20.0),
            Vec2::splat(22.0),
        );
        icons::draw_semantic(ui.painter(), icon, icon_rect, tokens);
        ui.painter().text(
            egui::Pos2::new(rect.center().x, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.5),
            tokens.text_primary,
        );
    }
    resp
}

/// Compact horizontal icon+label ribbon button.
pub fn small_button(ui: &mut Ui, tokens: &Tokens, icon: Icon, label: &str, width: f32) -> Response {
    toggle_button(ui, tokens, icon, label, width, false)
}

/// Toggleable compact horizontal ribbon button.
pub fn toggle_button(
    ui: &mut Ui,
    tokens: &Tokens,
    icon: Icon,
    label: &str,
    width: f32,
    active: bool,
) -> Response {
    let size = Vec2::new(width.max(28.0), SMALL_BTN_H);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if active {
            tokens.bg_active
        } else if resp.hovered() {
            tokens.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 3.0, bg);
        if label.is_empty() {
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
            icons::draw_semantic(ui.painter(), icon, icon_rect, tokens);
        } else {
            let icon_rect = Rect::from_center_size(
                egui::Pos2::new(rect.left() + 13.0, rect.center().y),
                Vec2::splat(14.0),
            );
            icons::draw_semantic(ui.painter(), icon, icon_rect, tokens);
            ui.painter().text(
                egui::Pos2::new(rect.left() + 25.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.5),
                tokens.text_primary,
            );
        }
    }
    resp
}

/// Split button returning `(primary_clicked, menu_clicked)`.
pub fn split_button(ui: &mut Ui, tokens: &Tokens, icon: Icon, label: &str) -> (Response, Response) {
    let total = Vec2::new(BIG_BTN_W + SPLIT_CHEVRON_W, BIG_BTN_H);
    let (outer, _) = ui.allocate_exact_size(total, Sense::hover());
    let main_rect = Rect::from_min_size(outer.min, Vec2::new(BIG_BTN_W, BIG_BTN_H));
    let drop_rect = Rect::from_min_size(
        egui::Pos2::new(main_rect.right(), outer.top()),
        Vec2::new(SPLIT_CHEVRON_W, BIG_BTN_H),
    );
    let main_resp = ui.interact(main_rect, ui.id().with(("split_main", label)), Sense::click());
    let drop_resp = ui.interact(drop_rect, ui.id().with(("split_drop", label)), Sense::click());

    if ui.is_rect_visible(outer) {
        let main_bg = if main_resp.hovered() {
            tokens.bg_hover
        } else {
            tokens.bg_ribbon
        };
        let drop_bg = if drop_resp.hovered() {
            tokens.bg_hover
        } else {
            tokens.bg_ribbon
        };
        ui.painter().rect_filled(main_rect, 2.0, main_bg);
        ui.painter().rect_filled(drop_rect, 2.0, drop_bg);
        if main_resp.hovered() || drop_resp.hovered() {
            ui.painter()
                .rect_stroke(outer, 2.0, Stroke::new(1.0_f32, tokens.border), egui::StrokeKind::Inside);
        }
        let icon_rect = Rect::from_center_size(
            egui::Pos2::new(main_rect.center().x, main_rect.top() + 22.0),
            Vec2::splat(22.0),
        );
        icons::draw_semantic(ui.painter(), icon, icon_rect, tokens);
        ui.painter().text(
            egui::Pos2::new(main_rect.center().x, main_rect.bottom() - 12.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.5),
            tokens.text_primary,
        );
        let chev = Rect::from_center_size(drop_rect.center(), Vec2::splat(10.0));
        icons::draw(ui.painter(), Icon::ChevronDown, chev, tokens.icon_muted);
    }
    (main_resp, drop_resp)
}

/// Renders a labeled ribbon group cluster with centered bottom micro-label and trailing hairline divider.
pub fn ribbon_group<R>(
    ui: &mut Ui,
    tokens: &Tokens,
    label: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ribbon_group_inner(ui, tokens, label, false, add_contents).0
}

/// Renders a ribbon group with a small bottom-right dialog launcher button (`↘`).
/// Returns `(body_result, launcher_clicked)`.
pub fn ribbon_group_launched<R>(
    ui: &mut Ui,
    tokens: &Tokens,
    label: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    ribbon_group_inner(ui, tokens, label, true, add_contents)
}

fn ribbon_group_inner<R>(
    ui: &mut Ui,
    tokens: &Tokens,
    label: &str,
    show_launcher: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let mut out = None;
    let mut launched = false;
    ui.vertical(|ui| {
        ui.set_min_height(74.0);
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
        let body = ui.horizontal(|ui| {
            ui.set_min_height(60.0);
            out = Some(add_contents(ui));
        });
        let w = body.response.rect.width().max(40.0);
        let (lbl_r, _) = ui.allocate_exact_size(Vec2::new(w, 13.0), Sense::hover());
        let text_cx = if show_launcher { lbl_r.center().x - 5.0 } else { lbl_r.center().x };
        ui.painter().text(
            egui::Pos2::new(text_cx, lbl_r.center().y + 1.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.0),
            tokens.text_secondary,
        );
        if show_launcher {
            let lr = Rect::from_min_size(
                egui::Pos2::new(lbl_r.right() - 12.0, lbl_r.top()),
                Vec2::splat(12.0),
            );
            let lresp = ui.interact(lr, ui.id().with(("dlg_launch", label)), Sense::click());
            if lresp.hovered() {
                ui.painter().rect_filled(lr, 2.0, tokens.bg_hover);
            }
            let c = lr.center();
            let col = if lresp.hovered() { tokens.accent } else { tokens.icon_muted };
            let st = Stroke::new(1.0_f32, col);
            ui.painter().line_segment(
                [egui::Pos2::new(c.x - 3.0, c.y - 3.0), egui::Pos2::new(c.x + 2.5, c.y + 2.5)],
                st,
            );
            ui.painter().line_segment(
                [egui::Pos2::new(c.x + 2.5, c.y - 1.5), egui::Pos2::new(c.x + 2.5, c.y + 2.5)],
                st,
            );
            ui.painter().line_segment(
                [egui::Pos2::new(c.x - 1.5, c.y + 2.5), egui::Pos2::new(c.x + 2.5, c.y + 2.5)],
                st,
            );
            if lresp.on_hover_text(format!("{label} Settings")).clicked() {
                launched = true;
            }
        }
    });
    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(9.0, 72.0), Sense::hover());
    ui.painter().line_segment(
        [
            egui::Pos2::new(sep_r.center().x, sep_r.top() + 4.0),
            egui::Pos2::new(sep_r.center().x, sep_r.bottom() - 4.0),
        ],
        Stroke::new(1.0_f32, tokens.border),
    );
    (out.expect("group body executed"), launched)
}

/// Compact square text/symbol button for dense ribbon rows (`B`, `I`, `U`, `$`, `%`, `,`, etc.).
/// Flat and borderless at rest; soft highlight only on hover/active.
pub fn mini_btn(ui: &mut Ui, tokens: &Tokens, text: &str, width: f32, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if active {
            tokens.accent
        } else if resp.hovered() {
            tokens.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 3.0, bg);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.5),
            if active { tokens.text_on_accent } else { tokens.text_primary },
        );
    }
    resp
}

/// Compact flat icon-only button for dense ribbon rows (borders, alignment bars).
pub fn mini_icon_btn(ui: &mut Ui, tokens: &Tokens, icon: Icon, width: f32, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if active {
            tokens.bg_active
        } else if resp.hovered() {
            tokens.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 3.0, bg);
        let ir = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
        let col = if active { tokens.accent } else { tokens.icon_primary };
        icons::draw_accented(ui.painter(), icon, ir, col, tokens.accent);
    }
    resp
}

/// Vertical hairline separator between ribbon groups.
#[allow(dead_code)]
pub fn ribbon_separator(ui: &mut Ui, tokens: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, BIG_BTN_H - 8.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                egui::Pos2::new(rect.center().x, rect.top() + 4.0),
                egui::Pos2::new(rect.center().x, rect.bottom() - 4.0),
            ],
            Stroke::new(1.0_f32, tokens.border),
        );
    }
}

/// Default ribbon tab definitions used by both UI rendering and overflow tests.
pub fn ribbon_tabs() -> Vec<(&'static str, &'static [RibbonItemSpec])> {
    const FILE: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("file.new", "New", Icon::NewFile),
        RibbonItemSpec::big("file.open", "Open", Icon::Open),
        RibbonItemSpec::big("file.save", "Save", Icon::Save),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("file.start", "Start", Icon::Recent),
    ];
    const HOME: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("home.paste", "Paste", Icon::Paste),
        RibbonItemSpec::small("home.copy", "Copy", Icon::Copy, 64.0),
        RibbonItemSpec::small("home.cut", "Cut", Icon::Cut, 56.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("home.undo", "Undo", Icon::Undo),
        RibbonItemSpec::big("home.redo", "Redo", Icon::Redo),
        RibbonItemSpec::sep(),
        RibbonItemSpec::toggle("home.bold", "", Icon::Bold, 30.0),
        RibbonItemSpec::toggle("home.italic", "", Icon::Italic, 30.0),
        RibbonItemSpec::toggle("home.underline", "", Icon::Underline, 30.0),
        RibbonItemSpec::big("home.format_cells", "Format", Icon::Palette),
        RibbonItemSpec::sep(),
        RibbonItemSpec::split("home.autosum", "AutoSum", Icon::Sum),
        RibbonItemSpec::big("home.find", "Find", Icon::Search),
        RibbonItemSpec::big("home.clear", "Clear", Icon::Clear),
    ];
    const INSERT: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("insert.pivot", "Pivot", Icon::Pivot),
        RibbonItemSpec::big("insert.table", "Table", Icon::Table),
        RibbonItemSpec::sep(),
        RibbonItemSpec::split("insert.chart", "Chart", Icon::Chart),
        RibbonItemSpec::big("insert.sparkline", "Sparkline", Icon::Sparkline),
        RibbonItemSpec::sep(),
        RibbonItemSpec::small("insert.checkbox", "Checkbox", Icon::Accept, 84.0),
        RibbonItemSpec::small("insert.link", "Link", Icon::Link, 68.0),
        RibbonItemSpec::small("insert.header_footer", "Hdr/Ftr", Icon::Margins, 78.0),
        RibbonItemSpec::small("insert.symbol", "Symbol", Icon::Sum, 74.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("insert.function", "Function", Icon::Function),
        RibbonItemSpec::big("insert.comment", "Comment", Icon::Comment),
    ];
    const PAGE_LAYOUT: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("page.orientation", "Orient", Icon::Orientation),
        RibbonItemSpec::big("page.size", "Size", Icon::PageSize),
        RibbonItemSpec::big("page.margins", "Margins", Icon::Margins),
        RibbonItemSpec::sep(),
        RibbonItemSpec::small("page.print_area", "Print Area", Icon::Borders, 86.0),
        RibbonItemSpec::small("page.scale", "Scale", Icon::ZoomIn, 68.0),
        RibbonItemSpec::big("page.setup", "Preview", Icon::PageSize),
        RibbonItemSpec::sep(),
        RibbonItemSpec::toggle("page.print_grid", "Grid", Icon::Gridlines, 64.0),
        RibbonItemSpec::toggle("page.print_headers", "Headers", Icon::Headers, 82.0),
    ];
    const FORMULAS: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("formulas.insert_fn", "Insert fx", Icon::Function),
        RibbonItemSpec::big("home.autosum", "AutoSum", Icon::Sum),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("formulas.name_manager", "Names", Icon::Table),
        RibbonItemSpec::sep(),
        RibbonItemSpec::small("formulas.trace_precedents", "Precedents", Icon::SortDesc, 88.0),
        RibbonItemSpec::small("formulas.trace_dependents", "Dependents", Icon::SortAsc, 88.0),
        RibbonItemSpec::small("formulas.trace_clear", "Clear", Icon::Clear, 64.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("formulas.xray", "X-Ray", Icon::XRay),
        RibbonItemSpec::big("formulas.heatmap", "Heatmap", Icon::Heatmap),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("formulas.recalc", "Recalc", Icon::Recalc),
        RibbonItemSpec::toggle("formulas.show", "Show fx", Icon::Function, 74.0),
    ];
    const DATA: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("data.from_csv", "From CSV", Icon::Open),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("data.sort_asc", "Sort A-Z", Icon::SortAsc),
        RibbonItemSpec::big("data.sort_desc", "Sort Z-A", Icon::SortDesc),
        RibbonItemSpec::toggle("data.filter", "Filter", Icon::Filter, 66.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::small("data.text_to_cols", "Text→Cols", Icon::Merge, 86.0),
        RibbonItemSpec::small("data.dedupe", "Dedupe", Icon::Dedupe, 76.0),
        RibbonItemSpec::big("data.validation", "Validate", Icon::Validate),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("data.goal_seek", "Goal Seek", Icon::GoalSeek),
        RibbonItemSpec::sep(),
        RibbonItemSpec::small("data.group", "Group", Icon::RowInsert, 70.0),
        RibbonItemSpec::small("data.subtotal", "Subtotal", Icon::Sum, 74.0),
    ];
    const REVIEW: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("insert.comment", "Comment", Icon::Comment),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("review.pr_diff", "PR Diff", Icon::PrDiff),
        RibbonItemSpec::small("review.accept", "Accept", Icon::Accept, 76.0),
        RibbonItemSpec::small("review.reject", "Reject", Icon::Reject, 74.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::big("review.risk", "Risk", Icon::Shield),
        RibbonItemSpec::toggle("review.protect", "Protect", Icon::Shield, 78.0),
    ];
    const VIEW: &[RibbonItemSpec] = &[
        RibbonItemSpec::small("view.mode_normal", "Normal", Icon::Table, 74.0),
        RibbonItemSpec::small("view.mode_break", "Break", Icon::PageSize, 70.0),
        RibbonItemSpec::small("view.mode_layout", "Layout", Icon::Margins, 72.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::toggle("view.gridlines", "Grid", Icon::Gridlines, 62.0),
        RibbonItemSpec::toggle("view.headers", "Heads", Icon::Headers, 68.0),
        RibbonItemSpec::toggle("view.formula_bar", "fx Bar", Icon::Function, 68.0),
        RibbonItemSpec::toggle("view.ruler", "Ruler", Icon::AlignTop, 64.0),
        RibbonItemSpec::sep(),
        RibbonItemSpec::toggle("view.freeze", "Freeze", Icon::Freeze, 70.0),
        RibbonItemSpec::big("view.theme_toggle", "Theme", Icon::SunMoon),
        RibbonItemSpec::small("view.zoom_in", "Zoom +", Icon::ZoomIn, 72.0),
        RibbonItemSpec::small("view.zoom_out", "Zoom -", Icon::ZoomOut, 72.0),
    ];
    const DRAW: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("draw.select", "Select", Icon::CursorSelect),
        RibbonItemSpec::big("draw.pen", "Pen", Icon::Painter),
        RibbonItemSpec::big("draw.eraser", "Clear Ink", Icon::Clear),
    ];
    const AUTOMATE: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("automate.record", "Record", Icon::Recalc),
        RibbonItemSpec::big("automate.run_script", "Run Audit", Icon::Shield),
        RibbonItemSpec::big("automate.open_console", "Commands", Icon::Search),
    ];
    const HELP: &[RibbonItemSpec] = &[
        RibbonItemSpec::big("help.shortcuts", "Shortcuts", Icon::Keyboard),
        RibbonItemSpec::big("help.parity", "Parity", Icon::Table),
        RibbonItemSpec::big("help.about", "About", Icon::Shield),
    ];
    vec![
        ("File", FILE),
        ("Home", HOME),
        ("Insert", INSERT),
        ("Page Layout", PAGE_LAYOUT),
        ("Formulas", FORMULAS),
        ("Data", DATA),
        ("Review", REVIEW),
        ("View", VIEW),
        ("Draw", DRAW),
        ("Automate", AUTOMATE),
        ("Help", HELP),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_ribbon_tab_overflows_min_desktop_width() {
        // Minimum supported desktop viewport width: 960 logical px.
        let min_width = 960.0;
        for (tab, items) in ribbon_tabs() {
            let check = RibbonOverflow::check(tab, items, min_width);
            assert!(
                !check.overflows,
                "ribbon tab '{tab}' overflows {min_width}px: required {:.1}px (+{:.1}px)",
                check.required_width,
                check.overflow_px
            );
        }
    }
}
