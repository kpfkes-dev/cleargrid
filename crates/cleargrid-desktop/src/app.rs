#![forbid(unsafe_code)]

//! Main `egui`/`eframe` application shell for ClearGrid v1.1 (Step 1):
//! - Start Screen (`New / Open / Recent`)
//! - Main Window Shell (Menu bar, Ribbon with tabs, Formula bar, Virtualized grid,
//!   Sheet tabs with `+`, Status bar with stats and zoom, X-Ray / PR-diff drawer)
//! - Unified command dispatcher (`agent_bridge::dispatch_command`)
//! - Built-in `--snapshot <out.png>` and `--control <port>` agent vision loop

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Instant;

use agent_bridge::{dispatch_command, CommandHandler, DispatchResult};
use egui::{
    Align2, CentralPanel, Color32, Context, FontId, Frame, Key, Margin, Pos2, Rect, Sense, Stroke,
    TopBottomPanel, Vec2, ViewportCommand,
};
use engine_core::col_index_to_label;
use ui_grid::{AxisLayout, Selection, MAX_COLS, MAX_ROWS};

use crate::app_model::{
    BorderPreset, CellStyle, CondPreset, DesktopModel, HAlign, NumberFmt, PanelKind, PasteMode,
    VAlign,
};
use crate::control::{ControlRequest, ControlServer};
use crate::dialogs::{
    show_chart_builder_dialog, show_command_palette, show_comment_dialog, show_cond_fmt_dialog,
    show_find_dialog, show_format_dialog, show_goal_seek_dialog, show_help_dialog,
    show_insert_fn_dialog, show_link_dialog, show_name_manager_dialog, show_pivot_pane,
    show_print_preview_dialog, show_settings_dialog, show_symbol_dialog,
    show_text_to_cols_dialog, show_validation_dialog, ChartBuilderDialogState,
    CommandPaletteState, CommentDialogState, CondFmtDialogState, FindDialogState,
    FormatDialogState, GoalSeekDialogState, HelpDialogState, InsertFnDialogState,
    LinkDialogState, NameManagerState, PivotPaneState, PrintPreviewDialogState,
    SettingsDialogState, SymbolDialogState, TextToColsDialogState, ValidationDialogState,
};
use crate::icons::{self, Icon};
use crate::snapshot::save_color_image_png;
use crate::theme::{ThemeMode, Tokens};
use crate::widgets::{self, RibbonItemKind, RibbonItemSpec};

const DEFAULT_ROW_H: u32 = 20;
const DEFAULT_COL_W: u32 = 74;
const ROW_HEADER_W: f32 = 36.0;
const COL_HEADER_H: f32 = 20.0;

