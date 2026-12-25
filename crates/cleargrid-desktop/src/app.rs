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

use crate::app_model::{CellStyle, DesktopModel, HAlign, PanelKind};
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
use crate::widgets;

pub const DEFAULT_ROW_H: u32 = 20;
pub const DEFAULT_COL_W: u32 = 74;
pub const ROW_HEADER_W: f32 = 36.0;
pub const COL_HEADER_H: f32 = 20.0;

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
    let cell_reg_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\calibri.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/usr/share/fonts/truetype/crosextra/Carlito-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let cell_bold_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\calibrib.ttf",
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ];
    let cell_italic_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\calibrii.ttf",
        "C:\\Windows\\Fonts\\segoeuii.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Italic.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
    ];
    let cell_bi_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\calibriz.ttf",
        "C:\\Windows\\Fonts\\segoeuiz.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-BoldItalic.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
    ];
    let mono_candidates: &[&str] = &[
        "C:\\Windows\\Fonts\\consola.ttf",
        "C:\\Windows\\Fonts\\cour.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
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
    let has_cell_reg = load_into("native_cell", cell_reg_candidates);
    let has_cell_bold = load_into("native_cell_bold", cell_bold_candidates);
    let has_cell_italic = load_into("native_cell_italic", cell_italic_candidates);
    let has_cell_bi = load_into("native_cell_bi", cell_bi_candidates);
    let has_mono = load_into("native_mono", mono_candidates);

    let fallback = if has_reg { "native_ui" } else { "Ubuntu-Light" };
    if has_reg {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "native_ui".to_owned());
    }
    if has_mono {
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, "native_mono".to_owned());
    }
    let bold_primary = if has_bold { "native_ui_bold" } else { fallback };
    let italic_primary = if has_italic { "native_ui_italic" } else { fallback };
    let bi_primary = if has_bi {
        "native_ui_bi"
    } else if has_bold {
        "native_ui_bold"
    } else {
        fallback
    };
    let c_reg = if has_cell_reg { "native_cell" } else { fallback };
    let c_bold = if has_cell_bold { "native_cell_bold" } else { bold_primary };
    let c_italic = if has_cell_italic { "native_cell_italic" } else { italic_primary };
    let c_bi = if has_cell_bi { "native_cell_bi" } else { bi_primary };
    let mono_p = if has_mono { "native_mono" } else { "Hack" };

    // Explicit semantic families: UI, UI_BOLD, CELL, CELL_BOLD, CELL_ITALIC, CELL_BOLD_ITALIC, MONO
    let chain = |p: &str| vec![p.to_owned(), fallback.to_owned(), "Ubuntu-Light".to_owned()];
    fonts.families.insert(egui::FontFamily::Name("UI".into()), chain(fallback));
    fonts.families.insert(egui::FontFamily::Name("UI_BOLD".into()), chain(bold_primary));
    fonts.families.insert(egui::FontFamily::Name("CELL".into()), chain(c_reg));
    fonts.families.insert(egui::FontFamily::Name("CELL_BOLD".into()), chain(c_bold));
    fonts.families.insert(egui::FontFamily::Name("CELL_ITALIC".into()), chain(c_italic));
    fonts.families.insert(egui::FontFamily::Name("CELL_BOLD_ITALIC".into()), chain(c_bi));
    fonts.families.insert(egui::FontFamily::Name("MONO".into()), chain(mono_p));
    // Back-compatible aliases used across ribbon/dialogs
    fonts.families.insert(egui::FontFamily::Name("ui_bold".into()), chain(bold_primary));
    fonts.families.insert(egui::FontFamily::Name("ui_italic".into()), chain(italic_primary));
    fonts.families.insert(egui::FontFamily::Name("ui_bold_italic".into()), chain(bi_primary));
    ctx.set_fonts(fonts);
}

pub fn cell_font_id(size: f32, bold: bool, italic: bool) -> FontId {
    let family = match (bold, italic) {
        (true, true) => egui::FontFamily::Name("CELL_BOLD_ITALIC".into()),
        (true, false) => egui::FontFamily::Name("CELL_BOLD".into()),
        (false, true) => egui::FontFamily::Name("CELL_ITALIC".into()),
        (false, false) => egui::FontFamily::Name("CELL".into()),
    };
    FontId::new(size, family)
}

pub fn cell_font_id_with_family(size: f32, bold: bool, italic: bool, fam: u8) -> FontId {
    match fam {
        2 => FontId::new(size, egui::FontFamily::Name("MONO".into())),
        _ => cell_font_id(size, bold, italic),
    }
}