fn install_native_ui_font(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let bold_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ];
    let italic_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeuii.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
    ];
    let bold_italic_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeuiz.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-BoldItalic.ttf",
    ];

    let mut load_into = |name: &str, candidates: &[&str]| -> bool {
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(name.to_owned(), egui::FontData::from_owned(bytes).into());
                return true;
            }
        }
        false
    };

    let has_reg = load_into("native_ui", regular_candidates);
    let has_bold = load_into("native_ui_bold", bold_candidates);
    let has_italic = load_into("native_ui_italic", italic_candidates);
    let has_bi = load_into("native_ui_bi", bold_italic_candidates);

    if has_reg {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "native_ui".to_owned());
    }
    let fallback = if has_reg { "native_ui" } else { "Ubuntu-Light" };
    let bold_primary = if has_bold { "native_ui_bold" } else { fallback };
    let italic_primary = if has_italic { "native_ui_italic" } else { fallback };
    let bi_primary = if has_bi {
        "native_ui_bi"
    } else if has_bold {
        "native_ui_bold"
    } else {
        fallback
    };
    fonts.families.insert(
        egui::FontFamily::Name("ui_bold".into()),
        vec![bold_primary.to_owned(), fallback.to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("ui_italic".into()),
        vec![italic_primary.to_owned(), fallback.to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("ui_bold_italic".into()),
        vec![bi_primary.to_owned(), fallback.to_owned()],
    );
    ctx.set_fonts(fonts);
}

fn cell_font_id(size: f32, bold: bool, italic: bool) -> FontId {
    let family = match (bold, italic) {
        (true, true) => egui::FontFamily::Name("ui_bold_italic".into()),
        (true, false) => egui::FontFamily::Name("ui_bold".into()),
        (false, true) => egui::FontFamily::Name("ui_italic".into()),
        (false, false) => egui::FontFamily::Proportional,
    };
    FontId::new(size, family)
}

fn cell_font_id_with_family(size: f32, bold: bool, italic: bool, fam: u8) -> FontId {
    match fam {
        2 => FontId::new(size, egui::FontFamily::Monospace),
        _ => cell_font_id(size, bold, italic),
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Grid,
    Backstage,
}

pub struct AppOptions {
    pub initial_screen: Screen,
    pub initial_theme: ThemeMode,
    pub initial_file: Option<PathBuf>,
    pub snapshot_path: Option<PathBuf>,
    pub control_port: Option<u16>,
    pub bench_frames: Option<u32>,
    pub initial_tab: usize,
    pub initial_dialog: Option<String>,
}

pub struct ClearGridApp {
    pub screen: Screen,
    pub theme_mode: ThemeMode,
    pub tokens: Tokens,
    pub model: DesktopModel,
    active_ribbon_tab: usize,
    rows: AxisLayout,
    cols: AxisLayout,
    scroll_x: f32,
    scroll_y: f32,
    zoom: f32,
    show_gridlines: bool,
    show_headers: bool,
    show_formula_bar: bool,
    show_ruler: bool,
    show_formulas: bool,
    freeze_panes: bool,
    print_grid: bool,
    print_headers: bool,
    landscape: bool,
    filter_active: bool,
    protected: bool,
    autosave: bool,
    view_mode: u8,
    draw_mode: u8, // 0=Select, 1=Pen
    recording_macro: bool,
    replaying_macro: bool,
    format_painter_style: Option<CellStyle>,
    selection: Selection,
    pub editor: Option<EditState>,
    last_grid_rect: Rect,
    last_click_cell: Option<(u32, u32)>,
    // Dialogs & overlays
    format_dialog: FormatDialogState,
    find_dialog: FindDialogState,
    cond_dialog: CondFmtDialogState,
    validation_dialog: ValidationDialogState,
    palette: CommandPaletteState,
    settings_dialog: SettingsDialogState,
    insert_fn_dialog: InsertFnDialogState,
    name_mgr_dialog: NameManagerState,
    goal_seek_dialog: GoalSeekDialogState,
    text_cols_dialog: TextToColsDialogState,
    chart_dialog: ChartBuilderDialogState,
    pivot_pane: PivotPaneState,
    print_dialog: PrintPreviewDialogState,
    comment_dialog: CommentDialogState,
    help_dialog: HelpDialogState,
    link_dialog: LinkDialogState,
    symbol_dialog: SymbolDialogState,
    filter_menu_col: Option<(u32, Pos2)>,
    start_tab: usize,
    start_search: String,
    backstage_section: usize,
    context_menu_pos: Option<Pos2>,
    // Home ribbon popovers
    fill_palette_open: Option<Pos2>,
    fg_palette_open: Option<Pos2>,
    paste_menu_open: Option<Pos2>,
    autosum_menu_open: Option<Pos2>,
    last_fill_rgb: [u8; 3],
    last_fg_rgb: [u8; 3],
    // Sheet rename
    renaming_sheet: Option<usize>,
    rename_buf: String,
    // Drag interactions
    resizing_col: Option<(u32, f32, u32)>,
    resizing_row: Option<(u32, f32, u32)>,
    scrolling_v: Option<(f32, f32)>, // (pointer_y, initial_scroll_y)
    scrolling_h: Option<(f32, f32)>, // (pointer_x, initial_scroll_x)
    fill_dragging: bool,
    fill_target: Option<(u32, u32)>,
    selecting_drag: bool,
    select_anchor: Option<(u32, u32)>,
    // Vision / automation
    snapshot_path: Option<PathBuf>,
    snapshot_warmup: u32,
    snapshot_requested: bool,
    pending_screenshot_reply: Option<(PathBuf, Sender<String>)>,
    control: Option<ControlServer>,
    // Benchmark
    bench_frames: Option<u32>,
    bench_done: u32,
    bench_start: Option<Instant>,
}

impl ClearGridApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: AppOptions) -> Self {
        let mut model = DesktopModel::new();
        let mut screen = opts.initial_screen;
        if let Some(path) = opts.initial_file {
            if let Err(e) = model.open_file(&path) {
                model.status_msg = format!("Open error: {e}");
            } else {
                screen = Screen::Grid;
            }
        }
        let tokens = Tokens::for_mode(opts.initial_theme);
        tokens.apply(&cc.egui_ctx);
        install_native_ui_font(&cc.egui_ctx);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        style.animation_time = 0.0;
        style.visuals.widgets.noninteractive.corner_radius = 2.0.into();
        cc.egui_ctx.set_style(style);

        let control = opts.control_port.and_then(|port| match ControlServer::start(port) {
            Ok(srv) => {
                eprintln!("[control] listening on 127.0.0.1:{port}");
                Some(srv)
            }
            Err(e) => {
                eprintln!("[control] failed: {e}");
                None
            }
        });

        let initial_dialog = opts.initial_dialog.clone();
        let mut app = Self {
            screen,
            theme_mode: opts.initial_theme,
            tokens,
            model,
            active_ribbon_tab: opts.initial_tab.min(10),
            rows: AxisLayout::new(MAX_ROWS, DEFAULT_ROW_H),
            cols: AxisLayout::new(MAX_COLS, DEFAULT_COL_W),
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
            show_gridlines: true,
            show_headers: true,
            show_formula_bar: true,
            show_ruler: false,
            show_formulas: false,
            freeze_panes: false,
            print_grid: false,
            print_headers: false,
            landscape: false,
            filter_active: false,
            protected: false,
            autosave: false,
            view_mode: 0,
            draw_mode: 0,
            recording_macro: false,
            replaying_macro: false,
            format_painter_style: None,
            selection: Selection::range(1, 1, 1, 1),
            editor: None,
            last_grid_rect: Rect::NOTHING,
            last_click_cell: None,
            format_dialog: FormatDialogState::default(),
            find_dialog: FindDialogState::default(),
            cond_dialog: CondFmtDialogState::default(),
            validation_dialog: ValidationDialogState::default(),
            palette: CommandPaletteState::default(),
            settings_dialog: SettingsDialogState::default(),
            insert_fn_dialog: InsertFnDialogState::default(),
            name_mgr_dialog: NameManagerState::default(),
            goal_seek_dialog: GoalSeekDialogState::default(),
            text_cols_dialog: TextToColsDialogState::default(),
            chart_dialog: ChartBuilderDialogState::default(),
            pivot_pane: PivotPaneState::default(),
            print_dialog: PrintPreviewDialogState::default(),
            comment_dialog: CommentDialogState::default(),
            help_dialog: HelpDialogState::default(),
            link_dialog: LinkDialogState::default(),
            symbol_dialog: SymbolDialogState::default(),
            filter_menu_col: None,
            start_tab: 0,
            start_search: String::new(),
            backstage_section: 0,
            context_menu_pos: None,
            fill_palette_open: None,
            fg_palette_open: None,
            paste_menu_open: None,
            autosum_menu_open: None,
            last_fill_rgb: [0xFF, 0xF3, 0xBF],
            last_fg_rgb: [0xB3, 0x26, 0x1E],
            renaming_sheet: None,
            rename_buf: String::new(),
            resizing_col: None,
            resizing_row: None,
            scrolling_v: None,
            scrolling_h: None,
            fill_dragging: false,
            fill_target: None,
            selecting_drag: false,
            select_anchor: None,
            snapshot_path: opts.snapshot_path,
            snapshot_warmup: 0,
            snapshot_requested: false,
            pending_screenshot_reply: None,
            control,
            bench_frames: opts.bench_frames,
            bench_done: 0,
            bench_start: None,
        };
        if let Some(d) = initial_dialog.as_deref() {
            match d {
                "format" => {
                    app.format_dialog.draft = app.model.style_of(1, 1);
                    app.format_dialog.open = true;
                }
                "find" => {
                    app.find_dialog.open = true;
                    app.find_dialog.replace_mode = false;
                    app.find_dialog.query = "Clear".to_owned();
                }
                "replace" => {
                    app.find_dialog.open = true;
                    app.find_dialog.replace_mode = true;
                    app.find_dialog.query = "Clear".to_owned();
                }
                "xray" => {
                    app.selection = Selection::range(4, 2, 4, 2);
                    app.sync_formula_bar();
                    app.model.toggle_xray(4, 2);
                }
                "prdiff" => app.model.toggle_pr_diff(),
                "risk" => app.model.toggle_risk_panel(),
                "context" => app.context_menu_pos = Some(Pos2::new(220.0, 260.0)),
                "condfmt" => app.cond_dialog.open = true,
                "validation" => app.validation_dialog.open = true,
                "palette" => app.palette.open = true,
                "settings" => {
                    app.settings_dialog.app = app.model.app_settings.clone();
                    app.settings_dialog.wb = app.model.wb_settings.clone();
                    app.settings_dialog.allow_plugins = app.model.allow_plugins;
                    app.settings_dialog.allow_vba = app.model.allow_vba;
                    app.settings_dialog.spell_check = app.model.spell_check;
                    app.settings_dialog.a11y_hints = app.model.a11y_hints;
                    app.settings_dialog.open = true;
                }
                "fn" => app.insert_fn_dialog.open = true,
                "names" => app.name_mgr_dialog.open = true,
                "goalseek" => app.goal_seek_dialog.open = true,
                "textcols" => app.text_cols_dialog.open = true,
                "chart" => {
                    app.selection = Selection::range(2, 2, 4, 2);
                    app.chart_dialog.open = true;
                }
                "pivot" => {
                    app.pivot_pane.auto_pick_value_col(&app.model);
                    app.pivot_pane.open = true;
                }
                "link" => {
                    app.link_dialog.display_text = "ClearGrid Docs".to_owned();
                    app.link_dialog.url = "https://cleargrid.dev".to_owned();
                    app.link_dialog.open = true;
                }
                "symbol" => app.symbol_dialog.open = true,
                "filter" => {
                    app.filter_active = true;
                    app.filter_menu_col = Some((1, Pos2::new(112.0, 186.0)));
                }
                "freeze" => {
                    app.freeze_panes = true;
                    app.scroll_y = 40.0;
                    app.scroll_x = 74.0;
                }
                "trace" => {
                    app.model.set_cell_raw(4, 2, "=SUM(B2:B3)");
                    app.model.compute_trace_precedents(4, 2);
                }
                "backstage" => {
                    app.backstage_section = 0;
                    app.screen = Screen::Backstage;
                }
                "print" => app.print_dialog.open = true,
                "comment" => {
                    app.comment_dialog.text = "Verify Q4 total".to_owned();
                    app.comment_dialog.open = true;
                }
                "help" => {
                    app.help_dialog.mode = 0;
                    app.help_dialog.open = true;
                }
                _ => {}
            }
        }
        app
    }

    fn has_blocking_overlay(&self) -> bool {
        self.screen != Screen::Grid
            || self.format_dialog.open
            || self.find_dialog.open
            || self.cond_dialog.open
            || self.validation_dialog.open
            || self.palette.open
            || self.settings_dialog.open
            || self.insert_fn_dialog.open
            || self.name_mgr_dialog.open
            || self.goal_seek_dialog.open
            || self.text_cols_dialog.open
            || self.chart_dialog.open
            || self.pivot_pane.open
            || self.print_dialog.open
            || self.comment_dialog.open
            || self.help_dialog.open
            || self.link_dialog.open
            || self.symbol_dialog.open
            || self.filter_menu_col.is_some()
            || self.context_menu_pos.is_some()
            || self.fill_palette_open.is_some()
            || self.fg_palette_open.is_some()
            || self.paste_menu_open.is_some()
            || self.autosum_menu_open.is_some()
            || self.renaming_sheet.is_some()
    }

    fn clear_editor_focus(ctx: Option<&Context>) {
        if let Some(ctx) = ctx {
            let inline_id = egui::Id::new("inline_cell_editor_input");
            let bar_id = egui::Id::new("formula_bar_editor");
            ctx.memory_mut(|m| {
                if let Some(focused) = m.focused() {
                    if focused == inline_id || focused == bar_id {
                        m.surrender_focus(focused);
                    }
                }
            });
        }
    }

    /// Starts editing `cell`. If editing a different cell, commits it first.
    /// When `initial_text` is `Some(s)`, starts in enter mode with `s` while keeping
    /// the cell's previous raw text in `original` (so Escape restores cleanly).
    pub fn begin_edit(
        &mut self,
        ctx: Option<&Context>,
        cell: (u32, u32),
        initial_text: Option<String>,
        from_formula_bar: bool,
        enter_mode: bool,
    ) -> bool {
        if self.protected {
            self.model.status_msg = "Sheet is protected — unprotect in Review".to_owned();
            return false;
        }
        if let Some(ref cur) = self.editor {
            if cur.cell != cell {
                self.commit_edit(ctx, 0, 0);
            } else if cur.from_formula_bar == from_formula_bar && initial_text.is_none() {
                return true;
            }
        }
        let original = self.model.raw_of(cell.0, cell.1).to_owned();
        let seeded_this_frame = initial_text.is_some() && enter_mode;
        let text = initial_text.unwrap_or_else(|| original.clone());
        self.selection = Selection::range(cell.0, cell.1, cell.0, cell.1);
        if !seeded_this_frame {
            if let Some(ctx) = ctx {
                let target_id = if from_formula_bar {
                    egui::Id::new("formula_bar_editor")
                } else {
                    egui::Id::new("inline_cell_editor_input")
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
        self.editor = Some(EditState {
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

    /// Commits the active edit (only recording an Undo step when `text != original`),
    /// closes the editor, and optionally moves the active selection by `(dr, dc)`.
    pub fn commit_edit(&mut self, ctx: Option<&Context>, dr: i64, dc: i64) -> bool {
        let Some(ed) = self.editor.take() else {
            return false;
        };
        Self::clear_editor_focus(ctx);
        if ed.text != ed.original {
            self.model.set_cell_raw(ed.cell.0, ed.cell.1, &ed.text);
        }
        if dr != 0 || dc != 0 {
            let nr = (ed.cell.0 as i64 + dr).clamp(1, MAX_ROWS as i64) as u32;
            let nc = (ed.cell.1 as i64 + dc).clamp(1, MAX_COLS as i64) as u32;
            self.selection = Selection::range(nr, nc, nr, nc);
        }
        true
    }

    /// Cancels the active edit without modifying workbook cells or Undo history.
    pub fn cancel_edit(&mut self, ctx: Option<&Context>) -> bool {
        let had = self.editor.take().is_some();
        if had {
            Self::clear_editor_focus(ctx);
        }
        had
    }

    fn sync_formula_bar(&mut self) {
        self.cancel_edit(None);
    }

    fn cell_screen_rect(&self, row: u32, col: u32) -> Rect {
        let rect = self.last_grid_rect;
        if rect == Rect::NOTHING {
            return Rect::NOTHING;
        }
        let rh_w = if self.show_headers { ROW_HEADER_W } else { 0.0 };
        let ch_h = if self.show_headers { COL_HEADER_H } else { 0.0 };
        let z = self.zoom.clamp(0.5, 2.0);
        let grid_origin = Pos2::new(rect.left() + rh_w, rect.top() + ch_h);
        let x = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
        let y = grid_origin.y + (self.rows.offset_of(row) as f32 - self.scroll_y) * z;
        let w = self.cols.size_of(col) as f32 * z;
        let h = self.rows.size_of(row) as f32 * z;
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    fn is_cell_hidden_by_freeze(&self, row: u32, col: u32, grid_origin: Pos2, sel_rect: Rect) -> bool {
        if !self.freeze_panes {
            return false;
        }
        let z = self.zoom.clamp(0.5, 2.0);
        let fy = grid_origin.y + self.rows.size_of(1) as f32 * z;
        let fx = grid_origin.x + self.cols.size_of(1) as f32 * z;
        (row > 1 && sel_rect.top() < fy - 0.5) || (col > 1 && sel_rect.left() < fx - 0.5)
    }

    fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.tokens = Tokens::for_mode(mode);
        self.tokens.apply(ctx);
    }

    fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Spreadsheets", &["xlsx", "xltx", "cgrid"])
            .pick_file()
        {
            match self.model.open_file(&path) {
                Ok(()) => {
                    self.screen = Screen::Grid;
                    self.sync_formula_bar();
                }
                Err(e) => {
                    self.model.status_msg = format!("Open error: {e}");
                }
            }
        }
    }

    fn save_file_dialog(&mut self) {
        let default_name = self
            .model
            .active_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("workbook.cgrid");
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ClearGrid / Excel", &["xlsx", "cgrid"])
            .set_file_name(default_name)
            .save_file()
        {
            if let Err(e) = self.model.save_file(&path) {
                self.model.status_msg = format!("Save error: {e}");
            }
        }
    }

    fn run_command(&mut self, ctx: &Context, id: &str, arg: &str) -> DispatchResult {
        if self.editor.is_some() && id != "view.theme_toggle" && !id.starts_with("view.zoom") {
            self.commit_edit(Some(ctx), 0, 0);
        }
        if self.recording_macro && !self.replaying_macro && !id.starts_with("automate.") {
            self.model.recorded_actions.push((id.to_owned(), arg.to_owned()));
        }
        if id == "view.theme_toggle" {
            self.set_theme(ctx, self.theme_mode.toggle());
            return DispatchResult::Ok(format!("theme={}", self.theme_mode.as_str()));
        }
        let res = dispatch_command(self, id, arg);
        if let DispatchResult::Ok(ref msg) = res {
            self.model.status_msg = msg.clone();
        }
        res
    }

    fn replay_recorded_actions(&mut self, ctx: &Context) -> usize {
        let actions = self.model.recorded_actions.clone();
        self.replaying_macro = true;
        let mut count = 0usize;
        for (id, arg) in actions {
            let _ = self.run_command(ctx, &id, &arg);
            count += 1;
        }
        self.replaying_macro = false;
        self.model.status_msg = format!("Replayed {count} recorded step(s)");
        count
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (
            ctrl_o,
            ctrl_s,
            ctrl_n,
            ctrl_z,
            ctrl_y,
            ctrl_d,
            ctrl_b,
            ctrl_f,
            ctrl_h,
            ctrl_k,
            ctrl_p,
            ctrl_1,
            f1,
            f2,
            esc,
            f9,
            zoom_in,
            zoom_out,
            zoom_0,
        ) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(Key::O),
                i.modifiers.command && i.key_pressed(Key::S),
                i.modifiers.command && i.key_pressed(Key::N),
                i.modifiers.command && i.key_pressed(Key::Z),
                i.modifiers.command && i.key_pressed(Key::Y),
                i.modifiers.command && i.key_pressed(Key::D),
                i.modifiers.command && i.key_pressed(Key::B),
                i.modifiers.command && i.key_pressed(Key::F),
                i.modifiers.command && i.key_pressed(Key::H),
                i.modifiers.command && i.key_pressed(Key::K),
                i.modifiers.command && i.key_pressed(Key::P),
                i.modifiers.command && i.key_pressed(Key::Num1),
                i.key_pressed(Key::F1),
                i.key_pressed(Key::F2),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::F9),
                i.modifiers.command && i.key_pressed(Key::Equals),
                i.modifiers.command && i.key_pressed(Key::Minus),
                i.modifiers.command && i.key_pressed(Key::Num0),
            )
        });
        if ctrl_n {
            let _ = self.run_command(ctx, "file.new", "");
        } else if ctrl_o {
            let _ = self.run_command(ctx, "file.open", "");
        } else if ctrl_s {
            let _ = self.run_command(ctx, "file.save", "");
        } else if ctrl_z {
            let _ = self.run_command(ctx, "home.undo", "");
        } else if ctrl_y {
            let _ = self.run_command(ctx, "home.redo", "");
        } else if ctrl_d {
            let _ = self.run_command(ctx, "formulas.xray", "");
        } else if ctrl_b {
            let _ = self.run_command(ctx, "review.pr_diff", "");
        } else if ctrl_f {
            let _ = self.run_command(ctx, "home.find", "");
        } else if ctrl_h {
            let _ = self.run_command(ctx, "home.replace", "");
        } else if ctrl_k {
            let _ = self.run_command(ctx, "file.search", "");
        } else if ctrl_p {
            let _ = self.run_command(ctx, "page.setup", "");
        } else if ctrl_1 {
            let _ = self.run_command(ctx, "home.format_cells", "");
        } else if f1 {
            let _ = self.run_command(ctx, "help.shortcuts", "");
        } else if f2 && self.screen == Screen::Grid && !self.has_blocking_overlay() {
            if self.editor.is_none() {
                let rc = (self.selection.active_row, self.selection.active_col);
                self.begin_edit(Some(ctx), rc, None, false, false);
            } else if let Some(ed) = self.editor.as_mut() {
                ed.enter_mode = false;
            }
        } else if f9 {
            let _ = self.run_command(ctx, "formulas.recalc", "");
        } else if zoom_in {
            let _ = self.run_command(ctx, "view.zoom_in", "");
        } else if zoom_out {
            let _ = self.run_command(ctx, "view.zoom_out", "");
        } else if zoom_0 {
            let _ = self.run_command(ctx, "view.zoom_reset", "");
        } else if esc {
            // Priority 1: if editing a cell/formula bar without a blocking modal, cancel edit only.
            if self.editor.is_some() && !self.has_blocking_overlay() {
                self.cancel_edit(Some(ctx));
                return;
            }
            self.model.close_panel();
            self.format_dialog.open = false;
            self.find_dialog.open = false;
            self.cond_dialog.open = false;
            self.validation_dialog.open = false;
            self.palette.open = false;
            self.settings_dialog.open = false;
            self.insert_fn_dialog.open = false;
            self.name_mgr_dialog.open = false;
            self.goal_seek_dialog.open = false;
            self.text_cols_dialog.open = false;
            self.chart_dialog.open = false;
            self.print_dialog.open = false;
            self.comment_dialog.open = false;
            self.help_dialog.open = false;
            self.link_dialog.open = false;
            self.symbol_dialog.open = false;
            self.filter_menu_col = None;
            self.fill_palette_open = None;
            self.fg_palette_open = None;
            self.paste_menu_open = None;
            self.autosum_menu_open = None;
            self.cancel_edit(Some(ctx));
            self.format_painter_style = None;
            self.context_menu_pos = None;
            self.renaming_sheet = None;
        }

        // If any blocking overlay opened while an edit is active, commit cleanly before overlay owns input.
        if self.editor.is_some() && self.has_blocking_overlay() {
            self.commit_edit(Some(ctx), 0, 0);
        }

        // While actively editing (in-cell or formula bar), handle Enter/Tab/Shift+Tab centrally once.
        if self.editor.is_some() && self.screen == Screen::Grid && !self.has_blocking_overlay() {
            let (enter_p, tab_p, shift_p) = ctx.input(|i| {
                (
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Tab),
                    i.modifiers.shift,
                )
            });
            if enter_p {
                self.commit_edit(Some(ctx), 1, 0);
                return;
            } else if tab_p {
                self.commit_edit(Some(ctx), 0, if shift_p { -1 } else { 1 });
                return;
            }
            // Do not run grid arrow/clipboard/direct-typing handlers while editing text.
            return;
        }

        if self.screen == Screen::Grid
            && self.editor.is_none()
            && !self.has_blocking_overlay()
            && !ctx.wants_keyboard_input()
        {
            // Direct typing & IME commit (deduplicate if both ImeEvent::Commit and Event::Text arrive)
            let direct_text = ctx.input(|i| {
                let has_shortcut_mod = i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            pressed: true,
                            modifiers: m,
                            ..
                        } if (m.command || m.ctrl) && !m.alt
                    )
                });
                if has_shortcut_mod {
                    return None;
                }
                let mut ime_commit: Option<String> = None;
                let mut plain_text = String::new();
                for ev in &i.events {
                    match ev {
                        egui::Event::Ime(egui::ImeEvent::Commit(s)) if !s.is_empty() => {
                            let clean: String = s.chars().filter(|c| !c.is_control()).collect();
                            if !clean.is_empty() {
                                ime_commit
                                    .get_or_insert_with(String::new)
                                    .push_str(&clean);
                            }
                        }
                        egui::Event::Text(s) if !s.is_empty() => {
                            for ch in s.chars().filter(|c| !c.is_control()) {
                                plain_text.push(ch);
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(ime) = ime_commit {
                    Some(ime)
                } else if !plain_text.is_empty() {
                    Some(plain_text)
                } else {
                    None
                }
            });
            if let Some(seed) = direct_text {
                let rc = (self.selection.active_row, self.selection.active_col);
                self.begin_edit(Some(ctx), rc, Some(seed), false, true);
                return;
            }

            // TSV Copy / Cut / Paste via egui clipboard events
            let (copy_ev, cut_ev, paste_text) = ctx.input(|i| {
                let mut copy = false;
                let mut cut = false;
                let mut paste = None;
                for ev in &i.events {
                    match ev {
                        egui::Event::Copy => copy = true,
                        egui::Event::Cut => cut = true,
                        egui::Event::Paste(s) => paste = Some(s.clone()),
                        _ => {}
                    }
                }
                (copy, cut, paste)
            });
            if copy_ev {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let tsv = self.export_selection_tsv(r0, c0, r1, c1);
                ctx.copy_text(tsv.clone());
                self.model.clipboard = tsv;
                self.model.status_msg = "Copied selection (TSV)".to_owned();
            } else if cut_ev {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let tsv = self.export_selection_tsv(r0, c0, r1, c1);
                ctx.copy_text(tsv.clone());
                self.model.clipboard = tsv;
                for rr in r0..=r1 {
                    for cc in c0..=c1 {
                        self.model.set_cell_raw(rr, cc, "");
                    }
                }
                self.sync_formula_bar();
                self.model.status_msg = "Cut selection (TSV)".to_owned();
            } else if let Some(tsv) = paste_text {
                self.import_tsv_at(self.selection.active_row, self.selection.active_col, &tsv);
                self.sync_formula_bar();
                self.model.status_msg = "Pasted TSV".to_owned();
            }

            let (up, dn, lt, rt, shift) = ctx.input(|i| {
                (
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                    i.modifiers.shift,
                )
            });
            let (mut r, mut c) = if shift {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let end_r = if self.selection.active_row == r0 { r1 } else { r0 };
                let end_c = if self.selection.active_col == c0 { c1 } else { c0 };
                (end_r, end_c)
            } else {
                (self.selection.active_row, self.selection.active_col)
            };
            let mut moved = false;
            if up {
                r = r.saturating_sub(1).max(1);
                moved = true;
            }
            if dn {
                r = (r + 1).min(MAX_ROWS);
                moved = true;
            }
            if lt {
                c = c.saturating_sub(1).max(1);
                moved = true;
            }
            if rt {
                c = (c + 1).min(MAX_COLS);
                moved = true;
            }
            if moved {
                if shift {
                    self.selection = Selection::range(
                        self.selection.active_row,
                        self.selection.active_col,
                        r,
                        c,
                    );
                } else {
                    self.selection = Selection::range(r, c, r, c);
                    self.sync_formula_bar();
                }
            }
        }
    }

    fn export_selection_tsv(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
        let mut lines = Vec::new();
        for r in r0..=r1 {
            let mut cols = Vec::new();
            for c in c0..=c1 {
                cols.push(self.model.raw_of(r, c));
            }
            lines.push(cols.join("\t"));
        }
        lines.join("\n")
    }

    fn import_tsv_at(&mut self, start_r: u32, start_c: u32, tsv: &str) {
        for (ri, line) in tsv.lines().enumerate() {
            for (ci, val) in line.split('\t').enumerate() {
                let rr = (start_r + ri as u32).min(MAX_ROWS);
                let cc = (start_c + ci as u32).min(MAX_COLS);
                self.model.set_cell_raw(rr, cc, val);
            }
        }
    }

    fn poll_control(&mut self, ctx: &Context) {
        let mut pending = Vec::new();
        if let Some(ctrl) = self.control.as_ref() {
            while let Ok(env) = ctrl.rx.try_recv() {
                pending.push(env);
            }
        }
        for env in pending {
            match env.req {
                ControlRequest::State => {
                    let addr = format!(
                        "{}{}",
                        col_index_to_label(self.selection.active_col).unwrap_or_default(),
                        self.selection.active_row
                    );
                    let screen = match self.screen {
                        Screen::Start => "start",
                        Screen::Grid => "grid",
                        Screen::Backstage => "backstage",
                    };
                    let msg = format!(
                        "{{\"ok\":true,\"screen\":\"{screen}\",\"theme\":\"{}\",\"zoom\":{:.2},\"active_cell\":\"{addr}\",\"sheet\":\"{}\",\"sheets\":{}}}",
                        self.theme_mode.as_str(),
                        self.zoom,
                        self.model.sheet_name,
                        self.model.sheet_names.len()
                    );
                    let _ = env.reply.send(msg);
                }
                ControlRequest::Exec { command, arg } => {
                    let res = self.run_command(ctx, &command, &arg);
                    let _ = env.reply.send(res.to_json());
                    ctx.request_repaint();
                }
                ControlRequest::Screenshot { path } => {
                    self.pending_screenshot_reply = Some((PathBuf::from(path), env.reply));
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
                    ctx.request_repaint();
                }
                ControlRequest::Click { x, y } => {
                    let pos = Pos2::new(x, y);
                    ctx.input_mut(|i| {
                        i.events.push(egui::Event::PointerMoved(pos));
                        i.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        });
                        i.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    });
                    let _ = env.reply.send("{\"ok\":true}".to_owned());
                    ctx.request_repaint();
                }
                ControlRequest::Key { key, ctrl } => {
                    let k = match key.to_ascii_lowercase().as_str() {
                        "enter" => Some(Key::Enter),
                        "escape" | "esc" => Some(Key::Escape),
                        "up" => Some(Key::ArrowUp),
                        "down" => Some(Key::ArrowDown),
                        "left" => Some(Key::ArrowLeft),
                        "right" => Some(Key::ArrowRight),
                        "z" => Some(Key::Z),
                        "y" => Some(Key::Y),
                        "n" => Some(Key::N),
                        "o" => Some(Key::O),
                        "s" => Some(Key::S),
                        "d" => Some(Key::D),
                        "f9" => Some(Key::F9),
                        _ => None,
                    };
                    if let Some(kk) = k {
                        let mods = if ctrl {
                            egui::Modifiers::COMMAND
                        } else {
                            egui::Modifiers::NONE
                        };
                        ctx.input_mut(|i| {
                            i.events.push(egui::Event::Key {
                                key: kk,
                                physical_key: Some(kk),
                                pressed: true,
                                repeat: false,
                                modifiers: mods,
                            });
                            i.events.push(egui::Event::Key {
                                key: kk,
                                physical_key: Some(kk),
                                pressed: false,
                                repeat: false,
                                modifiers: mods,
                            });
                        });
                        let _ = env.reply.send("{\"ok\":true}".to_owned());
                    } else {
                        let _ = env
                            .reply
                            .send("{\"ok\":false,\"error\":\"UNKNOWN_KEY\"}".to_owned());
                    }
                    ctx.request_repaint();
                }
                ControlRequest::Text { text } => {
                    ctx.input_mut(|i| i.events.push(egui::Event::Text(text)));
                    let _ = env.reply.send("{\"ok\":true}".to_owned());
                    ctx.request_repaint();
                }
            }
        }
    }

    fn process_screenshots(&mut self, ctx: &Context) {
        let images: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
                .collect()
        });
        for img in images {
            if let Some((path, reply)) = self.pending_screenshot_reply.take() {
                match save_color_image_png(&img, &path) {
                    Ok(()) => {
                        let _ = reply.send(format!(
                            "{{\"ok\":true,\"path\":\"{}\",\"w\":{},\"h\":{}}}",
                            path.display().to_string().replace('\\', "/"),
                            img.size[0],
                            img.size[1]
                        ));
                    }
                    Err(e) => {
                        let _ = reply.send(format!("{{\"ok\":false,\"error\":\"{e}\"}}"));
                    }
                }
            } else if let Some(path) = self.snapshot_path.take() {
                match save_color_image_png(&img, &path) {
                    Ok(()) => {
                        println!(
                            "[snapshot] saved {} ({}x{})",
                            path.display(),
                            img.size[0],
                            img.size[1]
                        );
                    }
                    Err(e) => {
                        eprintln!("[snapshot] failed: {e}");
                    }
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }

        if self.snapshot_path.is_some() && !self.snapshot_requested {
            self.snapshot_warmup += 1;
            if self.snapshot_warmup >= 3 {
                self.snapshot_requested = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint();
        }
    }

    fn open_settings_dialog(&mut self) {
        self.settings_dialog.app = self.model.app_settings.clone();
        self.settings_dialog.wb = self.model.wb_settings.clone();
        self.settings_dialog.allow_plugins = self.model.allow_plugins;
        self.settings_dialog.allow_vba = self.model.allow_vba;
        self.settings_dialog.spell_check = self.model.spell_check;
        self.settings_dialog.a11y_hints = self.model.a11y_hints;
        self.settings_dialog.open = true;
    }

    fn apply_settings_from_dialog(&mut self, ctx: &Context) {
        self.model.app_settings = self.settings_dialog.app.clone();
        self.model.wb_settings = self.settings_dialog.wb.clone();
        self.model.allow_plugins = self.settings_dialog.allow_plugins;
        self.model.allow_vba = self.settings_dialog.allow_vba;
        self.model.spell_check = self.settings_dialog.spell_check;
        self.model.a11y_hints = self.settings_dialog.a11y_hints;
        self.autosave = self.model.app_settings.autosave_enabled;
        match self.model.app_settings.theme {
            settings_engine::ThemeMode::Light => self.set_theme(ctx, ThemeMode::Light),
            settings_engine::ThemeMode::Dark => self.set_theme(ctx, ThemeMode::Dark),
            settings_engine::ThemeMode::System => {}
        }
        self.model.status_msg = i18n_locales::ui_text(&self.model.app_settings.locale, "options_saved").to_owned();
    }

    fn draw_start_screen(&mut self, ctx: &Context) {
        let t = self.tokens;
        let loc = i18n_locales::locale_spec(&self.model.app_settings.locale).code;
        let tr = |k: &'static str| i18n_locales::ui_text(loc, k);
        egui::SidePanel::left("start_sidebar")
            .exact_width(214.0)
            .resizable(false)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::new(32.0, 32.0), Sense::hover());
                    ui.painter().rect_filled(mark, 7.0, t.accent);
                    icons::draw(ui.painter(), Icon::Table, mark.shrink(6.0), t.text_on_accent);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("ClearGrid")
                                .size(19.0)
                                .strong()
                                .color(t.text_primary),
                        );
                        ui.label(
                            egui::RichText::new("v1.2  •  Native Rust")
                                .size(10.5)
                                .color(t.text_secondary),
                        );
                    });
                });
                ui.add_space(22.0);

                if widgets::toggle_button(ui, &t, Icon::Recent, tr("start_home"), 180.0, true).clicked() {
                    self.screen = Screen::Start;
                }
                ui.add_space(4.0);
                if widgets::small_button(ui, &t, Icon::NewFile, tr("start_new"), 180.0).clicked() {
                    let _ = self.run_command(ctx, "file.new", "");
                }
                ui.add_space(4.0);
                if widgets::small_button(ui, &t, Icon::Open, tr("start_open"), 180.0).clicked() {
                    let _ = self.run_command(ctx, "file.open", "");
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        egui::RichText::new("ECMA-376 • 505 fn")
                            .size(10.0)
                            .color(t.text_secondary),
                    );
                    ui.add_space(6.0);
                    if widgets::small_button(
                        ui,
                        &t,
                        Icon::SunMoon,
                        match self.theme_mode {
                            ThemeMode::Light => tr("start_theme_dark"),
                            ThemeMode::Dark => tr("start_theme_light"),
                        },
                        180.0,
                    )
                    .clicked()
                    {
                        let _ = self.run_command(ctx, "view.theme_toggle", "");
                    }
                    ui.add_space(4.0);
                    if widgets::small_button(ui, &t, Icon::Palette, tr("start_options"), 180.0).clicked() {
                        self.open_settings_dialog();
                    }
                });
            });

        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::same(26)))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(tr("start_welcome"))
                        .size(24.0)
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(tr("start_subtitle"))
                        .size(12.5)
                        .color(t.text_secondary),
                );
                ui.add_space(16.0);

                ui.label(
                    egui::RichText::new(tr("start_templates"))
                        .size(13.0)
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if self.start_card(
                        ui,
                        Icon::NewFile,
                        tr("tpl_blank"),
                        tr("tpl_blank_sub"),
                        true,
                    ) {
                        let _ = self.run_command(ctx, "file.new", "");
                    }
                    ui.add_space(10.0);
                    if self.start_card(
                        ui,
                        Icon::Table,
                        tr("tpl_budget"),
                        tr("tpl_budget_sub"),
                        false,
                    ) {
                        self.model.load_template("budget");
                        self.screen = Screen::Grid;
                        self.sync_formula_bar();
                    }
                    ui.add_space(10.0);
                    if self.start_card(
                        ui,
                        Icon::CondFmt,
                        tr("tpl_tracker"),
                        tr("tpl_tracker_sub"),
                        false,
                    ) {
                        self.model.load_template("tracker");
                        self.screen = Screen::Grid;
                        self.sync_formula_bar();
                    }
                    ui.add_space(10.0);
                    if self.start_card(
                        ui,
                        Icon::StylePreset,
                        tr("tpl_schedule"),
                        tr("tpl_schedule_sub"),
                        false,
                    ) {
                        self.model.load_template("schedule");
                        self.screen = Screen::Grid;
                        self.sync_formula_bar();
                    }
                });

                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    let tab_lbls = [tr("start_recent"), tr("start_pinned")];
                    for (idx, lbl) in tab_lbls.iter().enumerate() {
                        let active = self.start_tab == idx;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(88.0, 26.0), Sense::click());
                        if resp.hovered() && !active {
                            ui.painter().rect_filled(r, 3.0, t.bg_hover);
                        }
                        if active {
                            ui.painter().line_segment(
                                [Pos2::new(r.left() + 6.0, r.bottom() - 1.0), Pos2::new(r.right() - 6.0, r.bottom() - 1.0)],
                                Stroke::new(2.0, t.accent),
                            );
                        }
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            *lbl,
                            FontId::proportional(12.5),
                            if active { t.text_primary } else { t.text_secondary },
                        );
                        if resp.clicked() {
                            self.start_tab = idx;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.start_search)
                                .desired_width(240.0)
                                .hint_text(tr("start_search")),
                        );
                    });
                });
                ui.add_space(8.0);

                Frame::new()
                    .fill(t.bg_card)
                    .stroke(Stroke::new(1.0, t.border))
                    .corner_radius(6.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(180.0);
                        let q = self.start_search.trim().to_lowercase();
                        let indices: Vec<usize> = self
                            .model
                            .recent_files
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| {
                                (self.start_tab == 0 || e.pinned)
                                    && (q.is_empty()
                                        || e.name.to_lowercase().contains(&q)
                                        || e.subtitle.to_lowercase().contains(&q))
                            })
                            .map(|(i, _)| i)
                            .collect();

                        if indices.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.add_space(52.0);
                                let msg = if self.start_tab == 1 {
                                    tr("start_no_pinned")
                                } else {
                                    tr("start_no_recent")
                                };
                                ui.label(egui::RichText::new(msg).size(13.5).color(t.text_primary));
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(tr("start_recent_hint"))
                                        .size(11.5)
                                        .color(t.text_secondary),
                                );
                            });
                        } else {
                            let mut open_path: Option<PathBuf> = None;
                            let mut toggle_pin: Option<usize> = None;
                            for i in indices {
                                let e = &self.model.recent_files[i];
                                let rw = ui.available_width();
                                let (row_r, row_resp) = ui.allocate_exact_size(Vec2::new(rw, 42.0), Sense::click());
                                if row_resp.hovered() {
                                    ui.painter().rect_filled(row_r, 4.0, t.bg_hover);
                                }
                                let ir = Rect::from_center_size(
                                    Pos2::new(row_r.left() + 20.0, row_r.center().y),
                                    Vec2::splat(20.0),
                                );
                                icons::draw_accented(ui.painter(), Icon::Table, ir, t.icon_primary, t.accent);
                                ui.painter().text(
                                    Pos2::new(row_r.left() + 42.0, row_r.top() + 14.0),
                                    Align2::LEFT_CENTER,
                                    &e.name,
                                    FontId::proportional(12.5),
                                    t.text_primary,
                                );
                                ui.painter().text(
                                    Pos2::new(row_r.left() + 42.0, row_r.top() + 30.0),
                                    Align2::LEFT_CENTER,
                                    &e.subtitle,
                                    FontId::proportional(10.5),
                                    t.text_secondary,
                                );
                                ui.painter().text(
                                    Pos2::new(row_r.right() - 88.0, row_r.center().y),
                                    Align2::RIGHT_CENTER,
                                    &e.modified,
                                    FontId::proportional(11.0),
                                    t.text_secondary,
                                );
                                let pin_r = Rect::from_center_size(
                                    Pos2::new(row_r.right() - 36.0, row_r.center().y),
                                    Vec2::new(56.0, 22.0),
                                );
                                let pin_resp = ui.interact(pin_r, ui.id().with(("pin", i)), Sense::click());
                                if e.pinned || pin_resp.hovered() {
                                    ui.painter().rect_filled(pin_r, 3.0, if e.pinned { t.bg_active } else { t.bg_input });
                                }
                                ui.painter().text(
                                    pin_r.center(),
                                    Align2::CENTER_CENTER,
                                    if e.pinned { "Pinned" } else { "Pin" },
                                    FontId::proportional(10.5),
                                    if e.pinned { t.accent } else { t.text_secondary },
                                );
                                if pin_resp.clicked() {
                                    toggle_pin = Some(i);
                                } else if row_resp.clicked() {
                                    open_path = Some(e.path.clone());
                                }
                            }
                            if let Some(i) = toggle_pin {
                                self.model.recent_files[i].pinned = !self.model.recent_files[i].pinned;
                            }
                            if let Some(p) = open_path {
                                if self.model.open_file(&p).is_ok() {
                                    self.screen = Screen::Grid;
                                    self.sync_formula_bar();
                                }
                            }
                        }
                    });
            });

        if show_settings_dialog(ctx, &t, &mut self.settings_dialog) {
            self.apply_settings_from_dialog(ctx);
        }
    }

    fn start_card(&self, ui: &mut egui::Ui, icon: Icon, title: &str, sub: &str, primary: bool) -> bool {
        let t = self.tokens;
        let size = Vec2::new(210.0, 96.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let bg = if primary {
            if resp.hovered() { t.accent_hover } else { t.accent }
        } else if resp.hovered() {
            t.bg_hover
        } else {
            t.bg_card
        };
        let fg = if primary { t.text_on_accent } else { t.text_primary };
        let fg_sub = if primary { t.text_on_accent } else { t.text_secondary };
        ui.painter().rect_filled(rect, 8.0, bg);
        if !primary {
            ui.painter()
                .rect_stroke(rect, 8.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        }
        let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 14.0), Vec2::splat(24.0));
        icons::draw_accented(ui.painter(), icon, icon_rect, fg, if primary { fg } else { t.accent });
        ui.painter().text(
            Pos2::new(rect.left() + 14.0, rect.top() + 56.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(15.0),
            fg,
        );
        ui.painter().text(
            Pos2::new(rect.left() + 14.0, rect.top() + 76.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(11.5),
            fg_sub,
        );
        resp.clicked()
    }

    pub fn autofit_col(&mut self, col: u32) -> u32 {
        let mut max_chars = 3usize;
        for (&(r, c), _) in &self.model.raw_cells {
            if c == col {
                let s = self.model.display_styled(r, c);
                max_chars = max_chars.max(s.chars().count());
            }
        }
        let target_w = ((max_chars as f32) * 7.2 + 16.0).round().clamp(42.0, 420.0) as u32;
        self.cols.set_size(col, target_w);
        let col_lbl = col_index_to_label(col).unwrap_or_default();
        self.model.status_msg = format!("AutoFit Col {col_lbl}: {target_w}px");
        target_w
    }

    fn draw_backstage_screen(&mut self, ctx: &Context) {
        let t = self.tokens;
        let loc = i18n_locales::locale_spec(&self.model.app_settings.locale).code;
        let tr = |k: &'static str| i18n_locales::ui_text(loc, k);

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Grid;
            return;
        }

        egui::SidePanel::left("backstage_rail")
            .exact_width(214.0)
            .resizable(false)
            .frame(Frame::new().fill(t.accent).inner_margin(Margin::same(12)))
            .show(ctx, |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("←  Back to Sheet")
                                .size(12.5)
                                .color(t.text_on_accent),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(188.0, 32.0)),
                    )
                    .clicked()
                {
                    self.screen = Screen::Grid;
                }
                ui.add_space(10.0);
                for (idx, lbl) in [
                    (0usize, "Info"),
                    (1, "New"),
                    (2, "Open"),
                    (3, "Save / Save As"),
                    (4, "Print"),
                ] {
                    let active = self.backstage_section == idx;
                    let fill = if active {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                    } else {
                        Color32::TRANSPARENT
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(lbl)
                                    .size(13.0)
                                    .color(t.text_on_accent),
                            )
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(188.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.backstage_section = idx;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        egui::RichText::new("ClearGrid v1.2.0 • Esc to return")
                            .size(10.0)
                            .color(Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
                    );
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(tr("start_options"))
                                    .size(12.5)
                                    .color(t.text_on_accent),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(188.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.open_settings_dialog();
                    }
                });
            });

        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::same(28)))
            .show(ctx, |ui| {
                match self.backstage_section {
                    0 => {
                        let formula_count = self.model.raw_cells.values().filter(|v| v.starts_with('=')).count();
                        let error_count = self
                            .model
                            .raw_cells
                            .keys()
                            .filter(|&&(r, c)| self.model.display_of(r, c).starts_with('#'))
                            .count();
                        let max_r = self.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(0);
                        let max_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(0);
                        ui.label(egui::RichText::new("Workbook Info").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        Frame::new()
                            .fill(t.bg_card)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(4.0)
                            .inner_margin(Margin::same(16))
                            .show(ui, |ui| {
                                egui::Grid::new("backstage_info_grid")
                                    .num_columns(2)
                                    .spacing([28.0, 8.0])
                                    .show(ui, |ui| {
                                        let file_lbl = self
                                            .model
                                            .active_file
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("Untitled (unsaved)");
                                        for (k, v) in [
                                            ("File Name", file_lbl.to_owned()),
                                            ("Active Sheet", self.model.sheet_name.clone()),
                                            ("Sheets", self.model.sheet_names.len().to_string()),
                                            ("Populated Cells", self.model.raw_cells.len().to_string()),
                                            ("Used Bounds", format!("{max_r} rows x {max_c} cols")),
                                            ("Formulas", formula_count.to_string()),
                                            ("Errors", error_count.to_string()),
                                            ("Risk Score", self.model.risk_report.risk_score.to_string()),
                                            ("Calc Engine", "ECMA-376 • 505 built-in functions".to_owned()),
                                        ] {
                                            ui.label(egui::RichText::new(k).size(12.0).color(t.text_secondary));
                                            ui.label(egui::RichText::new(v).font(cell_font_id(12.0, true, false)).color(t.text_primary));
                                            ui.end_row();
                                        }
                                    });
                            });
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Run Risk Audit").clicked() {
                                self.model.toggle_risk_panel();
                                self.screen = Screen::Grid;
                            }
                            if ui.button("Open Workbook...").clicked() {
                                self.open_file_dialog();
                            }
                            if ui.button("Save Workbook").clicked() {
                                self.save_file_dialog();
                            }
                        });
                    }
                    1 => {
                        ui.label(egui::RichText::new("New Workbook").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if self.start_card(ui, Icon::NewFile, tr("tpl_blank"), tr("tpl_blank_sub"), true) {
                                let _ = self.run_command(ctx, "file.new", "");
                            }
                            ui.add_space(10.0);
                            if self.start_card(ui, Icon::Table, tr("tpl_budget"), tr("tpl_budget_sub"), false) {
                                self.model.load_template("budget");
                                self.screen = Screen::Grid;
                                self.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if self.start_card(ui, Icon::CondFmt, tr("tpl_tracker"), tr("tpl_tracker_sub"), false) {
                                self.model.load_template("tracker");
                                self.screen = Screen::Grid;
                                self.sync_formula_bar();
                            }
                            ui.add_space(10.0);
                            if self.start_card(ui, Icon::StylePreset, tr("tpl_schedule"), tr("tpl_schedule_sub"), false) {
                                self.model.load_template("schedule");
                                self.screen = Screen::Grid;
                                self.sync_formula_bar();
                            }
                        });
                    }
                    2 => {
                        ui.label(egui::RichText::new("Open Workbook").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(10.0);
                        if ui.button("Browse (.xlsx / .cgrid)...").clicked() {
                            self.open_file_dialog();
                        }
                        ui.add_space(12.0);
                        if self.model.recent_files.is_empty() {
                            ui.label(egui::RichText::new(tr("start_no_recent")).color(t.text_secondary));
                        } else {
                            let mut open_path = None;
                            for e in &self.model.recent_files {
                                if ui.button(format!("{} — {}", e.name, e.subtitle)).clicked() {
                                    open_path = Some(e.path.clone());
                                }
                            }
                            if let Some(p) = open_path {
                                if self.model.open_file(&p).is_ok() {
                                    self.screen = Screen::Grid;
                                    self.sync_formula_bar();
                                }
                            }
                        }
                    }
                    3 => {
                        ui.label(egui::RichText::new("Save / Export").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save (.xlsx / .cgrid)...").clicked() {
                                self.save_file_dialog();
                            }
                            if ui.button("Export CSV...").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("CSV", &["csv"])
                                    .set_file_name("export.csv")
                                    .save_file()
                                {
                                    let max_r = self.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
                                    let max_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
                                    let mut lines = Vec::with_capacity(max_r as usize);
                                    for r in 1..=max_r {
                                        let row_s: Vec<String> = (1..=max_c)
                                            .map(|c| self.model.display_of(r, c))
                                            .collect();
                                        lines.push(row_s.join(","));
                                    }
                                    match std::fs::write(&path, lines.join("\n")) {
                                        Ok(()) => self.model.status_msg = format!("Exported CSV to {}", path.display()),
                                        Err(e) => self.model.status_msg = format!("CSV export error: {e}"),
                                    }
                                }
                            }
                        });
                    }
                    _ => {
                        ui.label(egui::RichText::new("Print & Page Setup").font(cell_font_id(22.0, true, false)).color(t.text_primary));
                        ui.add_space(12.0);
                        if ui.button("Open Print Preview...").clicked() {
                            self.print_dialog.open = true;
                            self.screen = Screen::Grid;
                        }
                    }
                }
            });

        if show_settings_dialog(ctx, &t, &mut self.settings_dialog) {
            self.apply_settings_from_dialog(ctx);
        }
    }

    fn draw_main_shell(&mut self, ctx: &Context) {
        let t = self.tokens;

        // 1. Unified Title / Quick Access Bar (no duplicate File/Edit/View menus)
        TopBottomPanel::top("menu_bar")
            .exact_height(30.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(8, 3)))
            .show(ctx, |ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                ui.horizontal_centered(|ui| {
                    let auto_lbl = if self.autosave { "AutoSave ON" } else { "AutoSave" };
                    let auto_btn = egui::Button::new(
                        egui::RichText::new(auto_lbl)
                            .size(10.5)
                            .color(if self.autosave { t.text_on_accent } else { t.text_secondary }),
                    )
                    .fill(if self.autosave { t.accent } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0, if self.autosave { t.accent } else { t.border }))
                    .corner_radius(10.0)
                    .min_size(Vec2::new(72.0, 20.0));
                    if ui.add(auto_btn).on_hover_text("Toggle AutoSave").clicked() {
                        let _ = self.run_command(ctx, "file.autosave", "");
                    }
                    ui.add_space(4.0);
                    for (ic, tip, cmd) in [
                        (Icon::Save, "Save (Ctrl+S)", "file.save"),
                        (Icon::Undo, "Undo (Ctrl+Z)", "home.undo"),
                        (Icon::Redo, "Redo (Ctrl+Y)", "home.redo"),
                    ] {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 3.0, t.bg_hover);
                        }
                        icons::draw(ui.painter(), ic, r.shrink(4.0), t.icon_primary);
                        if resp.on_hover_text(tip).clicked() {
                            let _ = self.run_command(ctx, cmd, "");
                        }
                    }
                    ui.separator();
                    let fname = self
                        .model
                        .active_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("Untitled");
                    ui.label(
                        egui::RichText::new(fname)
                            .size(12.0)
                            .strong()
                            .color(t.text_primary),
                    );
                    ui.add_space(16.0);
                    let search_btn = egui::Button::new(
                        egui::RichText::new("Search commands...  (Ctrl+K)")
                            .size(11.0)
                            .color(t.text_secondary),
                    )
                    .fill(t.bg_input)
                    .stroke(Stroke::new(1.0, t.border))
                    .corner_radius(4.0)
                    .min_size(Vec2::new(220.0, 21.0));
                    if ui.add(search_btn).on_hover_text("Open Command Palette (Ctrl+K)").clicked() {
                        let _ = self.run_command(ctx, "file.search", "");
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let risk = self.model.risk_report.risk_score;
                        let risk_col = if risk >= 50 {
                            t.danger
                        } else if risk > 0 {
                            t.warning
                        } else {
                            t.accent
                        };
                        let risk_btn = egui::Button::new(
                            egui::RichText::new(format!("RISK {risk}"))
                                .size(11.0)
                                .strong()
                                .color(t.text_on_accent),
                        )
                        .fill(risk_col)
                        .corner_radius(4.0);
                        if ui.add(risk_btn).on_hover_text("Click to inspect risk audit").clicked() {
                            let _ = self.run_command(ctx, "review.risk", "");
                        }
                        let (theme_r, theme_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if theme_resp.hovered() {
                            ui.painter().rect_filled(theme_r, 3.0, t.bg_hover);
                        }
                        icons::draw(ui.painter(), Icon::SunMoon, theme_r.shrink(4.0), t.icon_primary);
                        if theme_resp.on_hover_text("Toggle Light / Dark theme").clicked() {
                            let _ = self.run_command(ctx, "view.theme_toggle", "");
                        }
                    });
                });
            });

        // 2. Ribbon tabs + unified dense grouped ribbon body
        let tabs = widgets::ribbon_tabs();
        TopBottomPanel::top("ribbon_tabs")
            .exact_height(24.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(8, 0)))
            .show(ctx, |ui| {
                let bar_r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(bar_r.left() - 8.0, bar_r.bottom()), Pos2::new(bar_r.right() + 8.0, bar_r.bottom())],
                    Stroke::new(1.0, t.border),
                );
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (idx, (name, _)) in tabs.iter().enumerate() {
                        let active = self.active_ribbon_tab == idx;
                        let tab_w = if name.len() > 8 { 94.0 } else { 70.0 };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 23.0), Sense::click());
                        let bg = if resp.hovered() && !active {
                            t.bg_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(rect, 2.0, bg);
                        if active {
                            // Crisp modern 2px bottom accent underline (no grey box border)
                            ui.painter().line_segment(
                                [Pos2::new(rect.left() + 8.0, rect.bottom() - 1.0), Pos2::new(rect.right() - 8.0, rect.bottom() - 1.0)],
                                Stroke::new(2.0, t.accent),
                            );
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            *name,
                            if active {
                                cell_font_id(11.5, true, false)
                            } else {
                                FontId::proportional(11.5)
                            },
                            if active { t.text_primary } else { t.text_secondary },
                        );
                        if resp.clicked() {
                            if idx == 0 {
                                self.screen = Screen::Backstage;
                            } else {
                                self.active_ribbon_tab = idx;
                            }
                        }
                    }
                });
            });

        let active_items: &'static [RibbonItemSpec] = tabs
            .get(self.active_ribbon_tab)
            .map(|(_, items)| *items)
            .unwrap_or(&[]);

        TopBottomPanel::top("ribbon_body")
            .exact_height(92.0)
            .frame(
                Frame::new()
                    .fill(t.bg_ribbon)
                    .inner_margin(Margin::symmetric(8, 4)),
            )
            .show(ctx, |ui| {
                let body_r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(body_r.left() - 8.0, body_r.bottom() + 4.0), Pos2::new(body_r.right() + 8.0, body_r.bottom() + 4.0)],
                    Stroke::new(1.0, t.border),
                );
                if self.active_ribbon_tab == 1 {
                    self.draw_dense_home_ribbon(ctx, ui);
                    return;
                }
                let tab_idx = self.active_ribbon_tab;
                let mut fired: Option<&'static str> = None;
                let active_style = self.model.style_of(self.selection.active_row, self.selection.active_col);
                ui.horizontal(|ui| {
                    let groups: Vec<(&'static str, &[RibbonItemSpec])> = match tab_idx {
                        0 => vec![
                            ("Workbook", &active_items[0..3]),
                            ("Workspace", &active_items[4..]),
                        ],
                        2 => vec![
                            ("Tables", &active_items[0..2]),
                            ("Charts", &active_items[3..5]),
                            ("Elements", &active_items[6..10]),
                            ("Text", &active_items[11..]),
                        ],
                        3 => vec![
                            ("Page Setup", &active_items[0..3]),
                            ("Print", &active_items[4..7]),
                            ("Sheet Options", &active_items[8..]),
                        ],
                        4 => vec![
                            ("Function Library", &active_items[0..2]),
                            ("Defined Names", &active_items[3..4]),
                            ("Formula Auditing", &active_items[5..11]),
                            ("Calculation", &active_items[12..]),
                        ],
                        5 => vec![
                            ("Get Data", &active_items[0..1]),
                            ("Sort & Filter", &active_items[2..5]),
                            ("Data Tools", &active_items[6..9]),
                            ("Forecast", &active_items[10..11]),
                            ("Outline", &active_items[12..]),
                        ],
                        6 => vec![
                            ("Comments", &active_items[0..1]),
                            ("Agent Sandbox", &active_items[2..5]),
                            ("Protection", &active_items[6..]),
                        ],
                        7 => vec![
                            ("Workbook Views", &active_items[0..3]),
                            ("Show", &active_items[4..8]),
                            ("Window & Zoom", &active_items[9..]),
                        ],
                        8 => vec![("Drawing Tools", active_items)],
                        9 => vec![("Automation", active_items)],
                        10 => vec![("Help & Info", active_items)],
                        _ => vec![("Actions", active_items)],
                    };
                    for (group_name, group_items) in groups {
                        widgets::ribbon_group(ui, &t, group_name, |ui| {
                            let mut i = 0;
                            while i < group_items.len() {
                                let item = &group_items[i];
                                if item.kind == RibbonItemKind::Separator {
                                    i += 1;
                                    continue;
                                }
                                // Stack consecutive Small items vertically in pairs for crisp density.
                                if item.kind == RibbonItemKind::Small
                                    && i + 1 < group_items.len()
                                    && group_items[i + 1].kind == RibbonItemKind::Small
                                {
                                    let next = &group_items[i + 1];
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        if widgets::small_button(ui, &t, item.icon, item.label, item.width_hint)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                        if widgets::small_button(ui, &t, next.icon, next.label, next.width_hint)
                                            .on_hover_text(next.command_id)
                                            .clicked()
                                        {
                                            fired = Some(next.command_id);
                                        }
                                    });
                                    i += 2;
                                    continue;
                                }
                                let is_active = match item.command_id {
                                    "home.bold" => active_style.bold,
                                    "home.italic" => active_style.italic,
                                    "home.underline" => active_style.underline,
                                    "page.print_grid" => self.print_grid,
                                    "page.print_headers" => self.print_headers,
                                    "page.orientation" => self.landscape,
                                    "data.filter" => self.filter_active,
                                    "formulas.show" => self.show_formulas,
                                    "review.protect" => self.protected,
                                    "review.risk" => self.model.panel_kind == PanelKind::Risk,
                                    "view.gridlines" => self.show_gridlines,
                                    "view.headers" => self.show_headers,
                                    "view.formula_bar" => self.show_formula_bar,
                                    "view.ruler" => self.show_ruler,
                                    "view.freeze" => self.freeze_panes,
                                    "draw.pen" => self.draw_mode == 1,
                                    "automate.record" => self.recording_macro,
                                    "formulas.xray" => self.model.panel_kind == PanelKind::XRay,
                                    "review.pr_diff" => self.model.panel_kind == PanelKind::PrDiff,
                                    _ => false,
                                };
                                match item.kind {
                                    RibbonItemKind::Big => {
                                        if widgets::big_button(ui, &t, item.icon, item.label, is_active)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Small => {
                                        if widgets::small_button(ui, &t, item.icon, item.label, item.width_hint)
                                            .on_hover_text(item.command_id)
                                            .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Toggle => {
                                        if widgets::toggle_button(
                                            ui,
                                            &t,
                                            item.icon,
                                            item.label,
                                            item.width_hint,
                                            is_active,
                                        )
                                        .on_hover_text(item.command_id)
                                        .clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Split => {
                                        let (main_r, drop_r) = widgets::split_button(ui, &t, item.icon, item.label);
                                        if main_r.on_hover_text(item.command_id).clicked()
                                            || drop_r.on_hover_text(item.command_id).clicked()
                                        {
                                            fired = Some(item.command_id);
                                        }
                                    }
                                    RibbonItemKind::Separator => {}
                                }
                                i += 1;
                            }
                        });
                    }
                    if tab_idx == 9 {
                        let rec_count = self.model.recorded_actions.len();
                        let mut do_replay = false;
                        let mut do_clear = false;
                        widgets::ribbon_group(ui, &t, "Session Macro", |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let status_lbl = if self.recording_macro {
                                    format!("REC: {rec_count} step(s)")
                                } else {
                                    format!("{rec_count} step(s) saved")
                                };
                                ui.label(
                                    egui::RichText::new(status_lbl)
                                        .size(11.0)
                                        .color(if self.recording_macro { t.danger } else { t.text_secondary }),
                                );
                                ui.horizontal(|ui| {
                                    if widgets::mini_btn(ui, &t, "Replay", 54.0, false)
                                        .on_hover_text("Replay recorded commands")
                                        .clicked()
                                    {
                                        do_replay = true;
                                    }
                                    if widgets::mini_btn(ui, &t, "Clear", 46.0, false)
                                        .on_hover_text("Clear recorded macro log")
                                        .clicked()
                                    {
                                        do_clear = true;
                                    }
                                });
                            });
                        });
                        if do_replay {
                            self.replay_recorded_actions(ctx);
                        }
                        if do_clear {
                            self.model.recorded_actions.clear();
                            self.model.status_msg = "Cleared recorded macro steps".to_owned();
                        }
                    }
                });
                if let Some(cmd) = fired {
                    let _ = self.run_command(ctx, cmd, "");
                }
            });

        // 3. Formula Bar (toggleable via View -> fx Bar)
        if self.show_formula_bar {
        TopBottomPanel::top("formula_bar")
            .exact_height(26.0)
            .frame(
                Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(6, 2)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let active_addr = format!(
                        "{}{}",
                        col_index_to_label(self.selection.active_col).unwrap_or_default(),
                        self.selection.active_row
                    );
                    Frame::new()
                        .fill(t.bg_input)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(2.0)
                        .inner_margin(Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.set_min_width(52.0);
                            ui.label(
                                egui::RichText::new(active_addr)
                                    .font(cell_font_id(11.5, true, false))
                                    .color(t.text_primary),
                            );
                        });

                    let is_editing = self.editor.is_some();
                    let cancel_btn = widgets::mini_btn(ui, &t, "X", 20.0, false)
                        .on_hover_text("Cancel edit (Esc)");
                    if cancel_btn.clicked() {
                        self.cancel_edit(Some(ctx));
                    }
                    let commit_btn = widgets::mini_btn(ui, &t, "OK", 24.0, is_editing)
                        .on_hover_text("Commit edit (Enter)");
                    if commit_btn.clicked() {
                        self.commit_edit(Some(ctx), 0, 0);
                    }
                    let (fx_rect, fx_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    if fx_resp.hovered() {
                        ui.painter().rect_filled(fx_rect, 2.0, t.bg_hover);
                    }
                    icons::draw(ui.painter(), Icon::Function, fx_rect.shrink(2.0), t.accent);
                    let fx_clicked = fx_resp.on_hover_text("Insert Function (Shift+F3)").clicked();

                    let bar_id = egui::Id::new("formula_bar_editor");
                    if let Some(ed) = self.editor.as_mut() {
                        let te = egui::TextEdit::singleline(&mut ed.text)
                            .id(bar_id)
                            .desired_width(ui.available_width())
                            .font(FontId::proportional(11.5))
                            .margin(Margin::symmetric(5, 1));
                        let resp = ui.add(te);
                        if ed.from_formula_bar && ed.request_focus {
                            resp.request_focus();
                            ed.request_focus = false;
                        }
                    } else {
                        let mut view_buf = self
                            .model
                            .raw_of(self.selection.active_row, self.selection.active_col)
                            .to_owned();
                        let te = egui::TextEdit::singleline(&mut view_buf)
                            .id(bar_id)
                            .desired_width(ui.available_width())
                            .font(FontId::proportional(11.5))
                            .margin(Margin::symmetric(5, 1));
                        let resp = ui.add(te);
                        if resp.gained_focus() || resp.changed() {
                            let rc = (self.selection.active_row, self.selection.active_col);
                            let seed = if resp.changed() { Some(view_buf) } else { None };
                            if self.begin_edit(Some(ctx), rc, seed, true, false) {
                                if let Some(ed) = self.editor.as_mut() {
                                    ed.request_focus = false;
                                }
                            }
                        }
                    }
                    if fx_clicked {
                        self.commit_edit(Some(ctx), 0, 0);
                        self.insert_fn_dialog.open = true;
                    }
                });
            });
        }

        if self.show_ruler {
            TopBottomPanel::top("layout_ruler")
                .exact_height(18.0)
                .frame(Frame::new().fill(t.bg_header).inner_margin(Margin::symmetric(54, 0)))
                .show(ctx, |ui| {
                    let r = ui.max_rect();
                    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, t.border));
                    let mut x = r.left();
                    let mut cm = 0;
                    while x < r.right() {
                        ui.painter().line_segment([Pos2::new(x, r.bottom() - 6.0), Pos2::new(x, r.bottom())], Stroke::new(1.0, t.text_secondary));
                        ui.painter().text(Pos2::new(x + 2.0, r.top() + 6.0), Align2::LEFT_CENTER, format!("{cm}"), FontId::proportional(9.0), t.text_secondary);
                        x += 48.0;
                        cm += 1;
                    }
                });
        }

        // 7. Status Bar (bottom-most)
        let (r0, c0, r1, c1) = self.selection.bounds();
        let (count, num_count, sum) = self.model.selection_stats(r0, c0, r1, c1);
        TopBottomPanel::bottom("status_bar")
            .exact_height(22.0)
            .frame(Frame::new().fill(t.bg_panel).inner_margin(Margin::symmetric(8, 1)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        egui::RichText::new(&self.model.status_msg)
                            .size(10.5)
                            .color(t.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let zoom_pct = (self.zoom * 100.0).round() as i32;
                        if widgets::mini_btn(ui, &t, "+", 18.0, false).clicked() {
                            let _ = self.run_command(ctx, "view.zoom_in", "");
                        }
                        ui.label(
                            egui::RichText::new(format!("{zoom_pct}%"))
                                .size(10.5)
                                .color(t.text_primary),
                        );
                        // Flat compact 2px zoom track with 10px circular thumb
                        let (zrect, zresp) = ui.allocate_exact_size(Vec2::new(86.0, 16.0), Sense::click_and_drag());
                        if zresp.clicked() || zresp.dragged() {
                            if let Some(p) = zresp.interact_pointer_pos() {
                                let frac = ((p.x - (zrect.left() + 5.0)) / (zrect.width() - 10.0)).clamp(0.0, 1.0);
                                self.zoom = (0.5 + frac * 1.5 * 20.0).round() / 20.0;
                                self.zoom = self.zoom.clamp(0.5, 2.0);
                            }
                        }
                        let cy = zrect.center().y;
                        let tx0 = zrect.left() + 5.0;
                        let tx1 = zrect.right() - 5.0;
                        ui.painter().line_segment([Pos2::new(tx0, cy), Pos2::new(tx1, cy)], Stroke::new(2.0, t.border));
                        let frac = ((self.zoom - 0.5) / 1.5).clamp(0.0, 1.0);
                        let thumb_x = tx0 + (tx1 - tx0) * frac;
                        ui.painter().line_segment([Pos2::new(tx0, cy), Pos2::new(thumb_x, cy)], Stroke::new(2.0, t.accent));
                        ui.painter().circle_filled(Pos2::new(thumb_x, cy), 5.0, if zresp.hovered() || zresp.dragged() { t.accent } else { t.icon_primary });
                        if widgets::mini_btn(ui, &t, "-", 18.0, false).clicked() {
                            let _ = self.run_command(ctx, "view.zoom_out", "");
                        }
                        ui.separator();
                        if widgets::mini_btn(ui, &t, "Layout", 44.0, self.view_mode == 2)
                            .on_hover_text("Page Layout View")
                            .clicked()
                        {
                            let _ = self.run_command(ctx, "view.mode_layout", "");
                        }
                        if widgets::mini_btn(ui, &t, "Break", 40.0, self.view_mode == 1)
                            .on_hover_text("Page Break Preview")
                            .clicked()
                        {
                            let _ = self.run_command(ctx, "view.mode_break", "");
                        }
                        if widgets::mini_btn(ui, &t, "Normal", 46.0, self.view_mode == 0)
                            .on_hover_text("Normal View")
                            .clicked()
                        {
                            let _ = self.run_command(ctx, "view.mode_normal", "");
                        }
                        ui.separator();
                        if num_count > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Avg: {:.2}   Sum: {:.2}   Count: {count}",
                                    sum / num_count as f64,
                                    sum
                                ))
                                .size(11.0)
                                .color(t.text_secondary),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!("Cells: {}", self.model.raw_cells.len()))
                                    .size(11.0)
                                    .color(t.text_secondary),
                            );
                        }
                    });
                });
            });

        // 6. Sheet Tabs Bar with `+`, docked flat active tab, and double-click inline rename
        TopBottomPanel::bottom("sheet_tabs")
            .exact_height(24.0)
            .frame(
                Frame::new()
                    .fill(t.bg_header)
                    .inner_margin(Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 1,
                    }),
            )
            .show(ctx, |ui| {
                ui.painter().line_segment(
                    [ui.max_rect().left_top(), ui.max_rect().right_top()],
                    Stroke::new(1.0, t.border),
                );
                ui.horizontal(|ui| {
                    let names = self.model.sheet_names.clone();
                    let active_idx = self.model.sheet_idx;
                    for (idx, name) in names.iter().enumerate() {
                        if self.renaming_sheet == Some(idx) {
                            let te = egui::TextEdit::singleline(&mut self.rename_buf)
                                .desired_width(86.0)
                                .font(FontId::proportional(11.5));
                            let r = ui.add(te);
                            r.request_focus();
                            if r.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                                let new_name = self.rename_buf.clone();
                                self.model.rename_sheet(idx, &new_name);
                                self.renaming_sheet = None;
                            }
                            continue;
                        }
                        let active = idx == active_idx;
                        let bg = if active { t.bg_grid } else { Color32::TRANSPARENT };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(82.0, 23.0), Sense::click());
                        ui.painter().rect_filled(rect, 0.0, bg);
                        if active {
                            // Flat tab docked directly to the grid above: no top border, crisp side borders + accent bar
                            ui.painter().line_segment(
                                [rect.left_top(), rect.left_bottom()],
                                Stroke::new(1.0, t.border),
                            );
                            ui.painter().line_segment(
                                [rect.right_top(), rect.right_bottom()],
                                Stroke::new(1.0, t.border),
                            );
                            ui.painter().line_segment(
                                [
                                    Pos2::new(rect.left(), rect.bottom() - 1.0),
                                    Pos2::new(rect.right(), rect.bottom() - 1.0),
                                ],
                                Stroke::new(2.0, t.accent),
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, t.bg_hover);
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            name,
                            FontId::proportional(11.5),
                            if active { t.text_grid } else { t.text_secondary },
                        );
                        if resp.double_clicked() {
                            self.commit_edit(Some(ctx), 0, 0);
                            self.renaming_sheet = Some(idx);
                            self.rename_buf = name.clone();
                        } else if resp.clicked() {
                            self.commit_edit(Some(ctx), 0, 0);
                            self.model.select_sheet(idx);
                        }
                    }
                    let (plus_r, plus_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if plus_resp.hovered() {
                        ui.painter().rect_filled(plus_r, 3.0, t.bg_hover);
                    }
                    icons::draw(ui.painter(), Icon::Plus, plus_r.shrink(4.0), t.icon_primary);
                    if plus_resp.on_hover_text("Add Sheet").clicked() {
                        let _ = self.run_command(ctx, "home.sheet_add", "");
                    }
                });
            });

        // 5. Optional X-Ray / PR-diff / Risk bottom drawer
        if self.model.panel_kind != PanelKind::None {
            let kind = self.model.panel_kind;
            let title = self.model.panel_title.clone();
            let lines = self.model.panel_lines.clone();
            let accent_line = match kind {
                PanelKind::Risk => t.warning,
                PanelKind::PrDiff => t.accent,
                PanelKind::XRay => t.accent,
                PanelKind::Heatmap => t.danger,
                PanelKind::None => t.border,
            };
            TopBottomPanel::bottom("drawer")
                .exact_height(152.0)
                .frame(Frame::new().fill(t.bg_card).inner_margin(Margin::same(10)))
                .show(ctx, |ui| {
                    let top_r = ui.max_rect();
                    ui.painter().line_segment(
                        [Pos2::new(top_r.left() - 10.0, top_r.top() - 10.0), Pos2::new(top_r.right() + 10.0, top_r.top() - 10.0)],
                        Stroke::new(2.0, accent_line),
                    );
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(12.5).strong().color(t.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Close").clicked() {
                                self.model.close_panel();
                            }
                            if kind == PanelKind::PrDiff {
                                if ui.small_button("Reject").clicked() {
                                    self.model.reject_active_branch();
                                    self.sync_formula_bar();
                                }
                                if ui.small_button("Accept").clicked() {
                                    self.model.accept_active_branch();
                                    self.sync_formula_bar();
                                }
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for line in lines {
                            ui.label(egui::RichText::new(line).monospace().size(11.5).color(t.text_primary));
                        }
                    });
                });
        }

        // 4. Virtualized Spreadsheet Grid
        CentralPanel::default()
            .frame(Frame::new().fill(t.bg_grid).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                self.draw_grid(ui);
            });

        // Floating dialogs: Format Cells & Find/Replace
        let active_label = format!(
            "{}{}",
            col_index_to_label(self.selection.active_col).unwrap_or_default(),
            self.selection.active_row
        );
        if let Some(new_style) = show_format_dialog(ctx, &t, &mut self.format_dialog, &active_label) {
            self.model
                .set_style(self.selection.active_row, self.selection.active_col, new_style);
            self.model.status_msg = format!("Formatted {active_label}");
        }
        let active_rc = (self.selection.active_row, self.selection.active_col);
        if let Some((jr, jc)) = show_find_dialog(ctx, &t, &mut self.find_dialog, &mut self.model, active_rc) {
            self.selection = Selection::range(jr, jc, jr, jc);
            self.sync_formula_bar();
        }
        let sel_bounds = self.selection.bounds();
        let range_label = format!(
            "{}{}:{}{}",
            col_index_to_label(sel_bounds.1).unwrap_or_default(),
            sel_bounds.0,
            col_index_to_label(sel_bounds.3).unwrap_or_default(),
            sel_bounds.2,
        );
        show_cond_fmt_dialog(ctx, &t, &mut self.cond_dialog, &mut self.model, sel_bounds, &range_label);
        show_validation_dialog(ctx, &t, &mut self.validation_dialog, &mut self.model, sel_bounds, &range_label);
        if let Some(cmd_id) = show_command_palette(ctx, &t, &mut self.palette) {
            let _ = self.run_command(ctx, cmd_id, "");
        }
        if show_settings_dialog(ctx, &t, &mut self.settings_dialog) {
            self.apply_settings_from_dialog(ctx);
        }
        if let Some(fn_name) = show_insert_fn_dialog(ctx, &t, &mut self.insert_fn_dialog) {
            let rc = (self.selection.active_row, self.selection.active_col);
            self.begin_edit(Some(ctx), rc, Some(format!("={fn_name}()")), true, false);
            self.model.status_msg = format!("Inserted {fn_name}()");
        }
        show_name_manager_dialog(ctx, &t, &mut self.name_mgr_dialog, &mut self.model);
        show_goal_seek_dialog(ctx, &t, &mut self.goal_seek_dialog, &mut self.model);
        show_text_to_cols_dialog(ctx, &t, &mut self.text_cols_dialog, &mut self.model, sel_bounds);
        show_chart_builder_dialog(ctx, &t, &mut self.chart_dialog, &self.model, sel_bounds);
        show_pivot_pane(ctx, &t, &mut self.pivot_pane, &mut self.model);
        show_print_preview_dialog(
            ctx,
            &t,
            &mut self.print_dialog,
            &mut self.model,
            &mut self.landscape,
            &mut self.print_grid,
            &mut self.print_headers,
        );
        show_comment_dialog(ctx, &t, &mut self.comment_dialog, &mut self.model, active_rc, &active_label);
        show_help_dialog(ctx, &t, &mut self.help_dialog);
        if let Some((url, text)) = show_link_dialog(ctx, &t, &mut self.link_dialog) {
            let rc = (self.selection.active_row, self.selection.active_col);
            self.model.hyperlinks.insert(rc, url.clone());
            self.model.set_cell_raw(rc.0, rc.1, &text);
            let mut st = self.model.style_of(rc.0, rc.1);
            st.fg_rgb = Some([0x1D, 0x5F, 0xA8]);
            st.underline = true;
            self.model.set_style(rc.0, rc.1, st);
            self.sync_formula_bar();
            self.model.status_msg = format!("Linked {text} -> {url}");
        }
        if let Some(sym) = show_symbol_dialog(ctx, &t, &mut self.symbol_dialog) {
            let (r, c) = (self.selection.active_row, self.selection.active_col);
            let cur = self.model.raw_of(r, c).to_owned();
            let next = format!("{cur}{sym}");
            self.model.set_cell_raw(r, c, &next);
            self.sync_formula_bar();
            self.model.status_msg = format!("Inserted symbol {sym}");
        }
        // AutoFilter dropdown popover
        if let Some((fcol, fpos)) = self.filter_menu_col {
            let mut close_filter = false;
            let unique_vals = self.model.unique_values_in_col(fcol);
            let col_lbl = col_index_to_label(fcol).unwrap_or_default();
            egui::Area::new(egui::Id::new("autofilter_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(fpos)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(t.bg_card)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(3.0)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(184.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("Filter Col {col_lbl}")).strong().size(11.5));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("X").clicked() {
                                        close_filter = true;
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Select All").clicked() {
                                    self.model.set_column_filter(fcol, None);
                                }
                                if ui.small_button("Clear").clicked() {
                                    self.model.set_column_filter(fcol, Some(std::collections::BTreeSet::new()));
                                }
                            });
                            ui.separator();
                            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                                for val in &unique_vals {
                                    let mut checked = match self.model.column_filters.get(&fcol) {
                                        None => true,
                                        Some(set) => set.contains(val),
                                    };
                                    if ui.checkbox(&mut checked, val).changed() {
                                        let mut next = self
                                            .model
                                            .column_filters
                                            .get(&fcol)
                                            .cloned()
                                            .unwrap_or_else(|| unique_vals.iter().cloned().collect());
                                        if checked {
                                            next.insert(val.clone());
                                        } else {
                                            next.remove(val);
                                        }
                                        if next.len() == unique_vals.len() {
                                            self.model.set_column_filter(fcol, None);
                                        } else {
                                            self.model.set_column_filter(fcol, Some(next));
                                        }
                                    }
                                }
                            });
                        });
                });
            if close_filter {
                self.filter_menu_col = None;
            }
        }

        // Right-click Compact Mini-Toolbar + Vertical Context Menu
        if let Some(pos) = self.context_menu_pos {
            let mut close_menu = false;
            let mut pending_cmd: Option<&'static str> = None;
            let (ar, ac) = (self.selection.active_row, self.selection.active_col);
            let mut st = self.model.style_of(ar, ac);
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
                                let loc = self.model.app_settings.locale.as_str();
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
                self.model.set_style(ar, ac, st);
            }
            if let Some(cmd) = pending_cmd {
                let _ = self.run_command(ctx, cmd, "");
            }
            if close_menu {
                self.context_menu_pos = None;
            }
        }
    }

    fn draw_dense_home_ribbon(&mut self, ctx: &Context, ui: &mut egui::Ui) {
        let t = self.tokens;
        let (r0, c0, r1, c1) = self.selection.bounds();
        let (ar, ac) = (self.selection.active_row, self.selection.active_col);
        let mut st = self.model.style_of(ar, ac);
        let mut style_dirty = false;
        let mut fired: Option<&'static str> = None;
        let mut apply_bg: Option<Option<[u8; 3]>> = None;
        let mut apply_fg: Option<Option<[u8; 3]>> = None;
        let mut close_popovers = false;

        ui.horizontal(|ui| {
            // 1. Clipboard group
            widgets::ribbon_group(ui, &t, "Clipboard", |ui| {
                let (p_main, p_drop) = widgets::split_button(ui, &t, Icon::Paste, "Paste");
                if p_main.on_hover_text("Paste (Ctrl+V)").clicked() {
                    fired = Some("home.paste");
                    close_popovers = true;
                }
                let p_drop_pos = p_drop.rect.left_bottom();
                if p_drop.on_hover_text("Paste Special").clicked() {
                    self.paste_menu_open = if self.paste_menu_open.is_some() {
                        None
                    } else {
                        Some(p_drop_pos)
                    };
                    self.fg_palette_open = None;
                    self.fill_palette_open = None;
                    self.autosum_menu_open = None;
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if widgets::small_button(ui, &t, Icon::Cut, "Cut", 62.0).clicked() {
                        fired = Some("home.cut");
                    }
                    if widgets::small_button(ui, &t, Icon::Copy, "Copy", 62.0).clicked() {
                        fired = Some("home.copy");
                    }
                    if widgets::toggle_button(
                        ui,
                        &t,
                        Icon::Painter,
                        "Painter",
                        62.0,
                        self.format_painter_style.is_some(),
                    )
                    .on_hover_text("Copy style to next clicked cell")
                    .clicked()
                    {
                        fired = Some("home.format_painter");
                    }
                });
            });

            // 2. Font group (with working ComboBoxes, color bars + palettes, and dialog launcher)
            let (_, font_launch) = widgets::ribbon_group_launched(ui, &t, "Font", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let fams = ["Segoe UI", "Sans", "Mono"];
                        let cur_fam = fams.get(st.font_family as usize).copied().unwrap_or("Segoe UI");
                        egui::ComboBox::from_id_salt("home_font_family")
                            .width(74.0)
                            .selected_text(egui::RichText::new(cur_fam).size(11.0))
                            .show_ui(ui, |ui| {
                                for (idx, name) in fams.iter().enumerate() {
                                    if ui.selectable_value(&mut st.font_family, idx as u8, *name).changed() {
                                        style_dirty = true;
                                    }
                                }
                            });
                        let fsize = if st.font_size == 0 { 12 } else { st.font_size };
                        egui::ComboBox::from_id_salt("home_font_size")
                            .width(38.0)
                            .selected_text(egui::RichText::new(format!("{fsize}")).size(11.0))
                            .show_ui(ui, |ui| {
                                for sz in [9u8, 10, 11, 12, 13, 14, 16, 18, 20, 24] {
                                    if ui.selectable_value(&mut st.font_size, sz, format!("{sz}")).changed() {
                                        style_dirty = true;
                                    }
                                }
                            });
                        if widgets::mini_btn(ui, &t, "A+", 22.0, false).clicked() {
                            st.font_size = (fsize + 1).min(24);
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "A-", 22.0, false).clicked() {
                            st.font_size = fsize.saturating_sub(1).max(9);
                            style_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_btn(ui, &t, "B", 20.0, st.bold).clicked() {
                            st.bold = !st.bold;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "I", 20.0, st.italic).clicked() {
                            st.italic = !st.italic;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "U", 20.0, st.underline).clicked() {
                            st.underline = !st.underline;
                            style_dirty = true;
                        }
                        let border_active = st.border != BorderPreset::None;
                        if widgets::mini_icon_btn(ui, &t, Icon::Borders, 22.0, border_active)
                            .on_hover_text("Cycle Borders")
                            .clicked()
                        {
                            st.border = match st.border {
                                BorderPreset::None => BorderPreset::All,
                                BorderPreset::All => BorderPreset::Bottom,
                                BorderPreset::Bottom => BorderPreset::ThickBox,
                                BorderPreset::ThickBox => BorderPreset::None,
                            };
                            style_dirty = true;
                        }
                        // Fill Color split with live color bar
                        let (fill_main, fill_drop) = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (mr, mresp) = ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                            if mresp.hovered() {
                                ui.painter().rect_filled(mr, 2.0, t.bg_hover);
                            }
                            ui.painter().text(
                                Pos2::new(mr.center().x, mr.top() + 8.5),
                                Align2::CENTER_CENTER,
                                "Fill",
                                FontId::proportional(9.5),
                                t.text_primary,
                            );
                            let [br, bg, bb] = st.bg_rgb.unwrap_or(self.last_fill_rgb);
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(mr.left() + 3.0, mr.bottom() - 5.0),
                                    Pos2::new(mr.right() - 3.0, mr.bottom() - 2.0),
                                ),
                                0.5,
                                Color32::from_rgb(br, bg, bb),
                            );
                            let (dr, dresp) = ui.allocate_exact_size(Vec2::new(11.0, 22.0), Sense::click());
                            if dresp.hovered() {
                                ui.painter().rect_filled(dr, 2.0, t.bg_hover);
                            }
                            icons::draw(ui.painter(), Icon::ChevronDown, Rect::from_center_size(dr.center(), Vec2::splat(8.0)), t.icon_muted);
                            (mresp, dresp)
                        }).inner;
                        if fill_main.on_hover_text("Apply Fill Color").clicked() {
                            apply_bg = Some(Some(self.last_fill_rgb));
                        }
                        let fill_drop_pos = fill_drop.rect.left_bottom();
                        if fill_drop.on_hover_text("Fill Color Palette").clicked() {
                            self.fill_palette_open = if self.fill_palette_open.is_some() {
                                None
                            } else {
                                Some(fill_drop_pos)
                            };
                            self.fg_palette_open = None;
                            self.paste_menu_open = None;
                            self.autosum_menu_open = None;
                        }
                        // Font Color split with live color bar
                        let (fg_main, fg_drop) = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (mr, mresp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                            if mresp.hovered() {
                                ui.painter().rect_filled(mr, 2.0, t.bg_hover);
                            }
                            ui.painter().text(
                                Pos2::new(mr.center().x, mr.top() + 8.5),
                                Align2::CENTER_CENTER,
                                "A",
                                cell_font_id(11.5, true, false),
                                t.text_primary,
                            );
                            let [fr, fg, fb] = st.fg_rgb.unwrap_or(self.last_fg_rgb);
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(mr.left() + 3.0, mr.bottom() - 5.0),
                                    Pos2::new(mr.right() - 3.0, mr.bottom() - 2.0),
                                ),
                                0.5,
                                Color32::from_rgb(fr, fg, fb),
                            );
                            let (dr, dresp) = ui.allocate_exact_size(Vec2::new(11.0, 22.0), Sense::click());
                            if dresp.hovered() {
                                ui.painter().rect_filled(dr, 2.0, t.bg_hover);
                            }
                            icons::draw(ui.painter(), Icon::ChevronDown, Rect::from_center_size(dr.center(), Vec2::splat(8.0)), t.icon_muted);
                            (mresp, dresp)
                        }).inner;
                        if fg_main.on_hover_text("Apply Font Color").clicked() {
                            apply_fg = Some(Some(self.last_fg_rgb));
                        }
                        let fg_drop_pos = fg_drop.rect.left_bottom();
                        if fg_drop.on_hover_text("Font Color Palette").clicked() {
                            self.fg_palette_open = if self.fg_palette_open.is_some() {
                                None
                            } else {
                                Some(fg_drop_pos)
                            };
                            self.fill_palette_open = None;
                            self.paste_menu_open = None;
                            self.autosum_menu_open = None;
                        }
                    });
                });
            });
            if font_launch {
                fired = Some("home.format_cells");
            }

            // 3. Alignment group (with dialog launcher)
            let (_, align_launch) = widgets::ribbon_group_launched(ui, &t, "Alignment", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignTop, 20.0, st.valign == VAlign::Top)
                            .on_hover_text("Align Top")
                            .clicked()
                        {
                            st.valign = VAlign::Top;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignMid, 20.0, st.valign == VAlign::Middle)
                            .on_hover_text("Align Middle")
                            .clicked()
                        {
                            st.valign = VAlign::Middle;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignBot, 20.0, st.valign == VAlign::Bottom)
                            .on_hover_text("Align Bottom")
                            .clicked()
                        {
                            st.valign = VAlign::Bottom;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "Wrap", 38.0, st.wrap_text).clicked() {
                            st.wrap_text = !st.wrap_text;
                            style_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignLeft, 20.0, st.align == HAlign::Left)
                            .on_hover_text("Align Left")
                            .clicked()
                        {
                            st.align = HAlign::Left;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignCenter, 20.0, st.align == HAlign::Center)
                            .on_hover_text("Align Center")
                            .clicked()
                        {
                            st.align = HAlign::Center;
                            style_dirty = true;
                        }
                        if widgets::mini_icon_btn(ui, &t, Icon::AlignRight, 20.0, st.align == HAlign::Right)
                            .on_hover_text("Align Right")
                            .clicked()
                        {
                            st.align = HAlign::Right;
                            style_dirty = true;
                        }
                        let merged_here = self.model.merged_ranges.contains(&self.selection.bounds());
                        if widgets::toggle_button(ui, &t, Icon::Merge, "Merge", 58.0, merged_here)
                            .on_hover_text("Merge & Center selected range")
                            .clicked()
                        {
                            fired = Some("home.merge_center");
                        }
                    });
                });
            });
            if align_launch {
                fired = Some("home.format_cells");
            }

            // 4. Number group (with dialog launcher)
            let (_, num_launch) = widgets::ribbon_group_launched(ui, &t, "Number", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(4.0);
                    let fmt_label = match st.num_fmt {
                        NumberFmt::General => "General",
                        NumberFmt::Number2 => "Number",
                        NumberFmt::Currency => "Currency",
                        NumberFmt::Percent => "Percent",
                        NumberFmt::Date => "Date",
                        NumberFmt::Text => "Text",
                    };
                    egui::ComboBox::from_id_salt("home_num_fmt")
                        .width(108.0)
                        .selected_text(egui::RichText::new(fmt_label).size(11.0))
                        .show_ui(ui, |ui| {
                            for (val, name) in [
                                (NumberFmt::General, "General"),
                                (NumberFmt::Number2, "Number"),
                                (NumberFmt::Currency, "Currency"),
                                (NumberFmt::Percent, "Percent"),
                                (NumberFmt::Date, "Date"),
                                (NumberFmt::Text, "Text"),
                            ] {
                                if ui.selectable_value(&mut st.num_fmt, val, name).changed() {
                                    style_dirty = true;
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if widgets::mini_btn(ui, &t, "$", 20.0, st.num_fmt == NumberFmt::Currency).clicked() {
                            st.num_fmt = NumberFmt::Currency;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, "%", 20.0, st.num_fmt == NumberFmt::Percent).clicked() {
                            st.num_fmt = NumberFmt::Percent;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ",", 19.0, st.thousands)
                            .on_hover_text("Thousands Separator")
                            .clicked()
                        {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            st.thousands = !st.thousands;
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ".0+", 24.0, false).clicked() {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            let d = if st.decimals == 0 { 2 } else { st.decimals };
                            st.decimals = (d + 1).min(6);
                            style_dirty = true;
                        }
                        if widgets::mini_btn(ui, &t, ".0-", 24.0, false).clicked() {
                            if st.num_fmt == NumberFmt::General {
                                st.num_fmt = NumberFmt::Number2;
                            }
                            let d = if st.decimals == 0 { 2 } else { st.decimals };
                            st.decimals = d.saturating_sub(1).max(1);
                            style_dirty = true;
                        }
                    });
                });
            });
            if num_launch {
                fired = Some("home.format_cells");
            }

            // 5. Styles group (3 tight 22px rows = 66px exact fit inside 92px ribbon)
            widgets::ribbon_group(ui, &t, "Styles", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if widgets::small_button(ui, &t, Icon::CondFmt, "Cond Fmt", 76.0)
                        .on_hover_text("Conditional Formatting Rules")
                        .clicked()
                    {
                        fired = Some("home.cond_format");
                    }
                    if widgets::small_button(ui, &t, Icon::Table, "Table", 76.0)
                        .on_hover_text("Format as Table")
                        .clicked()
                    {
                        fired = Some("home.table_style");
                    }
                    if widgets::small_button(ui, &t, Icon::StylePreset, "Cell Style", 76.0)
                        .on_hover_text("Cycle Cell Style Preset")
                        .clicked()
                    {
                        fired = Some("home.cell_style");
                    }
                });
            });

            // 6. Cells group
            widgets::ribbon_group(ui, &t, "Cells", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(6.0);
                    if widgets::small_button(ui, &t, Icon::RowInsert, "Insert", 58.0).clicked() {
                        fired = Some("home.insert_row");
                    }
                    if widgets::small_button(ui, &t, Icon::Trash, "Delete", 58.0).clicked() {
                        fired = Some("home.delete_row");
                    }
                });
                if widgets::big_button(ui, &t, Icon::Palette, "Format", false).clicked() {
                    fired = Some("home.format_cells");
                }
            });

            // 7. Editing group
            widgets::ribbon_group(ui, &t, "Editing", |ui| {
                let (m_r, d_r) = widgets::split_button(ui, &t, Icon::Sum, "AutoSum");
                if m_r.on_hover_text("Insert SUM formula").clicked() {
                    fired = Some("home.autosum");
                    close_popovers = true;
                }
                let d_r_pos = d_r.rect.left_bottom();
                if d_r.on_hover_text("More functions").clicked() {
                    self.autosum_menu_open = if self.autosum_menu_open.is_some() {
                        None
                    } else {
                        Some(d_r_pos)
                    };
                    self.fill_palette_open = None;
                    self.fg_palette_open = None;
                    self.paste_menu_open = None;
                }
                if widgets::big_button(ui, &t, Icon::Search, "Find", false).clicked() {
                    fired = Some("home.find");
                }
                if widgets::big_button(ui, &t, Icon::Clear, "Clear", false).clicked() {
                    fired = Some("home.clear");
                }
            });
        });

        // Floating swatch palettes & split menus
        const SWATCHES: &[[u8; 3]] = &[
            [0x1B, 0x20, 0x28], [0x5B, 0x65, 0x73], [0x0E, 0x6E, 0x48], [0x1D, 0x5F, 0xA8],
            [0xB3, 0x26, 0x1E], [0x9E, 0x62, 0x00], [0xD8, 0xF3, 0xE6], [0xDC, 0xEA, 0xFB],
            [0xFF, 0xF3, 0xCD], [0xFD, 0xE2, 0xE1], [0xE4, 0xE9, 0xF0], [0xFF, 0xFF, 0xFF],
        ];
        if let Some(pos) = self.fill_palette_open {
            egui::Area::new(egui::Id::new("fill_palette_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(6)).show(ui, |ui| {
                        ui.label(egui::RichText::new("Fill Color").size(10.5).color(t.text_secondary));
                        for chunk in SWATCHES.chunks(6) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &rgb in chunk {
                                    let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().rect_filled(sr, 2.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                                    ui.painter().rect_stroke(sr, 2.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                                    if sresp.clicked() {
                                        self.last_fill_rgb = rgb;
                                        apply_bg = Some(Some(rgb));
                                        close_popovers = true;
                                    }
                                }
                            });
                        }
                        if ui.small_button("No Fill").clicked() {
                            apply_bg = Some(None);
                            close_popovers = true;
                        }
                    });
                });
        }
        if let Some(pos) = self.fg_palette_open {
            egui::Area::new(egui::Id::new("fg_palette_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(6)).show(ui, |ui| {
                        ui.label(egui::RichText::new("Font Color").size(10.5).color(t.text_secondary));
                        for chunk in SWATCHES.chunks(6) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &rgb in chunk {
                                    let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().rect_filled(sr, 2.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                                    ui.painter().rect_stroke(sr, 2.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                                    if sresp.clicked() {
                                        self.last_fg_rgb = rgb;
                                        apply_fg = Some(Some(rgb));
                                        close_popovers = true;
                                    }
                                }
                            });
                        }
                        if ui.small_button("Automatic").clicked() {
                            apply_fg = Some(None);
                            close_popovers = true;
                        }
                    });
                });
        }
        if let Some(pos) = self.paste_menu_open {
            egui::Area::new(egui::Id::new("paste_menu_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(4)).show(ui, |ui| {
                        ui.set_min_width(130.0);
                        for (lbl, mode) in [
                            ("Paste Values", PasteMode::Values),
                            ("Paste Formulas", PasteMode::Formulas),
                            ("Paste Formatting", PasteMode::Formatting),
                        ] {
                            if ui.selectable_label(false, lbl).clicked() {
                                let (rows, cols) = self.model.paste_range_mode(ar, ac, mode);
                                self.sync_formula_bar();
                                self.model.status_msg = format!("{lbl} ({rows}x{cols})");
                                close_popovers = true;
                            }
                        }
                    });
                });
        }
        if let Some(pos) = self.autosum_menu_open {
            egui::Area::new(egui::Id::new("autosum_menu_pop"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    Frame::new().fill(t.bg_card).stroke(Stroke::new(1.0, t.border)).corner_radius(3.0).inner_margin(Margin::same(4)).show(ui, |ui| {
                        ui.set_min_width(110.0);
                        for fn_name in ["SUM", "AVERAGE", "COUNT", "MIN", "MAX"] {
                            if ui.selectable_label(false, fn_name).clicked() {
                                let col_l = col_index_to_label(ac).unwrap_or_else(|_| "A".to_owned());
                                let formula = format!("={fn_name}({col_l}1:{col_l}{})", ar.saturating_sub(1).max(1));
                                self.model.set_cell_raw(ar, ac, &formula);
                                self.sync_formula_bar();
                                self.model.status_msg = format!("Inserted {formula}");
                                close_popovers = true;
                            }
                        }
                    });
                });
        }

        if let Some(bg) = apply_bg {
            st.bg_rgb = bg;
            style_dirty = true;
        }
        if let Some(fg) = apply_fg {
            st.fg_rgb = fg;
            style_dirty = true;
        }
        if style_dirty {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    self.model.set_style(r, c, st);
                }
            }
        }
        if close_popovers {
            self.fill_palette_open = None;
            self.fg_palette_open = None;
            self.paste_menu_open = None;
            self.autosum_menu_open = None;
        }
        if let Some(cmd) = fired {
            let _ = self.run_command(ctx, cmd, "");
        }
    }

    fn draw_grid(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens;
        let rect = ui.max_rect();
        self.last_grid_rect = rect;
        let resp = ui.allocate_rect(rect, Sense::click());
        let painter = ui.painter_at(rect);

        let rh_w = if self.show_headers { ROW_HEADER_W } else { 0.0 };
        let ch_h = if self.show_headers { COL_HEADER_H } else { 0.0 };
        let z = self.zoom.clamp(0.5, 2.0);
        let grid_origin = Pos2::new(rect.left() + rh_w, rect.top() + ch_h);
        let grid_w = (rect.width() - rh_w).max(1.0);
        let grid_h = (rect.height() - ch_h).max(1.0);

        // Mouse wheel scroll
        if resp.hovered() || ui.rect_contains_pointer(rect) {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            self.scroll_y = (self.scroll_y - delta.y / z).max(0.0);
            self.scroll_x = (self.scroll_x - delta.x / z).max(0.0);
        }

        let vis_w = (grid_w / z) as u64 + 1;
        let vis_h = (grid_h / z) as u64 + 1;
        let Some((r_first, r_last)) = self.rows.visible_range(self.scroll_y as u64, vis_h) else {
            return;
        };
        let Some((c_first, c_last)) = self.cols.visible_range(self.scroll_x as u64, vis_w) else {
            return;
        };

        // Background
        painter.rect_filled(rect, 0.0, t.bg_grid);
        if self.show_headers {
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), ch_h)), 0.0, t.bg_header);
            painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rh_w, rect.height())), 0.0, t.bg_header);
        }

        let font = FontId::proportional((11.5 * z).clamp(9.0, 20.0));
        let hfont = FontId::proportional((10.5 * z).clamp(8.5, 16.0));

        let (r0, c0, r1, c1) = self.selection.bounds();
        let mut filter_click_hit: Option<(u32, Pos2)> = None;

        // Rows, gridlines, active row highlight, and cell values
        let mut screen_row_offset = 0.0f32;
        for row in r_first..=r_last {
            if self.filter_active && self.model.is_row_hidden_by_filter(row) {
                continue;
            }
            let rh = self.rows.size_of(row) as f32 * z;
            let ry = if self.filter_active && !self.model.column_filters.is_empty() {
                let y = grid_origin.y + screen_row_offset;
                screen_row_offset += rh;
                y
            } else {
                grid_origin.y + (self.rows.offset_of(row) as f32 - self.scroll_y) * z
            };
            if ry > rect.bottom() {
                break;
            }
            if self.show_gridlines {
                painter.line_segment(
                    [Pos2::new(rect.left(), ry + rh), Pos2::new(rect.right(), ry + rh)],
                    Stroke::new(1.0, t.grid_line),
                );
            }
            if self.show_headers {
                let active_r = row >= r0 && row <= r1;
                if active_r {
                    let hr = Rect::from_min_size(Pos2::new(rect.left(), ry), Vec2::new(rh_w, rh));
                    painter.rect_filled(hr, 0.0, t.bg_active);
                    painter.line_segment(
                        [Pos2::new(grid_origin.x - 1.0, ry), Pos2::new(grid_origin.x - 1.0, ry + rh)],
                        Stroke::new(2.0, t.accent),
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
                let cx = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
                let cw = self.cols.size_of(col) as f32 * z;
                if cx > rect.right() {
                    break;
                }
                let st = self.model.style_of(row, col);
                let cell_rect = Rect::from_min_size(Pos2::new(cx, ry), Vec2::new(cw, rh));
                let cond_hit = self.model.eval_cond_format(row, col);
                let cond_bg = cond_hit
                    .and_then(|p| p.bg_rgb())
                    .map(|[br, bg, bb]| Color32::from_rgb(br, bg, bb));
                if let Some(bg) = cond_bg.or_else(|| st.bg_rgb.map(|[br, bg, bb]| Color32::from_rgb(br, bg, bb))) {
                    painter.rect_filled(cell_rect, 0.0, bg);
                }
                match st.border {
                    BorderPreset::None => {}
                    BorderPreset::All => {
                        painter.rect_stroke(cell_rect, 0.0, Stroke::new(1.0, Color32::from_rgb(0x88, 0x92, 0xA0)), egui::StrokeKind::Inside);
                    }
                    BorderPreset::Bottom => {
                        painter.line_segment(
                            [Pos2::new(cx, ry + rh), Pos2::new(cx + cw, ry + rh)],
                            Stroke::new(1.5, t.text_grid),
                        );
                    }
                    BorderPreset::ThickBox => {
                        painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0, t.text_grid), egui::StrokeKind::Inside);
                    }
                }
                let disp = if self.show_formulas {
                    self.model.raw_of(row, col).to_owned()
                } else {
                    self.model.display_styled(row, col)
                };
                if !disp.is_empty() {
                    let clip = Rect::from_min_size(Pos2::new(cx + 4.0, ry), Vec2::new((cw - 8.0).max(1.0), rh));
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
                        .unwrap_or_else(|| {
                            st.fg_rgb
                                .map(|[fr, fg, fb]| Color32::from_rgb(fr, fg, fb))
                                .unwrap_or(t.text_grid)
                        });
                    let (tx, align) = match st.align {
                        HAlign::Left => (cx + 6.0, Align2::LEFT_CENTER),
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
                    let galley = cp.text(Pos2::new(tx, ry + rh * 0.5), align, disp, f, fg);
                    if st.underline {
                        cp.line_segment(
                            [Pos2::new(galley.left(), galley.bottom()), Pos2::new(galley.right(), galley.bottom())],
                            Stroke::new(1.0, fg),
                        );
                    }
                }
                if self.model.is_valid_cell(row, col).is_err() {
                    let dot = Pos2::new(cell_rect.right() - 4.0, cell_rect.top() + 4.0);
                    painter.circle_filled(dot, 2.5, t.danger);
                }
                if self.model.trace_precedents.contains(&(row, col)) {
                    painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0, Color32::from_rgb(0x2F, 0x7A, 0xB8)), egui::StrokeKind::Inside);
                } else if self.model.trace_dependents.contains(&(row, col)) {
                    painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0, Color32::from_rgb(0xC8, 0x8A, 0x1E)), egui::StrokeKind::Inside);
                }
                if self.model.comments.contains_key(&(row, col)) {
                    let tri = vec![
                        Pos2::new(cell_rect.right() - 7.0, cell_rect.top()),
                        Pos2::new(cell_rect.right(), cell_rect.top()),
                        Pos2::new(cell_rect.right(), cell_rect.top() + 7.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(tri, Color32::from_rgb(0xC8, 0x8A, 0x1E), Stroke::NONE));
                }
                if let Some(&checked) = self.model.checkboxes.get(&(row, col)) {
                    let box_r = Rect::from_center_size(cell_rect.center(), Vec2::splat((13.0 * z).clamp(9.0, 18.0)));
                    painter.rect_filled(box_r, 2.0, if checked { t.accent } else { Color32::WHITE });
                    painter.rect_stroke(box_r, 2.0, Stroke::new(1.2, if checked { t.accent } else { Color32::from_rgb(0x6C, 0x75, 0x82) }), egui::StrokeKind::Inside);
                    if checked {
                        painter.line(
                            vec![
                                Pos2::new(box_r.left() + 3.0, box_r.center().y),
                                Pos2::new(box_r.center().x - 0.5, box_r.bottom() - 3.0),
                                Pos2::new(box_r.right() - 2.5, box_r.top() + 3.0),
                            ],
                            Stroke::new(1.6, Color32::WHITE),
                        );
                    }
                }
                if let Some(series) = self.model.sparklines.get(&(row, col)) {
                    if !series.is_empty() {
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
                }
                if self.model.hyperlinks.contains_key(&(row, col)) {
                    painter.line_segment(
                        [Pos2::new(cell_rect.left() + 5.0, cell_rect.bottom() - 4.0), Pos2::new(cell_rect.right() - 5.0, cell_rect.bottom() - 4.0)],
                        Stroke::new(1.0, Color32::from_rgb(0x2F, 0x7A, 0xB8)),
                    );
                }
                // AutoFilter dropdown chevron in header row 1
                if self.filter_active && row == 1 && col <= 12 {
                    let fb = Rect::from_min_size(
                        Pos2::new(cell_rect.right() - 15.0, cell_rect.top() + 3.0),
                        Vec2::new(13.0, (cell_rect.height() - 6.0).max(10.0)),
                    );
                    let is_filtered = self.model.column_filters.contains_key(&col);
                    painter.rect_filled(fb, 2.0, if is_filtered { t.accent } else { t.bg_header });
                    painter.rect_stroke(fb, 2.0, Stroke::new(1.0, if is_filtered { t.accent } else { t.border }), egui::StrokeKind::Inside);
                    icons::draw(
                        &painter,
                        Icon::ChevronDown,
                        fb.shrink(2.0),
                        if is_filtered { t.text_on_accent } else { t.icon_primary },
                    );
                    if resp.clicked() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            if fb.expand(3.0).contains(p) {
                                filter_click_hit = Some((col, fb.left_bottom()));
                            }
                        }
                    }
                }
            }
        }
        if let Some(hit) = filter_click_hit {
            self.commit_edit(Some(ui.ctx()), 0, 0);
            self.filter_menu_col = if self.filter_menu_col.map(|x| x.0) == Some(hit.0) {
                None
            } else {
                Some(hit)
            };
        }

        // Vertical lines & column headers
        for col in c_first..=c_last {
            let cx = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
            let cw = self.cols.size_of(col) as f32 * z;
            if cx > rect.right() {
                break;
            }
            if self.show_gridlines {
                painter.line_segment(
                    [Pos2::new(cx + cw, rect.top()), Pos2::new(cx + cw, rect.bottom())],
                    Stroke::new(1.0, t.grid_line),
                );
            }
            if self.show_headers {
                let active_c = col >= c0 && col <= c1;
                if active_c {
                    let hc = Rect::from_min_size(Pos2::new(cx, rect.top()), Vec2::new(cw, ch_h));
                    painter.rect_filled(hc, 0.0, t.bg_active);
                    painter.line_segment(
                        [Pos2::new(cx, grid_origin.y - 1.0), Pos2::new(cx + cw, grid_origin.y - 1.0)],
                        Stroke::new(2.0, t.accent),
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

        if self.show_headers {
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
                Stroke::new(1.0, t.border),
            );
            painter.line_segment(
                [Pos2::new(grid_origin.x, rect.top()), Pos2::new(grid_origin.x, rect.bottom())],
                Stroke::new(1.0, t.border),
            );
        }

        // Selection box
        let sx = grid_origin.x + (self.cols.offset_of(c0) as f32 - self.scroll_x) * z;
        let sy = grid_origin.y + (self.rows.offset_of(r0) as f32 - self.scroll_y) * z;
        let sw = (self.cols.offset_of(c1) + u64::from(self.cols.size_of(c1)) - self.cols.offset_of(c0)) as f32 * z;
        let sh = (self.rows.offset_of(r1) + u64::from(self.rows.size_of(r1)) - self.rows.offset_of(r0)) as f32 * z;
        let sel_rect = Rect::from_min_size(Pos2::new(sx, sy), Vec2::new(sw, sh));
        let fill_handle = Rect::from_center_size(Pos2::new(sel_rect.right(), sel_rect.bottom()), Vec2::splat(7.0));
        if sel_rect.right() > grid_origin.x && sel_rect.bottom() > grid_origin.y {
            painter.rect_filled(sel_rect, 0.0, t.accent_soft);
            painter.rect_stroke(sel_rect, 0.0, Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
            painter.rect_filled(fill_handle, 0.0, t.accent);
        }

        // Visual Print Area outline
        if let Some((pr0, pc0, pr1, pc1)) = self.model.print_area {
            let px = grid_origin.x + (self.cols.offset_of(pc0) as f32 - self.scroll_x) * z;
            let py = grid_origin.y + (self.rows.offset_of(pr0) as f32 - self.scroll_y) * z;
            let pw = (self.cols.offset_of(pc1) + u64::from(self.cols.size_of(pc1)) - self.cols.offset_of(pc0)) as f32 * z;
            let ph = (self.rows.offset_of(pr1) + u64::from(self.rows.size_of(pr1)) - self.rows.offset_of(pr0)) as f32 * z;
            painter.rect_stroke(
                Rect::from_min_size(Pos2::new(px, py), Vec2::new(pw, ph)),
                0.0,
                Stroke::new(1.5, Color32::from_rgb(0x2F, 0x7A, 0xB8)),
                egui::StrokeKind::Inside,
            );
        }

        // Real split-scroll Freeze Panes (pins row 1 & column A over scrolled grid)
        if self.freeze_panes {
            let fy_h = self.rows.size_of(1) as f32 * z;
            let fx_w = self.cols.size_of(1) as f32 * z;
            let fy = grid_origin.y + fy_h;
            let fx = grid_origin.x + fx_w;
            // Pin row 1 across visible columns
            let row1_band = Rect::from_min_max(Pos2::new(rect.left(), grid_origin.y), Pos2::new(rect.right(), fy));
            painter.rect_filled(row1_band, 0.0, t.bg_grid);
            if self.show_headers {
                painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), grid_origin.y), Vec2::new(rh_w, fy_h)), 0.0, t.bg_header);
                painter.text(Pos2::new(rect.left() + rh_w * 0.5, grid_origin.y + fy_h * 0.5), Align2::CENTER_CENTER, "1", hfont.clone(), t.text_secondary);
            }
            for col in c_first..=c_last {
                let cx = grid_origin.x + (self.cols.offset_of(col) as f32 - self.scroll_x) * z;
                let cw = self.cols.size_of(col) as f32 * z;
                if cx > rect.right() { break; }
                let cr = Rect::from_min_size(Pos2::new(cx, grid_origin.y), Vec2::new(cw, fy_h));
                if self.show_gridlines {
                    painter.rect_stroke(cr, 0.0, Stroke::new(1.0, t.grid_line), egui::StrokeKind::Inside);
                }
                let txt = self.model.display_styled(1, col);
                if !txt.is_empty() {
                    let cp = painter.with_clip_rect(cr.shrink2(Vec2::new(4.0, 0.0)));
                    cp.text(Pos2::new(cx + 6.0, cr.center().y), Align2::LEFT_CENTER, txt, cell_font_id(11.5 * z, true, false), t.text_grid);
                }
            }
            // Pin column A across visible rows
            let col1_band = Rect::from_min_max(Pos2::new(grid_origin.x, grid_origin.y), Pos2::new(fx, rect.bottom()));
            painter.rect_filled(col1_band, 0.0, t.bg_grid);
            for row in r_first..=r_last {
                if self.filter_active && self.model.is_row_hidden_by_filter(row) {
                    continue;
                }
                let rh = self.rows.size_of(row) as f32 * z;
                let ry = grid_origin.y + (self.rows.offset_of(row) as f32 - self.scroll_y) * z;
                if ry < fy - 1.0 || ry > rect.bottom() { continue; }
                let cr = Rect::from_min_size(Pos2::new(grid_origin.x, ry), Vec2::new(fx_w, rh));
                if self.show_gridlines {
                    painter.rect_stroke(cr, 0.0, Stroke::new(1.0, t.grid_line), egui::StrokeKind::Inside);
                }
                let txt = self.model.display_styled(row, 1);
                if !txt.is_empty() {
                    let cp = painter.with_clip_rect(cr.shrink2(Vec2::new(4.0, 0.0)));
                    cp.text(Pos2::new(grid_origin.x + 6.0, cr.center().y), Align2::LEFT_CENTER, txt, font.clone(), t.text_grid);
                }
            }
            // Frozen A1 corner cell & pinned column A header
            if self.show_headers {
                let col_a_hdr = Rect::from_min_size(Pos2::new(grid_origin.x, rect.top()), Vec2::new(fx_w, ch_h));
                painter.rect_filled(col_a_hdr, 0.0, t.bg_header);
                painter.text(col_a_hdr.center(), Align2::CENTER_CENTER, "A", hfont.clone(), t.text_secondary);
            }
            let a1_r = Rect::from_min_size(grid_origin, Vec2::new(fx_w, fy_h));
            painter.rect_filled(a1_r, 0.0, t.bg_grid);
            if self.show_gridlines {
                painter.rect_stroke(a1_r, 0.0, Stroke::new(1.0, t.grid_line), egui::StrokeKind::Inside);
            }
            let a1_txt = self.model.display_styled(1, 1);
            if !a1_txt.is_empty() {
                let cp = painter.with_clip_rect(a1_r.shrink2(Vec2::new(4.0, 0.0)));
                cp.text(Pos2::new(a1_r.left() + 6.0, a1_r.center().y), Align2::LEFT_CENTER, a1_txt, cell_font_id(11.5 * z, true, false), t.text_grid);
            }
            painter.line_segment([Pos2::new(rect.left(), fy), Pos2::new(rect.right(), fy)], Stroke::new(2.0, Color32::from_rgb(0x4A, 0x54, 0x62)));
            painter.line_segment([Pos2::new(fx, rect.top()), Pos2::new(fx, rect.bottom())], Stroke::new(2.0, Color32::from_rgb(0x4A, 0x54, 0x62)));
        }

        // Vector Trace Precedents / Dependents arrows
        if let Some((or, oc)) = self.model.trace_origin {
            let cell_center = |rr: u32, cc: u32| -> Pos2 {
                let x = grid_origin.x + (self.cols.offset_of(cc) as f32 + self.cols.size_of(cc) as f32 * 0.5 - self.scroll_x) * z;
                let y = grid_origin.y + (self.rows.offset_of(rr) as f32 + self.rows.size_of(rr) as f32 * 0.5 - self.scroll_y) * z;
                Pos2::new(x, y)
            };
            let draw_arrow = |from: Pos2, to: Pos2, color: Color32| {
                painter.circle_filled(from, 3.5, color);
                painter.line_segment([from, to], Stroke::new(1.8, color));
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
            for &(pr, pc) in &self.model.trace_precedents {
                draw_arrow(cell_center(pr, pc), origin_pt, t.icon_blue);
            }
            for &(dr, dc) in &self.model.trace_dependents {
                draw_arrow(origin_pt, cell_center(dr, dc), t.accent);
            }
        }

        // Ink overlay strokes (Draw tab)
        for stroke_pts in &self.model.ink_strokes {
            if stroke_pts.len() >= 2 {
                let pts: Vec<Pos2> = stroke_pts.iter().map(|&(dx, dy)| Pos2::new(grid_origin.x + dx, grid_origin.y + dy)).collect();
                painter.line(pts, Stroke::new(2.2, t.accent));
            }
        }

        // Inline cell editor (single source of truth via `self.editor`)
        // Strictly hidden behind any blocking overlay, outside grid bounds, or under Freeze Panes.
        let show_inline = match self.editor.as_ref() {
            Some(ed) => {
                let er = self.cell_screen_rect(ed.cell.0, ed.cell.1);
                !ed.from_formula_bar
                    && !self.has_blocking_overlay()
                    && er.right() > grid_origin.x
                    && er.bottom() > grid_origin.y
                    && er.left() < rect.right()
                    && er.top() < rect.bottom()
                    && !self.is_cell_hidden_by_freeze(ed.cell.0, ed.cell.1, grid_origin, er)
            }
            None => false,
        };
        if show_inline {
            let ed_cell = self.editor.as_ref().map(|e| e.cell).unwrap_or((1, 1));
            let cell_rect = self.cell_screen_rect(ed_cell.0, ed_cell.1);
            let row_h = (DEFAULT_ROW_H as f32 * z).max(18.0);
            let font_sz = (11.5 * z).clamp(9.0, 20.0);
            let ed_text_w = self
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
            // Match Excel: never bleed into neighbor cell while text fits inside the cell.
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
            if self.freeze_panes {
                let fy = grid_origin.y + self.rows.size_of(1) as f32 * z;
                let fx = grid_origin.x + self.cols.size_of(1) as f32 * z;
                if ed_cell.0 > 1 {
                    clip.min.y = clip.min.y.max(fy);
                }
                if ed_cell.1 > 1 {
                    clip.min.x = clip.min.x.max(fx);
                }
            }
            if let Some(ed) = self.editor.as_mut() {
                let input_id = egui::Id::new("inline_cell_editor_input");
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
                                    // If user typed right after F2/double-click on the first frame of the new
                                    // widget (before egui registers its interact rect and accepts focus), capture
                                    // those events once (never when seeded_this_frame already consumed them).
                                    if !was_seeded && !has_focus_after && !out.response.changed() {
                                        let early = ui.input(|i| {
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
                                        });
                                        if !early.is_empty() {
                                            ed.text.push_str(&early);
                                        }
                                    }
                                    out.response.request_focus();
                                    let end = egui::text::CCursor::new(ed.text.chars().count());
                                    out.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                                    out.state.store(ui.ctx(), input_id);
                                    ed.request_focus = false;
                                }
                                ed.seeded_this_frame = false;
                            });
                    });
            }
        }

        // Interactive vertical and horizontal scrollbars along right and bottom edges of the grid
        let sb = 8.0;
        let max_scroll_r = self.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(50).max(60);
        let max_scroll_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(20).max(24);
        let content_h = (self.rows.offset_of(max_scroll_r) as f32 + 200.0).max(grid_h / z + 1.0);
        let content_w = (self.cols.offset_of(max_scroll_c) as f32 + 200.0).max(grid_w / z + 1.0);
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
        let v_pos = (self.scroll_y / max_sy).clamp(0.0, 1.0);
        let v_ty = v_track.top() + (v_track.height() - v_th).max(0.0) * v_pos;
        let v_thumb = Rect::from_min_size(Pos2::new(v_track.left() + 1.5, v_ty + 1.0), Vec2::new(sb - 3.0, (v_th - 2.0).max(8.0)));

        let h_frac = ((grid_w / z) / content_w).clamp(0.12, 1.0);
        let h_tw = (h_track.width() * h_frac).max(28.0);
        let h_pos = (self.scroll_x / max_sx).clamp(0.0, 1.0);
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
                        self.scrolling_v = Some((pos.y, self.scroll_y));
                    } else {
                        let f = ((pos.y - v_track.top() - v_th * 0.5) / (v_track.height() - v_th).max(1.0)).clamp(0.0, 1.0);
                        self.scroll_y = f * max_sy;
                    }
                } else if h_track.contains(pos) {
                    consumed_by_scrollbar = true;
                    if h_thumb.expand(2.0).contains(pos) {
                        self.scrolling_h = Some((pos.x, self.scroll_x));
                    } else {
                        let f = ((pos.x - h_track.left() - h_tw * 0.5) / (h_track.width() - h_tw).max(1.0)).clamp(0.0, 1.0);
                        self.scroll_x = f * max_sx;
                    }
                }
            }
        }
        if ptr_down {
            if let Some(pos) = ptr_pos {
                if let Some((start_y, orig_sy)) = self.scrolling_v {
                    consumed_by_scrollbar = true;
                    let dy = pos.y - start_y;
                    let travel = (v_track.height() - v_th).max(1.0);
                    self.scroll_y = (orig_sy + (dy / travel) * max_sy).clamp(0.0, max_sy);
                } else if let Some((start_x, orig_sx)) = self.scrolling_h {
                    consumed_by_scrollbar = true;
                    let dx = pos.x - start_x;
                    let travel = (h_track.width() - h_tw).max(1.0);
                    self.scroll_x = (orig_sx + (dx / travel) * max_sx).clamp(0.0, max_sx);
                }
            }
        }
        if ptr_released {
            self.scrolling_v = None;
            self.scrolling_h = None;
        }

        painter.rect_filled(v_track, 0.0, t.bg_header);
        painter.rect_filled(h_track, 0.0, t.bg_header);
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.right() - sb, rect.bottom() - sb), rect.max),
            0.0,
            t.bg_header,
        );
        if v_track.height() > 16.0 {
            let col = if self.scrolling_v.is_some() { t.accent } else { t.icon_muted };
            painter.rect_filled(v_thumb, 3.0, col);
        }
        if h_track.width() > 16.0 {
            let col = if self.scrolling_h.is_some() { t.accent } else { t.icon_muted };
            painter.rect_filled(h_thumb, 3.0, col);
        }

        // Fill-handle & header resize drag handling
        if ptr_pressed && !consumed_by_scrollbar {
            if let Some(pos) = ptr_pos {
                if fill_handle.expand(4.0).contains(pos) {
                    self.fill_dragging = true;
                    self.fill_target = None;
                } else if self.show_headers && pos.x >= rect.left() && pos.x <= grid_origin.x && pos.y >= rect.top() && pos.y <= grid_origin.y {
                    let max_r = self.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
                    let max_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
                    self.selection = Selection::range(1, 1, max_r, max_c);
                } else if self.show_headers && pos.y >= rect.top() && pos.y <= grid_origin.y && pos.x > grid_origin.x {
                    for col in c_first..=c_last {
                        let edge = grid_origin.x + (self.cols.offset_of(col) + u64::from(self.cols.size_of(col))) as f32 * z - self.scroll_x * z;
                        if (pos.x - edge).abs() <= 5.0 {
                            self.resizing_col = Some((col, pos.x, self.cols.size_of(col)));
                            break;
                        }
                    }
                } else if self.show_headers && pos.x >= rect.left() && pos.x <= grid_origin.x && pos.y > grid_origin.y {
                    for row in r_first..=r_last {
                        let edge = grid_origin.y + (self.rows.offset_of(row) + u64::from(self.rows.size_of(row))) as f32 * z - self.scroll_y * z;
                        if (pos.y - edge).abs() <= 5.0 {
                            self.resizing_row = Some((row, pos.y, self.rows.size_of(row)));
                            break;
                        }
                    }
                } else if pos.x > grid_origin.x && pos.y > grid_origin.y && rect.contains(pos) {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        self.selecting_drag = true;
                        self.select_anchor = Some((row, col));
                    }
                }
            }
        }
        if ptr_down {
            if let Some(pos) = ptr_pos {
                if let Some((col, start_x, orig_w)) = self.resizing_col {
                    let nw = (orig_w as f32 + (pos.x - start_x) / z).round().clamp(36.0, 480.0) as u32;
                    self.cols.set_size(col, nw);
                } else if let Some((row, start_y, orig_h)) = self.resizing_row {
                    let nh = (orig_h as f32 + (pos.y - start_y) / z).round().clamp(16.0, 220.0) as u32;
                    self.rows.set_size(row, nh);
                } else if self.selecting_drag && pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(ar), Some(ac)) = (self.select_anchor, self.select_anchor.map(|x| x.1)) {
                        if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                            self.selection = Selection::range(ar.0, ac, row, col);
                        }
                    }
                } else if self.fill_dragging && pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(tr), Some(tc)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        self.fill_target = Some((tr, tc));
                        let end_r = tr.max(r1);
                        let end_c = tc.max(c1);
                        let fx = grid_origin.x + (self.cols.offset_of(c0) as f32 - self.scroll_x) * z;
                        let fy = grid_origin.y + (self.rows.offset_of(r0) as f32 - self.scroll_y) * z;
                        let fw = (self.cols.offset_of(end_c) + u64::from(self.cols.size_of(end_c)) - self.cols.offset_of(c0)) as f32 * z;
                        let fh = (self.rows.offset_of(end_r) + u64::from(self.rows.size_of(end_r)) - self.rows.offset_of(r0)) as f32 * z;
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
            self.resizing_col = None;
            self.resizing_row = None;
            self.selecting_drag = false;
            self.select_anchor = None;
            if self.fill_dragging {
                self.fill_dragging = false;
                if let Some((tr, tc)) = self.fill_target.take() {
                    let seed = self.model.raw_of(r0, c0).to_owned();
                    if tr > r1 && !seed.is_empty() {
                        let count = (tr - r1) as usize;
                        if let Ok(n) = seed.trim().parse::<f64>() {
                            let vals = ui_grid::autofill_numeric(&[n], count);
                            for (i, v) in vals.into_iter().enumerate() {
                                self.model.set_cell_raw(r1 + 1 + i as u32, c0, &format!("{v}"));
                            }
                        } else {
                            for rr in (r1 + 1)..=tr {
                                self.model.set_cell_raw(rr, c0, &seed);
                            }
                        }
                        self.selection = Selection::range(r0, c0, tr, c0);
                    } else if tc > c1 && !seed.is_empty() {
                        for cc in (c1 + 1)..=tc {
                            self.model.set_cell_raw(r0, cc, &seed);
                        }
                        self.selection = Selection::range(r0, c0, r0, tc);
                    }
                }
            }
        }

        // Right-click opens context menu (commits any active edit first)
        if resp.secondary_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.commit_edit(Some(ui.ctx()), 0, 0);
                if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        self.selection = Selection::range(row, col, row, col);
                    }
                }
                self.context_menu_pos = Some(pos);
            }
        }

        // Click / double-click / draw-mode handling
        if self.draw_mode == 1 && ptr_down {
            if let Some(pos) = ptr_pos {
                if pos.x > grid_origin.x && pos.y > grid_origin.y && rect.contains(pos) {
                    let rel = (pos.x - grid_origin.x, pos.y - grid_origin.y);
                    if ptr_pressed || self.model.ink_strokes.is_empty() {
                        self.model.ink_strokes.push(vec![rel]);
                    } else if let Some(last) = self.model.ink_strokes.last_mut() {
                        last.push(rel);
                    }
                }
            }
        }
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if self.show_headers && pos.y >= rect.top() && pos.y <= grid_origin.y && pos.x > grid_origin.x {
                    for col in c_first..=c_last {
                        let edge = grid_origin.x + (self.cols.offset_of(col) + u64::from(self.cols.size_of(col))) as f32 * z - self.scroll_x * z;
                        if (pos.x - edge).abs() <= 5.0 {
                            self.autofit_col(col);
                            break;
                        }
                    }
                } else if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        // Only enter edit mode on a true same-cell double-click (not fast A1 -> B1 clicks!).
                        if self.last_click_cell == Some((row, col)) {
                            self.begin_edit(Some(ui.ctx()), (row, col), None, false, false);
                        } else {
                            if let Some(ed_cell) = self.editor.as_ref().map(|e| e.cell) {
                                if ed_cell != (row, col) {
                                    self.commit_edit(Some(ui.ctx()), 0, 0);
                                }
                            }
                            self.selection = Selection::range(row, col, row, col);
                            self.last_click_cell = Some((row, col));
                        }
                    }
                }
            }
        }
        if resp.clicked() && self.draw_mode == 0 {
            self.context_menu_pos = None;
            if let Some(pos) = resp.interact_pointer_pos() {
                if pos.x > grid_origin.x && pos.y > grid_origin.y {
                    let gx = (self.scroll_x + (pos.x - grid_origin.x) / z) as u64;
                    let gy = (self.scroll_y + (pos.y - grid_origin.y) / z) as u64;
                    if let (Some(row), Some(col)) = (self.rows.hit_test(gy), self.cols.hit_test(gx)) {
                        if let Some(ed_cell) = self.editor.as_ref().map(|e| e.cell) {
                            if ed_cell != (row, col) {
                                self.commit_edit(Some(ui.ctx()), 0, 0);
                            }
                        }
                        if let Some(cur) = self.model.checkboxes.get_mut(&(row, col)) {
                            *cur = !*cur;
                            self.model.status_msg = format!("Checkbox={}", *cur);
                        }
                        if let Some(painted) = self.format_painter_style.take() {
                            self.model.set_style(row, col, painted);
                            self.model.status_msg = "Applied Format Painter style".to_owned();
                        }
                        self.selection = Selection::range(row, col, row, col);
                        self.last_click_cell = Some((row, col));
                    }
                } else {
                    self.commit_edit(Some(ui.ctx()), 0, 0);
                    self.last_click_cell = None;
                }
            }
        }
    }
}

impl CommandHandler for ClearGridApp {
    fn execute(&mut self, id: &str, _arg: &str) -> DispatchResult {
        match id {
            "file.start" => {
                self.screen = Screen::Start;
                DispatchResult::Ok("Start screen".to_owned())
            }
            "file.new" => {
                self.model.reset_blank();
                self.selection = Selection::range(1, 1, 1, 1);
                self.screen = Screen::Grid;
                self.sync_formula_bar();
                DispatchResult::Ok("New workbook".to_owned())
            }
            "file.open" => {
                self.open_file_dialog();
                DispatchResult::Ok("Open dialog".to_owned())
            }
            "file.save" => {
                self.save_file_dialog();
                DispatchResult::Ok("Save dialog".to_owned())
            }
            "file.autosave" => {
                self.autosave = !self.autosave;
                DispatchResult::Ok(format!("AutoSave={}", if self.autosave { "ON" } else { "OFF" }))
            }
            "file.search" => {
                self.palette.open = true;
                self.palette.query.clear();
                DispatchResult::Ok("Command Search".to_owned())
            }
            "home.format_painter" => {
                if self.format_painter_style.is_some() {
                    self.format_painter_style = None;
                    DispatchResult::Ok("Format Painter cancelled".to_owned())
                } else {
                    self.format_painter_style = Some(
                        self.model
                            .style_of(self.selection.active_row, self.selection.active_col),
                    );
                    DispatchResult::Ok("Format Painter ready — click target cell".to_owned())
                }
            }
            "home.merge_center" => {
                let b = self.selection.bounds();
                if let Some(pos) = self.model.merged_ranges.iter().position(|&m| m == b) {
                    self.model.merged_ranges.remove(pos);
                    DispatchResult::Ok("Unmerged cells".to_owned())
                } else if b.0 != b.2 || b.1 != b.3 {
                    self.model.merged_ranges.push(b);
                    let mut st = self.model.style_of(b.0, b.1);
                    st.align = HAlign::Center;
                    self.model.set_style(b.0, b.1, st);
                    DispatchResult::Ok("Merged & Centered".to_owned())
                } else {
                    DispatchResult::Ok("Select multiple cells to merge".to_owned())
                }
            }
            "home.cond_format" => {
                self.cond_dialog.open = true;
                DispatchResult::Ok("Conditional Formatting".to_owned())
            }
            "home.cell_style" => {
                let (r, c) = (self.selection.active_row, self.selection.active_col);
                let mut st = self.model.style_of(r, c);
                if st.bg_rgb.is_none() {
                    st.bg_rgb = Some([0xD8, 0xF3, 0xDC]);
                    st.fg_rgb = Some([0x0B, 0x52, 0x2E]);
                    st.bold = true;
                } else if st.bg_rgb == Some([0xD8, 0xF3, 0xDC]) {
                    st.bg_rgb = Some([0xFF, 0xF3, 0xBF]);
                    st.fg_rgb = Some([0x6E, 0x45, 0x00]);
                } else {
                    st.bg_rgb = None;
                    st.fg_rgb = None;
                    st.bold = false;
                }
                self.model.set_style(r, c, st);
                DispatchResult::Ok("Applied cell style preset".to_owned())
            }
            "home.table_style" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let (tr1, tc1) = if r0 == r1 && c0 == c1 { (r0 + 3, c0 + 2) } else { (r1, c1) };
                for c in c0..=tc1 {
                    let mut st = self.model.style_of(r0, c);
                    st.bold = true;
                    st.bg_rgb = Some([0x16, 0x7A, 0x52]);
                    st.fg_rgb = Some([0xFF, 0xFF, 0xFF]);
                    self.model.set_style(r0, c, st);
                }
                for r in (r0 + 1)..=tr1 {
                    if (r - r0) % 2 == 0 {
                        for c in c0..=tc1 {
                            let mut st = self.model.style_of(r, c);
                            st.bg_rgb = Some([0xF1, 0xF5, 0xF3]);
                            self.model.set_style(r, c, st);
                        }
                    }
                }
                DispatchResult::Ok("Applied table style".to_owned())
            }
            "data.validation" => {
                self.validation_dialog.open = true;
                DispatchResult::Ok("Data Validation".to_owned())
            }
            "data.from_csv" => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV / TSV", &["csv", "tsv", "txt"])
                    .pick_file()
                {
                    match self.model.import_csv_file(&path) {
                        Ok(_) => {
                            self.screen = Screen::Grid;
                            self.sync_formula_bar();
                        }
                        Err(e) => self.model.status_msg = e,
                    }
                }
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "data.text_to_cols" => {
                self.text_cols_dialog.open = true;
                DispatchResult::Ok("Text to Columns".to_owned())
            }
            "data.goal_seek" => {
                self.goal_seek_dialog.target_cell = format!(
                    "{}{}",
                    col_index_to_label(self.selection.active_col).unwrap_or_default(),
                    self.selection.active_row
                );
                self.goal_seek_dialog.result_msg.clear();
                self.goal_seek_dialog.open = true;
                DispatchResult::Ok("Goal Seek".to_owned())
            }
            "data.group" => {
                let (r0, _, r1, _) = self.selection.bounds();
                self.model.toggle_group_rows(r0, r1);
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "data.subtotal" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                self.model.insert_subtotal(r0, c0, r1, c1);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "formulas.insert_fn" | "insert.function" => {
                self.insert_fn_dialog.open = true;
                DispatchResult::Ok("Insert Function".to_owned())
            }
            "formulas.name_manager" => {
                self.name_mgr_dialog.open = true;
                DispatchResult::Ok("Name Manager".to_owned())
            }
            "formulas.trace_precedents" => {
                self.model
                    .compute_trace_precedents(self.selection.active_row, self.selection.active_col);
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "formulas.trace_dependents" => {
                self.model
                    .compute_trace_dependents(self.selection.active_row, self.selection.active_col);
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "formulas.trace_clear" => {
                self.model.clear_traces();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "insert.chart" => {
                self.chart_dialog.open = true;
                DispatchResult::Ok("Chart Builder".to_owned())
            }
            "insert.pivot" => {
                if !self.pivot_pane.open {
                    self.pivot_pane.auto_pick_value_col(&self.model);
                }
                self.pivot_pane.open = !self.pivot_pane.open;
                DispatchResult::Ok(if self.pivot_pane.open { "PivotTable pane opened".to_owned() } else { "PivotTable pane closed".to_owned() })
            }
            "insert.table" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let (tr1, tc1) = if r0 == r1 && c0 == c1 { (r0 + 3, c0 + 2) } else { (r1, c1) };
                for c in c0..=tc1 {
                    let mut st = self.model.style_of(r0, c);
                    st.bold = true;
                    st.bg_rgb = Some([0x16, 0x7A, 0x52]);
                    st.fg_rgb = Some([0xFF, 0xFF, 0xFF]);
                    self.model.set_style(r0, c, st);
                }
                for r in (r0 + 1)..=tr1 {
                    if (r - r0) % 2 == 0 {
                        for c in c0..=tc1 {
                            let mut st = self.model.style_of(r, c);
                            st.bg_rgb = Some([0xF1, 0xF5, 0xF3]);
                            self.model.set_style(r, c, st);
                        }
                    }
                }
                DispatchResult::Ok("Inserted formatted table".to_owned())
            }
            "insert.sparkline" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let (_, vals) = self.model.numeric_series_in_bounds(r0, c0, r1, c1);
                self.model.sparklines.insert((self.selection.active_row, self.selection.active_col), vals);
                DispatchResult::Ok("Inserted inline sparkline".to_owned())
            }
            "insert.checkbox" => {
                let rc = (self.selection.active_row, self.selection.active_col);
                if self.model.checkboxes.remove(&rc).is_some() {
                    DispatchResult::Ok("Removed checkbox".to_owned())
                } else {
                    self.model.checkboxes.insert(rc, false);
                    DispatchResult::Ok("Inserted checkbox (click to toggle)".to_owned())
                }
            }
            "insert.link" => {
                let rc = (self.selection.active_row, self.selection.active_col);
                self.link_dialog.url = self.model.hyperlinks.get(&rc).cloned().unwrap_or_default();
                self.link_dialog.display_text = self.model.raw_of(rc.0, rc.1).to_owned();
                self.link_dialog.error.clear();
                self.link_dialog.open = true;
                DispatchResult::Ok("Insert Hyperlink".to_owned())
            }
            "insert.header_footer" | "page.setup" => {
                self.print_dialog.open = true;
                DispatchResult::Ok("Print Preview / Page Setup".to_owned())
            }
            "insert.symbol" => {
                self.symbol_dialog.open = true;
                DispatchResult::Ok("Insert Symbol".to_owned())
            }
            "insert.comment" | "review.comment_add" => {
                let rc = (self.selection.active_row, self.selection.active_col);
                self.comment_dialog.text = self.model.comments.get(&rc).cloned().unwrap_or_default();
                self.comment_dialog.open = true;
                DispatchResult::Ok("Edit comment".to_owned())
            }
            "page.size" => {
                self.model.page_size = (self.model.page_size + 1) % 2;
                DispatchResult::Ok(if self.model.page_size == 0 { "Page Size: A4".to_owned() } else { "Page Size: Letter".to_owned() })
            }
            "page.margins" => {
                self.model.page_margins = (self.model.page_margins + 1) % 3;
                let lbl = match self.model.page_margins { 1 => "Narrow", 2 => "Wide", _ => "Normal" };
                DispatchResult::Ok(format!("Margins: {lbl}"))
            }
            "page.print_area" => {
                let b = self.selection.bounds();
                if self.model.print_area == Some(b) {
                    self.model.print_area = None;
                    DispatchResult::Ok("Cleared Print Area".to_owned())
                } else {
                    self.model.print_area = Some(b);
                    DispatchResult::Ok("Set Print Area".to_owned())
                }
            }
            "page.scale" => {
                self.model.print_scale = match self.model.print_scale {
                    100 => 85,
                    85 => 75,
                    _ => 100,
                };
                DispatchResult::Ok(format!("Print Scale: {}%", self.model.print_scale))
            }
            "view.formula_bar" => {
                self.show_formula_bar = !self.show_formula_bar;
                DispatchResult::Ok(format!("FormulaBar={}", self.show_formula_bar))
            }
            "view.ruler" => {
                self.show_ruler = !self.show_ruler;
                DispatchResult::Ok(format!("Ruler={}", self.show_ruler))
            }
            "draw.select" => {
                self.draw_mode = 0;
                DispatchResult::Ok("Draw mode: Select".to_owned())
            }
            "draw.pen" => {
                self.draw_mode = if self.draw_mode == 1 { 0 } else { 1 };
                DispatchResult::Ok(if self.draw_mode == 1 { "Pen active — drag on sheet".to_owned() } else { "Pen off".to_owned() })
            }
            "draw.eraser" => {
                self.model.ink_strokes.clear();
                DispatchResult::Ok("Cleared ink annotations".to_owned())
            }
            "automate.record" => {
                self.recording_macro = !self.recording_macro;
                let n = self.model.recorded_actions.len();
                DispatchResult::Ok(if self.recording_macro {
                    format!("Recording actions ({n} logged)")
                } else {
                    format!("Recording stopped ({n} logged)")
                })
            }
            "automate.run_script" => {
                self.model.recalculate_volatile();
                self.model.toggle_risk_panel();
                DispatchResult::Ok("Ran audit script".to_owned())
            }
            "automate.open_console" => {
                self.palette.open = true;
                self.palette.query.clear();
                DispatchResult::Ok("Opened command palette".to_owned())
            }
            "help.shortcuts" => {
                self.help_dialog.mode = 0;
                self.help_dialog.open = true;
                DispatchResult::Ok("Keyboard Shortcuts".to_owned())
            }
            "help.parity" => {
                self.help_dialog.mode = 1;
                self.help_dialog.open = true;
                DispatchResult::Ok("Parity Info".to_owned())
            }
            "help.about" => {
                self.help_dialog.mode = 2;
                self.help_dialog.open = true;
                DispatchResult::Ok("About ClearGrid".to_owned())
            }
            "view.mode_normal" => {
                self.view_mode = 0;
                DispatchResult::Ok("View: Normal".to_owned())
            }
            "view.mode_break" => {
                self.view_mode = 1;
                DispatchResult::Ok("View: Page Break".to_owned())
            }
            "view.mode_layout" => {
                self.view_mode = 2;
                DispatchResult::Ok("View: Page Layout".to_owned())
            }
            "home.undo" => {
                self.model.undo();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "home.redo" => {
                self.model.redo();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "home.clear" => {
                self.model
                    .set_cell_raw(self.selection.active_row, self.selection.active_col, "");
                self.sync_formula_bar();
                DispatchResult::Ok("Cleared cell".to_owned())
            }
            "home.copy" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let (rows, cols) = self.model.copy_range(r0, c0, r1, c1);
                DispatchResult::Ok(format!("Copied {rows}x{cols}"))
            }
            "home.cut" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let (rows, cols) = self.model.cut_range(r0, c0, r1, c1);
                self.sync_formula_bar();
                DispatchResult::Ok(format!("Cut {rows}x{cols}"))
            }
            "home.paste" => {
                let (rows, cols) = self
                    .model
                    .paste_range(self.selection.active_row, self.selection.active_col);
                self.sync_formula_bar();
                DispatchResult::Ok(format!("Pasted {rows}x{cols}"))
            }
            "home.bold" => {
                let (r, c) = (self.selection.active_row, self.selection.active_col);
                let mut st = self.model.style_of(r, c);
                st.bold = !st.bold;
                self.model.set_style(r, c, st);
                DispatchResult::Ok(format!("Bold={}", st.bold))
            }
            "home.italic" => {
                let (r, c) = (self.selection.active_row, self.selection.active_col);
                let mut st = self.model.style_of(r, c);
                st.italic = !st.italic;
                self.model.set_style(r, c, st);
                DispatchResult::Ok(format!("Italic={}", st.italic))
            }
            "home.underline" => {
                let (r, c) = (self.selection.active_row, self.selection.active_col);
                let mut st = self.model.style_of(r, c);
                st.underline = !st.underline;
                self.model.set_style(r, c, st);
                DispatchResult::Ok(format!("Underline={}", st.underline))
            }
            "home.format_cells" => {
                self.format_dialog.draft = self
                    .model
                    .style_of(self.selection.active_row, self.selection.active_col);
                self.format_dialog.open = true;
                DispatchResult::Ok("Format Cells".to_owned())
            }
            "home.find" => {
                self.find_dialog.open = true;
                self.find_dialog.replace_mode = false;
                DispatchResult::Ok("Find".to_owned())
            }
            "home.replace" => {
                self.find_dialog.open = true;
                self.find_dialog.replace_mode = true;
                DispatchResult::Ok("Find & Replace".to_owned())
            }
            "home.insert_row" => {
                self.model.insert_row(self.selection.active_row);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "home.delete_row" => {
                self.model.delete_row(self.selection.active_row);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "page.orientation" => {
                self.landscape = !self.landscape;
                DispatchResult::Ok(if self.landscape { "Landscape".to_owned() } else { "Portrait".to_owned() })
            }
            "page.print_grid" => {
                self.print_grid = !self.print_grid;
                DispatchResult::Ok(format!("PrintGrid={}", self.print_grid))
            }
            "page.print_headers" => {
                self.print_headers = !self.print_headers;
                DispatchResult::Ok(format!("PrintHeaders={}", self.print_headers))
            }
            "home.autosum" => {
                let r = self.selection.active_row;
                let c = self.selection.active_col;
                let col_l = col_index_to_label(c).unwrap_or_else(|_| "A".to_owned());
                let f = format!("=SUM({col_l}1:{col_l}{})", r.saturating_sub(1).max(1));
                self.model.set_cell_raw(r, c, &f);
                self.sync_formula_bar();
                DispatchResult::Ok(f)
            }
            "home.sheet_add" => {
                self.model.add_sheet();
                DispatchResult::Ok(format!("Added {}", self.model.sheet_name))
            }
            "data.sort_asc" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                self.model.sort_range(r0, c0, r1, c1, self.selection.active_col, true);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "data.sort_desc" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                self.model.sort_range(r0, c0, r1, c1, self.selection.active_col, false);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "data.dedupe" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                self.model.dedupe_range(r0, c0, r1, c1);
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "data.filter" => {
                self.filter_active = !self.filter_active;
                if !self.filter_active {
                    self.model.column_filters.clear();
                    self.filter_menu_col = None;
                }
                DispatchResult::Ok(format!("Filter={}", self.filter_active))
            }
            "formulas.recalc" => {
                self.model.recalculate_volatile();
                DispatchResult::Ok("Recalculated".to_owned())
            }
            "formulas.xray" => {
                self.model
                    .toggle_xray(self.selection.active_row, self.selection.active_col);
                DispatchResult::Ok("Toggled X-Ray".to_owned())
            }
            "formulas.heatmap" => {
                self.model.toggle_heatmap_panel();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "formulas.show" => {
                self.show_formulas = !self.show_formulas;
                DispatchResult::Ok(format!("ShowFormulas={}", self.show_formulas))
            }
            "review.pr_diff" => {
                self.model.toggle_pr_diff();
                DispatchResult::Ok("Toggled PR Diff".to_owned())
            }
            "review.accept" => {
                self.model.accept_active_branch();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "review.reject" => {
                self.model.reject_active_branch();
                self.sync_formula_bar();
                DispatchResult::Ok(self.model.status_msg.clone())
            }
            "review.risk" => {
                self.model.toggle_risk_panel();
                DispatchResult::Ok(format!("Risk={}", self.model.risk_report.risk_score))
            }
            "review.protect" => {
                self.protected = !self.protected;
                DispatchResult::Ok(format!("Protect={}", self.protected))
            }
            "view.zoom_in" => {
                self.zoom = (self.zoom + 0.1).min(2.0);
                DispatchResult::Ok(format!("Zoom={}%", (self.zoom * 100.0).round() as i32))
            }
            "view.zoom_out" => {
                self.zoom = (self.zoom - 0.1).max(0.5);
                DispatchResult::Ok(format!("Zoom={}%", (self.zoom * 100.0).round() as i32))
            }
            "view.zoom_reset" => {
                self.zoom = 1.0;
                DispatchResult::Ok("Zoom=100%".to_owned())
            }
            "view.gridlines" => {
                self.show_gridlines = !self.show_gridlines;
                DispatchResult::Ok(format!("Gridlines={}", self.show_gridlines))
            }
            "view.headers" => {
                self.show_headers = !self.show_headers;
                DispatchResult::Ok(format!("Headers={}", self.show_headers))
            }
            "view.theme_toggle" => {
                self.theme_mode = self.theme_mode.toggle();
                self.tokens = Tokens::for_mode(self.theme_mode);
                DispatchResult::Ok(format!("theme={}", self.theme_mode.as_str()))
            }
            "view.freeze" => {
                self.freeze_panes = !self.freeze_panes;
                DispatchResult::Ok(format!("Freeze={}", self.freeze_panes))
            }
            other => DispatchResult::UnknownCommand(other.to_owned()),
        }
    }
}

impl ClearGridApp {
    pub fn update_inner(&mut self, ctx: &Context) {
        // OS drag-and-drop file open
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(path) = dropped.into_iter().next() {
            match self.model.open_file(&path) {
                Ok(()) => {
                    self.screen = Screen::Grid;
                    self.sync_formula_bar();
                }
                Err(e) => {
                    self.model.status_msg = format!("Drop open error: {e}");
                }
            }
        }

        self.poll_control(ctx);
        self.handle_shortcuts(ctx);
        self.process_screenshots(ctx);

        match self.screen {
            Screen::Start => self.draw_start_screen(ctx),
            Screen::Grid => self.draw_main_shell(ctx),
            Screen::Backstage => self.draw_backstage_screen(ctx),
        }

        if let Some(target) = self.bench_frames {
            if self.bench_start.is_none() {
                self.bench_start = Some(Instant::now());
            }
            self.screen = Screen::Grid;
            self.bench_done += 1;
            self.scroll_y = (self.scroll_y + 48.0) % (20_000.0 * DEFAULT_ROW_H as f32);
            if self.bench_done >= target {
                let secs = self.bench_start.map(|t| t.elapsed().as_secs_f64()).unwrap_or(1.0);
                let fps = self.bench_done as f64 / secs.max(1e-6);
                let ms = (secs * 1000.0) / self.bench_done as f64;
                println!(
                    "[desktop-bench] frames={} elapsed={:.3}s avg_frame={:.2}ms fps={:.1}",
                    self.bench_done, secs, ms, fps
                );
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        }
    }
}

impl eframe::App for ClearGridApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.update_inner(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> ClearGridApp {
        let model = DesktopModel::new();
        ClearGridApp {
            screen: Screen::Grid,
            theme_mode: ThemeMode::Light,
            tokens: Tokens::light(),
            model,
            active_ribbon_tab: 0,
            rows: AxisLayout::new(MAX_ROWS, DEFAULT_ROW_H),
            cols: AxisLayout::new(MAX_COLS, DEFAULT_COL_W),
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
            show_gridlines: true,
            show_headers: true,
            show_formula_bar: true,
            show_ruler: false,
            show_formulas: false,
            freeze_panes: false,
            print_grid: false,
            print_headers: false,
            landscape: false,
            filter_active: false,
            protected: false,
            autosave: false,
            view_mode: 0,
            draw_mode: 0,
            recording_macro: false,
            replaying_macro: false,
            format_painter_style: None,
            selection: Selection::range(1, 1, 1, 1),
            editor: None,
            last_grid_rect: Rect::NOTHING,
            last_click_cell: None,
            format_dialog: FormatDialogState::default(),
            find_dialog: FindDialogState::default(),
            cond_dialog: CondFmtDialogState::default(),
            validation_dialog: ValidationDialogState::default(),
            palette: CommandPaletteState::default(),
            settings_dialog: SettingsDialogState::default(),
            insert_fn_dialog: InsertFnDialogState::default(),
            name_mgr_dialog: NameManagerState::default(),
            goal_seek_dialog: GoalSeekDialogState::default(),
            text_cols_dialog: TextToColsDialogState::default(),
            chart_dialog: ChartBuilderDialogState::default(),
            pivot_pane: PivotPaneState::default(),
            print_dialog: PrintPreviewDialogState::default(),
            comment_dialog: CommentDialogState::default(),
            help_dialog: HelpDialogState::default(),
            link_dialog: LinkDialogState::default(),
            symbol_dialog: SymbolDialogState::default(),
            filter_menu_col: None,
            start_tab: 0,
            start_search: String::new(),
            backstage_section: 0,
            context_menu_pos: None,
            fill_palette_open: None,
            fg_palette_open: None,
            paste_menu_open: None,
            autosum_menu_open: None,
            last_fill_rgb: [0xFF, 0xF3, 0xBF],
            last_fg_rgb: [0xB3, 0x26, 0x1E],
            renaming_sheet: None,
            rename_buf: String::new(),
            resizing_col: None,
            resizing_row: None,
            scrolling_v: None,
            scrolling_h: None,
            fill_dragging: false,
            fill_target: None,
            selecting_drag: false,
            select_anchor: None,
            snapshot_path: None,
            snapshot_warmup: 0,
            snapshot_requested: false,
            pending_screenshot_reply: None,
            control: None,
            bench_frames: None,
            bench_done: 0,
            bench_start: None,
        }
    }

    #[test]
    fn all_catalog_commands_handled_without_queued_fallback() {
        let mut app = test_app();
        let skip_native_dialogs = ["file.open", "file.save", "data.from_csv"];
        let mut checked = 0usize;
        for spec in agent_bridge::COMMAND_CATALOG {
            if skip_native_dialogs.contains(&spec.id) {
                continue;
            }
            let res = dispatch_command(&mut app, spec.id, "");
            match &res {
                DispatchResult::Ok(msg) => {
                    assert!(
                        !msg.starts_with("queued:"),
                        "command {} fell back to queued no-op: {msg}",
                        spec.id
                    );
                }
                other => panic!("command {} returned non-Ok: {other:?}", spec.id),
            }
            checked += 1;
        }
        assert!(checked >= 79, "expected >= 79 dispatched commands, got {checked}");
        assert_eq!(
            app.execute("nonexistent.cmd", ""),
            DispatchResult::UnknownCommand("nonexistent.cmd".to_owned())
        );
    }

    #[test]
    fn range_clipboard_sort_dedupe_and_pivot_col() {
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "Item");
        app.model.set_cell_raw(1, 2, "Val");
        app.model.set_cell_raw(2, 1, "B");
        app.model.set_cell_raw(2, 2, "20");
        app.model.set_cell_raw(3, 1, "A");
        app.model.set_cell_raw(3, 2, "10");
        app.model.set_cell_raw(4, 1, "B");
        app.model.set_cell_raw(4, 2, "20");

        // Multi-cell copy/paste
        app.selection = Selection::range(2, 1, 3, 2);
        let _ = dispatch_command(&mut app, "home.copy", "");
        app.selection = Selection::range(6, 1, 6, 1);
        let _ = dispatch_command(&mut app, "home.paste", "");
        assert_eq!(app.model.raw_of(6, 1), "B");
        assert_eq!(app.model.raw_of(7, 2), "10");

        // Sort descending on col 2 (rows 2..=4)
        app.selection = Selection::range(2, 1, 4, 2);
        let _ = dispatch_command(&mut app, "data.sort_desc", "");
        assert_eq!(app.model.raw_of(2, 2), "20");
        assert_eq!(app.model.raw_of(4, 2), "10");

        // Dedupe removes duplicate ("B", "20")
        let _ = dispatch_command(&mut app, "data.dedupe", "");
        assert!(app.model.status_msg.contains("Removed 1"), "got {}", app.model.status_msg);

        // Pivot writes to first empty col right of table
        let dst = app.model.first_empty_col_right_of(4);
        assert!(dst >= 5);

        // Heatmap opens panel
        let _ = dispatch_command(&mut app, "formulas.heatmap", "");
        assert_eq!(app.model.panel_kind, PanelKind::Heatmap);
    }

    #[test]
    fn i18n_switches_to_uk_and_all_nine_locales_have_parity() {
        assert_eq!(i18n_locales::supported_locales().len(), 9);
        for code in i18n_locales::supported_locales() {
            assert!(
                i18n_locales::ui_key_parity_gaps(code).is_empty(),
                "locale {code} missing UI keys"
            );
        }
        assert_eq!(i18n_locales::ui_text("en", "options_title"), "Options");
        assert_eq!(i18n_locales::ui_text("uk", "options_title"), "Параметри");
        assert_eq!(i18n_locales::ui_text("uk", "ctx_copy"), "Копіювати");
        assert_eq!(i18n_locales::ui_text("uk", "start_new"), "Створити");
        assert_eq!(i18n_locales::ui_text("de", "options_title"), "Optionen");
    }

    #[test]
    fn autofilter_hides_non_matching_rows() {
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "Category");
        app.model.set_cell_raw(2, 1, "Alpha");
        app.model.set_cell_raw(3, 1, "Beta");
        app.model.set_cell_raw(4, 1, "Alpha");
        app.filter_active = true;

        let vals = app.model.unique_values_in_col(1);
        assert_eq!(vals, vec!["Alpha".to_owned(), "Beta".to_owned()]);

        let mut allowed = std::collections::BTreeSet::new();
        allowed.insert("Alpha".to_owned());
        app.model.set_column_filter(1, Some(allowed));
        assert!(!app.model.is_row_hidden_by_filter(1)); // header never hidden
        assert!(!app.model.is_row_hidden_by_filter(2));
        assert!(app.model.is_row_hidden_by_filter(3));
        assert!(!app.model.is_row_hidden_by_filter(4));

        // Toggling filter off clears column filters
        let _ = dispatch_command(&mut app, "data.filter", "");
        assert!(!app.filter_active);
        assert!(app.model.column_filters.is_empty());
    }

    #[test]
    fn paste_values_formulas_and_formatting_are_distinct() {
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "10");
        app.model.set_cell_raw(1, 2, "20");
        app.model.set_cell_raw(1, 3, "=A1+B1");
        assert_eq!(app.model.display_of(1, 3), "30");
        let mut st = CellStyle::default();
        st.bold = true;
        st.bg_rgb = Some([0xD8, 0xF3, 0xE6]);
        app.model.set_style(1, 3, st);
        app.model.copy_range(1, 3, 1, 3);

        // Paste Values writes computed "30" without formula
        app.model.paste_range_mode(2, 1, PasteMode::Values);
        assert_eq!(app.model.raw_of(2, 1), "30");
        assert!(!app.model.style_of(2, 1).bold);

        // Paste Formulas writes raw "=A1+B1"
        app.model.paste_range_mode(2, 2, PasteMode::Formulas);
        assert_eq!(app.model.raw_of(2, 2), "=A1+B1");

        // Paste Formatting preserves target text and copies only style
        app.model.set_cell_raw(2, 3, "KeepMe");
        app.model.paste_range_mode(2, 3, PasteMode::Formatting);
        assert_eq!(app.model.raw_of(2, 3), "KeepMe");
        assert!(app.model.style_of(2, 3).bold);
        assert_eq!(app.model.style_of(2, 3).bg_rgb, Some([0xD8, 0xF3, 0xE6]));
    }

    #[test]
    fn automate_record_logs_and_replays_commands() {
        let mut app = test_app();
        let _ = dispatch_command(&mut app, "automate.record", "");
        assert!(app.recording_macro);

        // Simulate run_command logging directly (no egui::Context needed for non-theme commands)
        let log_cmd = |app: &mut ClearGridApp, id: &str| {
            if app.recording_macro && !app.replaying_macro && !id.starts_with("automate.") {
                app.model.recorded_actions.push((id.to_owned(), String::new()));
            }
            dispatch_command(app, id, "")
        };
        app.selection = Selection::range(1, 1, 1, 1);
        let _ = log_cmd(&mut app, "home.bold");
        let _ = log_cmd(&mut app, "home.italic");
        let _ = dispatch_command(&mut app, "automate.record", "");
        assert!(!app.recording_macro);
        assert_eq!(app.model.recorded_actions.len(), 2);
        assert_eq!(app.model.recorded_actions[0].0, "home.bold");
        assert_eq!(app.model.recorded_actions[1].0, "home.italic");

        // Replay toggles bold & italic back cleanly
        let actions = app.model.recorded_actions.clone();
        app.replaying_macro = true;
        for (id, arg) in actions {
            let _ = dispatch_command(&mut app, &id, &arg);
        }
        app.replaying_macro = false;
        assert!(!app.model.style_of(1, 1).bold);
        assert!(!app.model.style_of(1, 1).italic);
    }

    #[test]
    fn range_formulas_evaluate_without_value_error() {
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "10");
        app.model.set_cell_raw(1, 2, "20");
        app.model.set_cell_raw(2, 1, "30");
        app.model.set_cell_raw(3, 1, "50");

        app.model.set_cell_raw(4, 1, "=SUM(A1:B1)");
        app.model.set_cell_raw(4, 2, "=AVERAGE(A1:B1)");
        app.model.set_cell_raw(4, 3, "=COUNT(A1:B1)");
        app.model.set_cell_raw(4, 4, "=MIN(A1:B1)");
        app.model.set_cell_raw(4, 5, "=MAX(A1:B1)");
        app.model.set_cell_raw(4, 6, "=SUM(A1:A3)");

        assert_eq!(app.model.display_of(4, 1), "30");
        assert_eq!(app.model.display_of(4, 2), "15");
        assert_eq!(app.model.display_of(4, 3), "2");
        assert_eq!(app.model.display_of(4, 4), "10");
        assert_eq!(app.model.display_of(4, 5), "20");
        assert_eq!(app.model.display_of(4, 6), "90");
    }

    #[test]
    fn autofit_col_expands_to_fit_longest_text() {
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "ClearGrid");
        app.model.set_cell_raw(2, 1, "Demo Formula");
        let before = app.cols.size_of(1);
        let after = app.autofit_col(1);
        assert!(after > before, "expected autofit ({after}) > default ({before})");
        assert!(after >= 90, "expected autofit ({after}) to fit 'Demo Formula'");
    }

    fn run_frame(ctx: &Context, app: &mut ClearGridApp, events: Vec<egui::Event>) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 720.0))),
            events,
            ..Default::default()
        };
        ctx.run(raw, |ctx| app.update_inner(ctx))
    }

    fn click_events(pos: Pos2, button: egui::PointerButton) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos,
                button,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn press_key(key: Key) -> Vec<egui::Event> {
        vec![
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn click_cell(ctx: &Context, app: &mut ClearGridApp, row: u32, col: u32, button: egui::PointerButton) {
        let pos = app.cell_screen_rect(row, col).center();
        let _ = run_frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
        let _ = run_frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos,
                button,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let _ = run_frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos,
                button,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    fn double_click_cell(ctx: &Context, app: &mut ClearGridApp, row: u32, col: u32) {
        let pos = app.cell_screen_rect(row, col).center();
        let _ = run_frame(ctx, app, click_events(pos, egui::PointerButton::Primary));
        let _ = run_frame(ctx, app, click_events(pos, egui::PointerButton::Primary));
    }

    fn headless_ctx() -> (Context, ClearGridApp) {
        let ctx = Context::default();
        install_native_ui_font(&ctx);
        let mut app = test_app();
        app.model.raw_cells.clear();
        app.tokens.apply(&ctx);
        // Warm up 2 frames so layout rects (`last_grid_rect`) are populated.
        let _ = run_frame(&ctx, &mut app, vec![]);
        let _ = run_frame(&ctx, &mut app, vec![]);
        (ctx, app)
    }

    #[test]
    fn interactive_a_click_type_click_other_cell_commits_and_closes() {
        let (ctx, mut app) = headless_ctx();
        click_cell(&ctx, &mut app, 1, 1, egui::PointerButton::Primary);
        assert_eq!((app.selection.active_row, app.selection.active_col), (1, 1));

        // Direct typing without F2 opens editor with "1"
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("1".to_owned())]);
        assert!(app.editor.is_some(), "direct typing should open editor");
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("2".to_owned())]);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("3".to_owned())]);
        assert_eq!(app.editor.as_ref().map(|e| e.text.as_str()), Some("123"));

        // Clicking B1 commits A1 and closes editor cleanly
        click_cell(&ctx, &mut app, 1, 2, egui::PointerButton::Primary);
        assert!(app.editor.is_none(), "editor must close on clicking B1");
        assert_eq!(app.model.raw_of(1, 1), "123");
        assert_eq!(app.model.raw_of(1, 2), "");
        assert_eq!((app.selection.active_row, app.selection.active_col), (1, 2));
    }

    #[test]
    fn interactive_b_f2_esc_preserves_value_and_undo_head() {
        let (ctx, mut app) = headless_ctx();
        app.model.set_cell_raw(1, 1, "keep");
        let head_before = app.model.history.head();

        click_cell(&ctx, &mut app, 1, 1, egui::PointerButton::Primary);
        let _ = run_frame(&ctx, &mut app, press_key(Key::F2));
        assert!(app.editor.is_some());
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("!".to_owned())]);
        let _ = run_frame(&ctx, &mut app, press_key(Key::Escape));

        assert!(app.editor.is_none(), "Esc must close editor");
        assert_eq!(app.model.raw_of(1, 1), "keep");
        assert_eq!(app.model.history.head(), head_before, "Esc must not pollute undo history");

        // No-op F2 -> Enter must also not create an undo step
        let _ = run_frame(&ctx, &mut app, press_key(Key::F2));
        let _ = run_frame(&ctx, &mut app, press_key(Key::Enter));
        assert!(app.editor.is_none());
        assert_eq!(app.model.raw_of(1, 1), "keep");
        assert_eq!(app.model.history.head(), head_before, "no-op F2+Enter must not pollute undo history");
    }

    #[test]
    fn interactive_c_enter_moves_down_and_tab_moves_right() {
        let (ctx, mut app) = headless_ctx();
        click_cell(&ctx, &mut app, 2, 2, egui::PointerButton::Primary);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("row".to_owned())]);
        let _ = run_frame(&ctx, &mut app, press_key(Key::Enter));
        assert!(app.editor.is_none());
        assert_eq!(app.model.raw_of(2, 2), "row");
        assert_eq!((app.selection.active_row, app.selection.active_col), (3, 2));

        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("col".to_owned())]);
        let _ = run_frame(&ctx, &mut app, press_key(Key::Tab));
        assert!(app.editor.is_none());
        assert_eq!(app.model.raw_of(3, 2), "col");
        assert_eq!((app.selection.active_row, app.selection.active_col), (3, 3));
    }

    #[test]
    fn interactive_d_double_click_type_right_click_commits_and_opens_menu() {
        let (ctx, mut app) = headless_ctx();
        double_click_cell(&ctx, &mut app, 4, 3); // C4
        assert_eq!(app.editor.as_ref().map(|e| e.cell), Some((4, 3)));
        assert_eq!(app.editor.as_ref().map(|e| e.enter_mode), Some(false));

        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("abc".to_owned())]);
        assert_eq!(app.editor.as_ref().map(|e| e.text.as_str()), Some("abc"));

        click_cell(&ctx, &mut app, 12, 5, egui::PointerButton::Secondary); // E12
        assert!(app.editor.is_none(), "right-click must commit & close editor");
        assert_eq!(app.model.raw_of(4, 3), "abc");
        assert!(app.context_menu_pos.is_some(), "right-click must open context menu");
    }

    #[test]
    fn interactive_e_opening_modal_commits_and_hides_editor() {
        let (ctx, mut app) = headless_ctx();
        click_cell(&ctx, &mut app, 1, 1, egui::PointerButton::Primary);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("xyz".to_owned())]);
        assert!(app.editor.is_some());

        let _ = app.run_command(&ctx, "insert.comment", "");
        let _ = run_frame(&ctx, &mut app, vec![]);
        assert!(app.comment_dialog.open);
        assert!(app.editor.is_none(), "opening Comment dialog must commit & close editor");
        assert_eq!(app.model.raw_of(1, 1), "xyz");

        // Also test Format Cells & Backstage
        app.comment_dialog.open = false;
        let _ = run_frame(&ctx, &mut app, vec![]);
        click_cell(&ctx, &mut app, 2, 1, egui::PointerButton::Primary);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("fmt".to_owned())]);
        let _ = app.run_command(&ctx, "home.format_cells", "");
        let _ = run_frame(&ctx, &mut app, vec![]);
        assert!(app.format_dialog.open);
        assert!(app.editor.is_none());
        assert_eq!(app.model.raw_of(2, 1), "fmt");
    }

    #[test]
    fn interactive_f_direct_typing_and_cyrillic_ime_no_duplication() {
        let (ctx, mut app) = headless_ctx();
        click_cell(&ctx, &mut app, 1, 1, egui::PointerButton::Primary);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("hello".to_owned())]);
        assert_eq!(app.editor.as_ref().map(|e| e.text.as_str()), Some("hello"));
        let _ = run_frame(&ctx, &mut app, press_key(Key::Enter));
        assert_eq!(app.model.raw_of(1, 1), "hello");

        // Simulate IME commit + duplicate Text event in same frame for Cyrillic
        click_cell(&ctx, &mut app, 2, 1, egui::PointerButton::Primary);
        let _ = run_frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::Ime(egui::ImeEvent::Commit("Привіт".to_owned())),
                egui::Event::Text("Привіт".to_owned()),
            ],
        );
        assert_eq!(app.editor.as_ref().map(|e| e.text.as_str()), Some("Привіт"));
        let _ = run_frame(&ctx, &mut app, press_key(Key::Enter));
        assert_eq!(app.model.raw_of(2, 1), "Привіт");
    }
}