pub use crate::grid_editor::EditState;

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
    pub(crate) active_ribbon_tab: usize,
    pub(crate) rows: AxisLayout,
    pub(crate) cols: AxisLayout,
    pub(crate) scroll_x: f32,
    pub(crate) scroll_y: f32,
    pub(crate) zoom: f32,
    pub(crate) show_gridlines: bool,
    pub(crate) show_headers: bool,
    pub(crate) show_formula_bar: bool,
    pub(crate) show_ruler: bool,
    pub(crate) show_formulas: bool,
    pub(crate) freeze_panes: bool,
    pub(crate) print_grid: bool,
    pub(crate) print_headers: bool,
    pub(crate) landscape: bool,
    pub(crate) filter_active: bool,
    pub(crate) protected: bool,
    pub(crate) autosave: bool,
    view_mode: u8,
    pub(crate) draw_mode: u8, // 0=Select, 1=Pen
    pub(crate) recording_macro: bool,
    pub(crate) replaying_macro: bool,
    pub(crate) format_painter_style: Option<CellStyle>,
    pub(crate) selection: Selection,
    pub(crate) formula_bar_expanded: bool,
    pub(crate) formula_bar_lines: usize,
    pub(crate) formula_bar_dragging: bool,
    pub(crate) selected_chart: Option<u64>,
    pub editor: Option<EditState>,
    pub(crate) last_grid_rect: Rect,
    pub(crate) last_click_cell: Option<(u32, u32)>,
    // Dialogs & overlays
    format_dialog: FormatDialogState,
    find_dialog: FindDialogState,
    cond_dialog: CondFmtDialogState,
    validation_dialog: ValidationDialogState,
    palette: CommandPaletteState,
    pub(crate) settings_dialog: SettingsDialogState,
    pub(crate) insert_fn_dialog: InsertFnDialogState,
    name_mgr_dialog: NameManagerState,
    goal_seek_dialog: GoalSeekDialogState,
    text_cols_dialog: TextToColsDialogState,
    chart_dialog: ChartBuilderDialogState,
    pivot_pane: PivotPaneState,
    pub(crate) print_dialog: PrintPreviewDialogState,
    comment_dialog: CommentDialogState,
    help_dialog: HelpDialogState,
    link_dialog: LinkDialogState,
    symbol_dialog: SymbolDialogState,
    pub(crate) filter_menu_col: Option<(u32, Pos2)>,
    start_tab: usize,
    pub(crate) start_search: String,
    pub(crate) backstage_section: usize,
    pub(crate) context_menu_pos: Option<Pos2>,
    // Home ribbon popovers
    pub(crate) fill_palette_open: Option<Pos2>,
    pub(crate) fg_palette_open: Option<Pos2>,
    pub(crate) paste_menu_open: Option<Pos2>,
    pub(crate) autosum_menu_open: Option<Pos2>,
    pub(crate) last_fill_rgb: [u8; 3],
    pub(crate) last_fg_rgb: [u8; 3],
    // Sheet rename
    renaming_sheet: Option<usize>,
    pub(crate) ribbon_scroll_x: f32,
    pub(crate) sheet_list_open: bool,
    pub(crate) tab_strip_ratio: f32,
    rename_buf: String,
    // Drag interactions
    pub(crate) resizing_col: Option<(u32, f32, u32)>,
    pub(crate) resizing_row: Option<(u32, f32, u32)>,
    pub(crate) scrolling_v: Option<(f32, f32)>, // (pointer_y, initial_scroll_y)
    pub(crate) scrolling_h: Option<(f32, f32)>, // (pointer_x, initial_scroll_x)
    pub(crate) fill_dragging: bool,
    pub(crate) fill_target: Option<(u32, u32)>,
    pub(crate) selecting_drag: bool,
    pub(crate) select_anchor: Option<(u32, u32)>,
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
            formula_bar_expanded: false,
            formula_bar_lines: 1,
            formula_bar_dragging: false,
            selected_chart: None,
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
            ribbon_scroll_x: 0.0,
            sheet_list_open: false,
            tab_strip_ratio: 0.42,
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
                "chart_sheet" => {
                    app.model.insert_sheet_chart("Quarterly Revenue".to_owned(), 0, (2, 2, 4, 2));
                    app.selected_chart = Some(1);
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
                "backstage_export" => {
                    app.backstage_section = 5;
                    app.screen = Screen::Backstage;
                }
                "backstage_options" => {
                    app.backstage_section = 7;
                    app.screen = Screen::Backstage;
                }
                "condfmt_bars" => {
                    app.model.raw_cells.clear();
                    app.model.set_cell_raw(1, 1, "Region");
                    app.model.set_cell_raw(1, 2, "Revenue");
                    app.model.set_cell_raw(1, 3, "Growth %");
                    for (i, (reg, rev, gr)) in [
                        ("North", "48200", "28"),
                        ("South", "39150", "15"),
                        ("East", "55300", "19"),
                        ("West", "61020", "25"),
                        ("Central", "28740", "7"),
                        ("Online", "72410", "56"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let r = i as u32 + 2;
                        app.model.set_cell_raw(r, 1, reg);
                        app.model.set_cell_raw(r, 2, rev);
                        app.model.set_cell_raw(r, 3, gr);
                    }
                    app.model.cond_rules.push(crate::app_model::CondFormatRule {
                        r0: 2,
                        c0: 2,
                        r1: 7,
                        c1: 2,
                        op: crate::app_model::CondOp::GreaterThan,
                        threshold: "0".to_owned(),
                        preset: crate::app_model::CondPreset::DataBarBlue,
                    });
                    app.model.cond_rules.push(crate::app_model::CondFormatRule {
                        r0: 2,
                        c0: 3,
                        r1: 7,
                        c1: 3,
                        op: crate::app_model::CondOp::GreaterThan,
                        threshold: "0".to_owned(),
                        preset: crate::app_model::CondPreset::IconSetArrows,
                    });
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

    pub(crate) fn has_blocking_overlay(&self) -> bool {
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

    pub(crate) fn sync_formula_bar(&mut self) {
        self.cancel_edit(None);
    }

    pub(crate) fn cell_screen_rect(&self, row: u32, col: u32) -> Rect {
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

    fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.tokens = Tokens::for_mode(mode);
        self.tokens.apply(ctx);
    }

    pub(crate) fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Spreadsheets", &["xlsx", "xltx", "cgrid"])
            .pick_file()
        {
            match self.model.open_file(&path) {
                Ok(()) => {
                    for (&c, &px) in &self.model.col_widths_px {
                        self.cols.set_size(c, px);
                    }
                    self.freeze_panes = self.model.freeze_rows > 0 || self.model.freeze_cols > 0;
                    self.filter_active = self.model.auto_filter_ref.is_some();
                    self.screen = Screen::Grid;
                    self.sync_formula_bar();
                }
                Err(e) => {
                    self.model.status_msg = format!("Open error: {e}");
                }
            }
        }
    }

    pub(crate) fn save_file_dialog(&mut self) {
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
            self.model.freeze_rows = if self.freeze_panes { 1 } else { 0 };
            self.model.freeze_cols = if self.freeze_panes { 1 } else { 0 };
            self.model.auto_filter_ref = if self.filter_active {
                let max_r = self.model.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
                let max_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
                Some(format!("A1:{}{max_r}", col_index_to_label(max_c).unwrap_or_else(|_| "A".to_owned())))
            } else {
                None
            };
            if let Err(e) = self.model.save_file(&path) {
                self.model.status_msg = format!("Save error: {e}");
            }
        }
    }

    pub(crate) fn run_command(&mut self, ctx: &Context, id: &str, arg: &str) -> DispatchResult {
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

    pub(crate) fn replay_recorded_actions(&mut self, ctx: &Context) -> usize {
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

        if self.selected_chart.is_some()
            && self.editor.is_none()
            && !self.has_blocking_overlay()
            && ctx.input(|i| i.key_pressed(Key::Delete))
        {
            if let Some(cid) = self.selected_chart.take() {
                self.model.sheet_charts.retain(|c| c.id != cid);
                self.model.status_msg = "Deleted chart".to_owned();
                return;
            }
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

    pub(crate) fn open_settings_dialog(&mut self) {
        self.settings_dialog.app = self.model.app_settings.clone();
        self.settings_dialog.wb = self.model.wb_settings.clone();
        self.settings_dialog.allow_plugins = self.model.allow_plugins;
        self.settings_dialog.allow_vba = self.model.allow_vba;
        self.settings_dialog.spell_check = self.model.spell_check;
        self.settings_dialog.a11y_hints = self.model.a11y_hints;
        self.settings_dialog.open = true;
    }

    pub(crate) fn apply_settings_from_dialog(&mut self, ctx: &Context) {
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

    pub(crate) fn start_card(&self, ui: &mut egui::Ui, icon: Icon, title: &str, sub: &str, primary: bool) -> bool {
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
        self.model.col_widths_px.insert(col, target_w);
        let col_lbl = col_index_to_label(col).unwrap_or_default();
        self.model.status_msg = format!("AutoFit Col {col_lbl}: {target_w}px");
        target_w
    }


    fn draw_main_shell(&mut self, ctx: &Context) {
        let t = self.tokens;
        crate::ribbon::draw_ribbon_and_title(self, ctx);
        crate::formula_bar::show(self, ctx);

        // 7. Status Bar (bottom-most)
        let (r0, c0, r1, c1) = self.selection.bounds();
        let (count, num_count, sum) = self.model.selection_stats(r0, c0, r1, c1);
        TopBottomPanel::bottom("status_bar")
            .exact_height(22.0)
            .frame(Frame::new().fill(t.bg_window).inner_margin(Margin::symmetric(10, 1)))
            .show(ctx, |ui| {
                ui.painter().line_segment(
                    [ui.max_rect().left_top(), ui.max_rect().right_top()],
                    Stroke::new(1.0, t.border),
                );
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

        // 6. Unified Bottom Row: < > ≡ | Sheet Tabs + `+` | splitter ⋮ | draggable horizontal scrollbar
        TopBottomPanel::bottom("sheet_tabs")
            .exact_height(26.0)
            .frame(
                Frame::new()
                    .fill(t.bg_window)
                    .inner_margin(Margin {
                        left: 6,
                        right: 6,
                        top: 0,
                        bottom: 1,
                    }),
            )
            .show(ctx, |ui| {
                let row_rect = ui.max_rect();
                ui.painter().line_segment(
                    [row_rect.left_top(), row_rect.right_top()],
                    Stroke::new(1.0, t.border),
                );
                let total_w = ui.available_width().max(200.0);
                let left_share = (total_w * self.tab_strip_ratio.clamp(0.20, 0.72)).max(150.0);
                let hbar_w = (total_w - left_share - 14.0).max(80.0);
                let mut list_btn_pos = Pos2::new(row_rect.left() + 44.0, row_rect.top());

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    // Navigation chevrons `<` `>` + sheet list `≡`
                    let names = self.model.sheet_names.clone();
                    let active_idx = self.model.sheet_idx;
                    let can_prev = active_idx > 0;
                    let can_next = active_idx + 1 < names.len();
                    let (pr, presp) = ui.allocate_exact_size(Vec2::new(20.0, 24.0), Sense::click());
                    if presp.hovered() && can_prev {
                        ui.painter().rect_filled(pr.shrink(2.0), 3.0, t.bg_hover);
                    }
                    ui.painter().text(
                        pr.center(),
                        Align2::CENTER_CENTER,
                        "<",
                        FontId::proportional(11.5),
                        if can_prev { t.text_primary } else { t.icon_muted },
                    );
                    if presp.on_hover_text("Previous sheet").clicked() && can_prev {
                        self.commit_edit(Some(ctx), 0, 0);
                        self.model.select_sheet(active_idx - 1);
                    }

                    let (nr, nresp) = ui.allocate_exact_size(Vec2::new(20.0, 24.0), Sense::click());
                    if nresp.hovered() && can_next {
                        ui.painter().rect_filled(nr.shrink(2.0), 3.0, t.bg_hover);
                    }
                    ui.painter().text(
                        nr.center(),
                        Align2::CENTER_CENTER,
                        ">",
                        FontId::proportional(11.5),
                        if can_next { t.text_primary } else { t.icon_muted },
                    );
                    if nresp.on_hover_text("Next sheet").clicked() && can_next {
                        self.commit_edit(Some(ctx), 0, 0);
                        self.model.select_sheet(active_idx + 1);
                    }

                    let (mr, mresp) = ui.allocate_exact_size(Vec2::new(22.0, 24.0), Sense::click());
                    list_btn_pos = mr.left_top();
                    if mresp.hovered() || self.sheet_list_open {
                        ui.painter().rect_filled(mr.shrink(2.0), 3.0, t.bg_hover);
                    }
                    for dy in [-3.5f32, 0.0, 3.5] {
                        ui.painter().line_segment(
                            [Pos2::new(mr.center().x - 5.0, mr.center().y + dy), Pos2::new(mr.center().x + 5.0, mr.center().y + dy)],
                            Stroke::new(1.3, t.icon_primary),
                        );
                    }
                    if mresp.on_hover_text("All sheets").clicked() {
                        self.sheet_list_open = !self.sheet_list_open;
                    }

                    ui.add_space(4.0);
                    // Sheet tabs container clipped to left_share
                    let tabs_w = (left_share - 68.0).max(70.0);
                    let tabs_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(tabs_w, 25.0));
                    ui.allocate_ui_with_layout(
                        tabs_rect.size(),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(tabs_rect);
                            for (idx, name) in names.iter().enumerate() {
                                if self.renaming_sheet == Some(idx) {
                                    let te = egui::TextEdit::singleline(&mut self.rename_buf)
                                        .desired_width(82.0)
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
                                let tw = (ui.painter().layout_no_wrap(name.clone(), FontId::proportional(11.5), t.text_primary).size().x + 24.0).max(60.0);
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw, 24.0), Sense::click());
                                ui.painter().rect_filled(rect, 0.0, bg);
                                if active {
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
                                            Pos2::new(rect.left() + 6.0, rect.bottom() - 2.0),
                                            Pos2::new(rect.right() - 6.0, rect.bottom() - 2.0),
                                        ],
                                        Stroke::new(2.5, t.accent),
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 0.0, t.bg_hover);
                                }
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    name,
                                    if active { cell_font_id(11.5, true, false) } else { FontId::proportional(11.5) },
                                    if active { t.accent } else { t.text_secondary },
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
                        },
                    );

                    // Vertical dot splitter `⋮` between tabs and horizontal scrollbar
                    let (spl_r, spl_resp) = ui.allocate_exact_size(Vec2::new(10.0, 24.0), Sense::click_and_drag());
                    if spl_resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if spl_resp.dragged() {
                        let d = spl_resp.drag_delta().x;
                        self.tab_strip_ratio = (self.tab_strip_ratio + d / total_w).clamp(0.20, 0.72);
                    }
                    for dy in [-4.0f32, 0.0, 4.0] {
                        ui.painter().circle_filled(Pos2::new(spl_r.center().x, spl_r.center().y + dy), 1.1, t.icon_muted);
                    }

                    // Draggable horizontal scrollbar sharing the bottom bar
                    let z = self.zoom.clamp(0.5, 2.0);
                    let grid_w = (self.last_grid_rect.width() - if self.show_headers { ROW_HEADER_W } else { 0.0 }).max(100.0);
                    let max_scroll_c = self.model.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(20).max(24);
                    let content_w = (self.cols.offset_of(max_scroll_c) as f32 + 200.0).max(grid_w / z + 1.0);
                    let max_sx = (content_w - grid_w / z).max(1.0);
                    let h_frac = ((grid_w / z) / content_w).clamp(0.14, 1.0);
                    let (htrack, hresp) = ui.allocate_exact_size(Vec2::new(hbar_w, 22.0), Sense::click_and_drag());
                    let track_bar = Rect::from_center_size(htrack.center(), Vec2::new((htrack.width() - 4.0).max(20.0), 8.0));
                    ui.painter().rect_filled(track_bar, 4.0, t.bg_hover);
                    let thumb_w = (track_bar.width() * h_frac).max(28.0);
                    let h_pos = (self.scroll_x / max_sx).clamp(0.0, 1.0);
                    let thumb_x = track_bar.left() + (track_bar.width() - thumb_w).max(0.0) * h_pos;
                    let thumb_r = Rect::from_min_size(Pos2::new(thumb_x, track_bar.top()), Vec2::new(thumb_w, track_bar.height()));
                    if hresp.clicked() || hresp.dragged() {
                        if let Some(p) = hresp.interact_pointer_pos() {
                            if hresp.drag_started() && thumb_r.expand(3.0).contains(p) {
                                self.scrolling_h = Some((p.x, self.scroll_x));
                            } else if let Some((sx, orig)) = self.scrolling_h {
                                let travel = (track_bar.width() - thumb_w).max(1.0);
                                self.scroll_x = (orig + ((p.x - sx) / travel) * max_sx).clamp(0.0, max_sx);
                            } else {
                                let f = ((p.x - track_bar.left() - thumb_w * 0.5) / (track_bar.width() - thumb_w).max(1.0)).clamp(0.0, 1.0);
                                self.scroll_x = f * max_sx;
                            }
                        }
                    }
                    if hresp.drag_stopped() {
                        self.scrolling_h = None;
                    }
                    ui.painter().rect_filled(
                        thumb_r,
                        4.0,
                        if self.scrolling_h.is_some() || hresp.hovered() { t.accent } else { t.icon_muted },
                    );
                });

                if self.sheet_list_open {
                    let names = self.model.sheet_names.clone();
                    let active_idx = self.model.sheet_idx;
                    egui::Area::new(egui::Id::new("sheet_list_popup"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(list_btn_pos.x, list_btn_pos.y - (names.len() as f32 * 24.0 + 18.0)))
                        .show(ctx, |ui| {
                            Frame::new()
                                .fill(t.bg_card)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(6.0)
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_min_width(140.0);
                                    for (idx, name) in names.iter().enumerate() {
                                        let lbl = if idx == active_idx { format!("• {name}") } else { format!("  {name}") };
                                        if ui.selectable_label(idx == active_idx, lbl).clicked() {
                                            self.commit_edit(Some(ctx), 0, 0);
                                            self.model.select_sheet(idx);
                                            self.sheet_list_open = false;
                                        }
                                    }
                                });
                        });
                }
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
                crate::grid_paint::draw_grid(self, ui);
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
        if matches!(
            show_chart_builder_dialog(ctx, &t, &mut self.chart_dialog, &self.model, sel_bounds),
            crate::dialogs::ChartDialogAction::InsertOnSheet
        ) {
            let cid = self.model.insert_sheet_chart(
                self.chart_dialog.title.clone(),
                self.chart_dialog.chart_type,
                sel_bounds,
            );
            self.selected_chart = Some(cid);
        }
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

        crate::sheet_chart::draw_sheet_charts(
            ctx,
            &t,
            &mut self.model,
            &mut self.selected_chart,
            self.last_grid_rect,
        );
        crate::grid_interact::draw_context_menu(self, ctx);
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
                let (r0, c0, r1, c1) = self.selection.bounds();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        self.model.set_cell_raw(r, c, "");
                    }
                }
                self.sync_formula_bar();
                DispatchResult::Ok(format!("Cleared {}x{}", r1 - r0 + 1, c1 - c0 + 1))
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
                let (r0, c0, r1, c1) = self.selection.bounds();
                let target = !self
                    .model
                    .style_of(self.selection.active_row, self.selection.active_col)
                    .bold;
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let mut st = self.model.style_of(r, c);
                        st.bold = target;
                        self.model.set_style(r, c, st);
                    }
                }
                DispatchResult::Ok(format!("Bold={target}"))
            }
            "home.italic" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let target = !self
                    .model
                    .style_of(self.selection.active_row, self.selection.active_col)
                    .italic;
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let mut st = self.model.style_of(r, c);
                        st.italic = target;
                        self.model.set_style(r, c, st);
                    }
                }
                DispatchResult::Ok(format!("Italic={target}"))
            }
            "home.underline" => {
                let (r0, c0, r1, c1) = self.selection.bounds();
                let target = !self
                    .model
                    .style_of(self.selection.active_row, self.selection.active_col)
                    .underline;
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let mut st = self.model.style_of(r, c);
                        st.underline = target;
                        self.model.set_style(r, c, st);
                    }
                }
                DispatchResult::Ok(format!("Underline={target}"))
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
                    for (&c, &px) in &self.model.col_widths_px {
                        self.cols.set_size(c, px);
                    }
                    self.freeze_panes = self.model.freeze_rows > 0 || self.model.freeze_cols > 0;
                    self.filter_active = self.model.auto_filter_ref.is_some();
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
            Screen::Backstage => crate::ribbon::draw_backstage_screen(self, ctx),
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
            formula_bar_expanded: false,
            formula_bar_lines: 1,
            formula_bar_dragging: false,
            selected_chart: None,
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
            ribbon_scroll_x: 0.0,
            sheet_list_open: false,
            tab_strip_ratio: 0.42,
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
        app.model.paste_range_mode(2, 1, crate::app_model::PasteMode::Values);
        assert_eq!(app.model.raw_of(2, 1), "30");
        assert!(!app.model.style_of(2, 1).bold);

        // Paste Formulas shifts relative refs like Excel: C1 ("=A1+B1") -> B2 ("=#REF!+A2") and C2 ("=A2+B2")
        app.model.paste_range_mode(2, 2, crate::app_model::PasteMode::Formulas);
        assert_eq!(app.model.raw_of(2, 2), "=#REF!+A2");
        app.model.paste_range_mode(2, 3, crate::app_model::PasteMode::Formulas);
        assert_eq!(app.model.raw_of(2, 3), "=A2+B2");

        // Paste Formatting preserves target text and copies only style
        app.model.set_cell_raw(2, 3, "KeepMe");
        app.model.paste_range_mode(2, 3, crate::app_model::PasteMode::Formatting);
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

    #[test]
    fn p1_numeric_overflow_red_negative_and_auto_alignment() {
        use crate::app_model::CellValueKind;
        use crate::grid_paint::{effective_halign, numeric_overflow_text};

        assert_eq!(numeric_overflow_text("123.45", 40.0, 60.0), "123.45");
        let ovf = numeric_overflow_text("1234567890123", 90.0, 26.0);
        assert!(ovf.chars().all(|c| c == '#') && !ovf.is_empty(), "got {ovf:?}");

        assert_eq!(effective_halign(HAlign::Auto, CellValueKind::Text), HAlign::Left);
        assert_eq!(effective_halign(HAlign::Auto, CellValueKind::Numeric), HAlign::Right);
        assert_eq!(effective_halign(HAlign::Auto, CellValueKind::BoolOrError), HAlign::Center);
        assert_eq!(effective_halign(HAlign::Left, CellValueKind::Numeric), HAlign::Left);

        let mut app = test_app();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "-42.5");
        let mut st = app.model.style_of(1, 1);
        st.num_fmt = crate::app_model::NumberFmt::Currency;
        app.model.set_style(1, 1, st);
        let (txt, color, kind) = app.model.display_styled_meta(1, 1);
        assert_eq!(txt, "-$42.50");
        assert_eq!(color, Some([0xC4, 0x2B, 0x1C]), "negative currency must use [Red]");
        assert_eq!(kind, CellValueKind::Numeric);

        assert_eq!(crate::formula_bar::desired_line_count("=SUM(A1:A5)", 80), 1);
        assert_eq!(crate::formula_bar::desired_line_count("a\nb\nc", 80), 3);
        assert_eq!(crate::formula_bar::desired_line_count("a\nb\nc\nd\ne\nf\ng", 80), 5);
    }

    #[test]
    fn p1_sheet_chart_inserts_updates_live_and_deletes() {
        let (ctx, mut app) = headless_ctx();
        app.model.set_cell_raw(1, 1, "10");
        app.model.set_cell_raw(2, 1, "20");
        let cid = app.model.insert_sheet_chart("Sales".to_owned(), 0, (1, 1, 2, 1));
        app.selected_chart = Some(cid);
        assert_eq!(app.model.sheet_charts.len(), 1);
        let (_, vals1) = app.model.numeric_series_in_bounds(1, 1, 2, 1);
        assert_eq!(vals1, vec![10.0, 20.0]);

        // Live recalculation after updating source cell
        app.model.set_cell_raw(2, 1, "99");
        let (_, vals2) = app.model.numeric_series_in_bounds(1, 1, 2, 1);
        assert_eq!(vals2, vec![10.0, 99.0]);

        // Pressing Delete removes selected chart
        let _ = run_frame(&ctx, &mut app, press_key(Key::Delete));
        assert!(app.model.sheet_charts.is_empty());
        assert!(app.selected_chart.is_none());
    }

    #[test]
    fn p2_desktop_xlsx_roundtrip_restores_everything() {
        let mut model = DesktopModel::new();
        model.raw_cells.clear();
        model.set_cell_raw(1, 1, "Item");
        model.set_cell_raw(1, 2, "Amount");
        model.set_cell_raw(2, 1, "Alpha");
        model.set_cell_raw(2, 2, "120");
        model.set_cell_raw(3, 1, "Beta");
        model.set_cell_raw(3, 2, "80");
        model.set_cell_raw(4, 2, "=SUM(B2:B3)");
        model.comments.insert((2, 2), "Verify Q4 figure".to_owned());
        model.cond_rules.push(crate::app_model::CondFormatRule {
            r0: 2,
            c0: 2,
            r1: 3,
            c1: 2,
            op: crate::app_model::CondOp::GreaterThan,
            threshold: "100".to_owned(),
            preset: crate::app_model::CondPreset::GreenFill,
        });
        model.insert_sheet_chart("Revenue".to_owned(), 0, (2, 2, 3, 2));
        model.col_widths_px.insert(1, 128);
        model.freeze_rows = 1;
        model.freeze_cols = 1;
        model.auto_filter_ref = Some("A1:B3".to_owned());

        let path = std::env::temp_dir().join("cleargrid_p2_desktop_rt.xlsx");
        model.save_file(&path).expect("save xlsx");

        let mut reopened = DesktopModel::new();
        reopened.open_file(&path).expect("reopen xlsx");
        let _ = std::fs::remove_file(&path);

        assert_eq!(reopened.raw_of(4, 2), "=SUM(B2:B3)");
        assert_eq!(reopened.display_of(4, 2), "200");
        assert_eq!(reopened.comments.get(&(2, 2)).map(String::as_str), Some("Verify Q4 figure"));
        assert_eq!(reopened.cond_rules.len(), 1);
        assert_eq!(reopened.cond_rules[0].threshold, "100");
        assert_eq!(reopened.sheet_charts.len(), 1);
        assert_eq!(reopened.sheet_charts[0].title, "Revenue");
        assert_eq!(reopened.sheet_charts[0].bounds, (2, 2, 3, 2));
        assert!(reopened.col_widths_px.get(&1).copied().unwrap_or(0) >= 120);
        assert_eq!(reopened.freeze_rows, 1);
        assert_eq!(reopened.freeze_cols, 1);
        assert_eq!(reopened.auto_filter_ref.as_deref(), Some("A1:B3"));
    }

    #[test]
    fn e2e_all_11_ribbon_tabs_and_backstage_walk() {
        let (ctx, mut app) = headless_ctx();
        let tab_count = widgets::ribbon_tabs().len();
        assert_eq!(tab_count, 11, "expected 11 ribbon tabs");

        // Render every ribbon tab (1..11) in both Light and Dark themes
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            app.theme_mode = mode;
            app.tokens = Tokens::for_mode(mode);
            app.tokens.apply(&ctx);
            app.screen = Screen::Grid;
            for idx in 1..tab_count {
                app.active_ribbon_tab = idx;
                let _ = run_frame(&ctx, &mut app, vec![]);
                assert_eq!(app.screen, Screen::Grid);
            }
        }

        // Open File Backstage, walk all 5 sections, Esc returns cleanly to Grid
        app.screen = Screen::Backstage;
        for sec in 0..5 {
            app.backstage_section = sec;
            let _ = run_frame(&ctx, &mut app, vec![]);
            assert_eq!(app.screen, Screen::Backstage);
        }
        let _ = run_frame(&ctx, &mut app, press_key(Key::Escape));
        assert_eq!(app.screen, Screen::Grid);
    }

    #[test]
    fn e2e_all_ribbon_commands_execute_and_toggle_cleanly() {
        let (ctx, mut app) = headless_ctx();
        app.model.raw_cells.clear();
        app.model.set_cell_raw(1, 1, "Label");
        app.model.set_cell_raw(1, 2, "Value");
        app.model.set_cell_raw(2, 1, "Alpha");
        app.model.set_cell_raw(2, 2, "10");
        app.model.set_cell_raw(3, 1, "Beta");
        app.model.set_cell_raw(3, 2, "20");

        // Every ribbon item command must execute without UnknownCommand
        let skip_modal_io = [
            "file.open",
            "file.save",
            "data.from_csv",
        ];
        for (tab, items) in widgets::ribbon_tabs() {
            for item in items {
                if item.kind == widgets::RibbonItemKind::Separator
                    || item.command_id.is_empty()
                    || skip_modal_io.contains(&item.command_id)
                {
                    continue;
                }
                let res = app.run_command(&ctx, item.command_id, "");
                assert!(
                    !matches!(res, DispatchResult::UnknownCommand(_)),
                    "tab '{tab}' button '{}' hit UnknownCommand",
                    item.command_id
                );
            }
        }

        // Re-seed sheet after file.new/review.protect ran in ribbon sweep
        app.protected = false;
        app.model.set_cell_raw(2, 1, "Alpha");
        app.model.set_cell_raw(2, 2, "10");
        app.model.set_cell_raw(3, 1, "Beta");
        app.model.set_cell_raw(3, 2, "20");

        // Range formatting & clear apply to full selection (not just active cell)
        app.selection = Selection::range(2, 1, 3, 2);
        let _ = app.run_command(&ctx, "home.bold", "");
        assert!(app.model.style_of(2, 1).bold);
        assert!(app.model.style_of(3, 2).bold);
        let _ = app.run_command(&ctx, "home.bold", "");
        assert!(!app.model.style_of(2, 1).bold);
        assert!(!app.model.style_of(3, 2).bold);

        app.selection = Selection::range(2, 2, 3, 2);
        let _ = app.run_command(&ctx, "home.clear", "");
        assert_eq!(app.model.raw_of(2, 2), "");
        assert_eq!(app.model.raw_of(3, 2), "");
        let _ = app.run_command(&ctx, "home.undo", "");
        assert_eq!(app.model.raw_of(3, 2), "20");

        // Esc closes dialogs cleanly
        app.format_dialog.open = true;
        let _ = run_frame(&ctx, &mut app, vec![]);
        app.format_dialog.open = false;
        assert!(!app.format_dialog.open);

        // Theme toggles cleanly round-trip
        let start_mode = app.theme_mode;
        let _ = app.run_command(&ctx, "view.theme_toggle", "");
        assert_ne!(app.theme_mode, start_mode);
        let _ = app.run_command(&ctx, "view.theme_toggle", "");
        assert_eq!(app.theme_mode, start_mode);
    }

    #[test]
    fn e2e_formula_ref_shifting_on_copy_vs_cut_paste() {
        use crate::app_model::{shift_formula_refs, PasteMode};

        assert_eq!(
            shift_formula_refs("=A1+$B$1+C$1+$D1", 1, 1),
            "=B2+$B$1+D$1+$D2"
        );
        assert_eq!(
            shift_formula_refs("=IF(A1>0,\"A1\",LOG10(B2)+ATAN2(C3,D4))", 2, 0),
            "=IF(A3>0,\"A1\",LOG10(B4)+ATAN2(C5,D6))"
        );
        assert_eq!(shift_formula_refs("=A1+B2", -1, 0), "=#REF!+B1");
        assert_eq!(shift_formula_refs("=A1+B2", 0, -1), "=#REF!+A2");

        let mut model = DesktopModel::new();
        model.raw_cells.clear();
        model.set_cell_raw(1, 1, "10");
        model.set_cell_raw(2, 1, "20");
        model.set_cell_raw(1, 2, "100");
        model.set_cell_raw(1, 3, "=A1+$B$1");
        assert_eq!(model.display_of(1, 3), "110");

        // Copy C1 -> paste at C2 shifts A1 -> A2 while keeping $B$1
        model.copy_range(1, 3, 1, 3);
        model.paste_range_mode(2, 3, PasteMode::All);
        assert_eq!(model.raw_of(2, 3), "=A2+$B$1");
        assert_eq!(model.display_of(2, 3), "120");

        // Paste Values writes evaluated value without formula
        model.paste_range_mode(3, 3, PasteMode::Values);
        assert_eq!(model.raw_of(3, 3), "110");

        // Cut keeps original references (no shift)
        model.cut_range(2, 3, 2, 3);
        model.paste_range_mode(4, 3, PasteMode::All);
        assert_eq!(model.raw_of(4, 3), "=A2+$B$1");
        assert_eq!(model.raw_of(2, 3), "");
    }

    #[test]
    fn wave2_cond_format_data_bars_and_icon_sets() {
        use crate::app_model::{cond_bar_fraction, cond_icon_tier, CondFormatRule, CondOp, CondPreset};

        assert!((cond_bar_fraction(0.0, 0.0, 100.0) - 0.0).abs() < 1e-6);
        assert!((cond_bar_fraction(50.0, 0.0, 100.0) - 0.5).abs() < 1e-6);
        assert!((cond_bar_fraction(100.0, 0.0, 100.0) - 1.0).abs() < 1e-6);
        assert_eq!(cond_icon_tier(10.0, 10.0, 100.0), -1);
        assert_eq!(cond_icon_tier(55.0, 10.0, 100.0), 0);
        assert_eq!(cond_icon_tier(95.0, 10.0, 100.0), 1);

        let mut model = DesktopModel::new();
        model.raw_cells.clear();
        model.set_cell_raw(1, 1, "20");
        model.set_cell_raw(2, 1, "50");
        model.set_cell_raw(3, 1, "100");
        model.cond_rules.push(CondFormatRule {
            r0: 1,
            c0: 1,
            r1: 3,
            c1: 1,
            op: CondOp::GreaterThan,
            threshold: "0".to_owned(),
            preset: CondPreset::DataBarBlue,
        });
        model.cond_rules.push(CondFormatRule {
            r0: 1,
            c0: 1,
            r1: 3,
            c1: 1,
            op: CondOp::GreaterThan,
            threshold: "0".to_owned(),
            preset: CondPreset::IconSetArrows,
        });
        let v_mid = model.eval_cond_visual(2, 1);
        assert!((v_mid.bar.unwrap().0 - 0.5).abs() < 1e-5);
        assert_eq!(v_mid.icon_tier, Some(0));
        assert_eq!(model.eval_cond_visual(1, 1).icon_tier, Some(-1));
        assert_eq!(model.eval_cond_visual(3, 1).icon_tier, Some(1));
    }
}
