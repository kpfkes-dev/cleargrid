#![forbid(unsafe_code)]

use crate::dto::*;
use crate::fn_docs::fn_catalog;
use crate::studio_helpers::*;
use auditing_views::{
    audit_workbook_risk_with_errors, evaluate_formula_steps, xray_trace_formula, RiskSeverity,
    RiskSheetInput,
};
use calc_graph::{EvalContext, FunctionHandler};
use engine_core::{
    resolve_table_ref, CellCoord, CellError, CellRange1, CellValue, Col0, Col1, DateSystem,
    NamedRange, Row0, Row1, TableDef,
};
use functions_core::CoreFunctions;
use i18n_locales::{locale_spec, supported_locales, Direction, LocaleSpec};
use serde_json::{json, Value};
use settings_engine::{CalcMode, RefStyle, ThemeMode};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use xlsx_io::{
    export_cgrid, import_cgrid, read_package, write_package, CellEntry, CellStyleSpec, ChartAnchor,
    ChartSeriesSpec, PackageKind, SavedSqlQuery, SheetChartSpec, SheetComment, SheetCondRule,
    SheetModel, WorkbookPackage, ZipLimits,
};

mod borders;
mod calc;
mod demo;
mod dispatch;
mod formula_rewrite;
mod history;
mod io;
mod pivot_search;
mod snapshot;
mod templates;
mod validation_filter;

use self::borders::*;
use self::history::{RawDelta, UndoEntry};
use self::validation_filter::*;

pub const DEFAULT_COL_W: u32 = 96;
pub const DEFAULT_ROW_H: u32 = 22;

#[derive(Debug, Clone)]
pub struct CellMeta {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub underline_style: String,
    pub strikethrough: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub font_family: String,
    pub font_size: u16,
    pub fg_color: String,
    pub bg_color: String,
    pub pattern_type: String,
    pub pattern_color: String,
    pub h_align: String,
    pub v_align: String,
    pub wrap: bool,
    pub shrink_to_fit: bool,
    pub text_rotation: i16,
    pub reading_order: String,
    pub indent: u8,
    pub border: String,
    pub locked: bool,
    pub hidden_formula: bool,
    pub num_fmt: String,
    pub custom_fmt: String,
    pub comment: Option<String>,
    pub comment_author: String,
    pub hyperlink: Option<String>,
    pub sparkline_range: Option<String>,
    pub checkbox: Option<bool>,
}

impl Default for CellMeta {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            underline_style: "none".to_owned(),
            strikethrough: false,
            superscript: false,
            subscript: false,
            font_family: "Inter".to_owned(),
            font_size: 11,
            fg_color: String::new(),
            bg_color: String::new(),
            pattern_type: "none".to_owned(),
            pattern_color: String::new(),
            h_align: "auto".to_owned(),
            v_align: "middle".to_owned(),
            wrap: false,
            shrink_to_fit: false,
            text_rotation: 0,
            reading_order: "context".to_owned(),
            indent: 0,
            border: "none".to_owned(),
            locked: true,
            hidden_formula: false,
            num_fmt: "general".to_owned(),
            custom_fmt: String::new(),
            comment: None,
            comment_author: "Analyst".to_owned(),
            hyperlink: None,
            sparkline_range: None,
            checkbox: None,
        }
    }
}






#[derive(Debug, Clone)]
pub struct SheetExtra {
    pub raw_cells: BTreeMap<(u32, u32), String>,
    pub meta: BTreeMap<(u32, u32), CellMeta>,
    pub col_widths: BTreeMap<u32, u32>,
    pub row_heights: BTreeMap<u32, u32>,
    pub hidden_rows: BTreeSet<u32>,
    pub hidden_cols: BTreeSet<u32>,
    pub freeze_rows: u32,
    pub freeze_cols: u32,
    pub filter_range: Option<(u32, u32, u32, u32)>,
    pub filter_hidden: BTreeMap<u32, BTreeSet<String>>,
    pub filter_conditions: BTreeMap<u32, FilterConditionDto>,
    pub data_validations: Vec<DataValidationDto>,
    pub merged: Vec<(u32, u32, u32, u32)>,
    pub cond_rules: Vec<CondRuleDto>,
    pub charts: Vec<ChartSpecInternal>,
    pub strokes: Vec<DrawingStrokeDto>,
    pub protected: bool,
    pub eval_us: BTreeMap<(u32, u32), u64>,
    pub pkg_visibility: String,
    pub pkg_row_heights_pt: BTreeMap<u32, f64>,
    pub pkg_sheet_protection_xml: Option<Arc<String>>,
    pub pkg_data_validations_xml: Option<Arc<String>>,
    pub pkg_hyperlinks_xml: Option<Arc<String>>,
    pub pkg_table_parts_xml: Option<Arc<String>>,
    pub pkg_tables: Vec<TableDef>,
    pub pkg_extra_sheet_xml: Arc<Vec<String>>,
    pub pkg_extra_sheet_xmlns: Arc<Vec<String>>,
    pub pkg_rich_strings: Arc<BTreeMap<CellCoord, String>>,
    pub pkg_formula_xml: Arc<BTreeMap<CellCoord, String>>,
    pub pkg_cell_cm: Arc<BTreeMap<CellCoord, String>>,
    pub pkg_extra_sheet_rels: Arc<Vec<String>>,
    pub pkg_chart_series: BTreeMap<usize, Vec<ChartSeriesSpec>>,
    pub pkg_chart_anchors: BTreeMap<usize, ChartAnchor>,
}

impl Default for SheetExtra {
    fn default() -> Self {
        Self {
            raw_cells: BTreeMap::new(),
            meta: BTreeMap::new(),
            col_widths: BTreeMap::new(),
            row_heights: BTreeMap::new(),
            hidden_rows: BTreeSet::new(),
            hidden_cols: BTreeSet::new(),
            freeze_rows: 0,
            freeze_cols: 0,
            filter_range: None,
            filter_hidden: BTreeMap::new(),
            filter_conditions: BTreeMap::new(),
            data_validations: Vec::new(),
            merged: Vec::new(),
            cond_rules: Vec::new(),
            charts: Vec::new(),
            strokes: Vec::new(),
            protected: false,
            eval_us: BTreeMap::new(),
            pkg_visibility: "visible".to_owned(),
            pkg_row_heights_pt: BTreeMap::new(),
            pkg_sheet_protection_xml: None,
            pkg_data_validations_xml: None,
            pkg_hyperlinks_xml: None,
            pkg_table_parts_xml: None,
            pkg_tables: Vec::new(),
            pkg_extra_sheet_xml: Arc::new(Vec::new()),
            pkg_extra_sheet_xmlns: Arc::new(Vec::new()),
            pkg_rich_strings: Arc::new(BTreeMap::new()),
            pkg_formula_xml: Arc::new(BTreeMap::new()),
            pkg_cell_cm: Arc::new(BTreeMap::new()),
            pkg_extra_sheet_rels: Arc::new(Vec::new()),
            pkg_chart_series: BTreeMap::new(),
            pkg_chart_anchors: BTreeMap::new(),
        }
    }
}






#[derive(Debug, Clone)]
pub struct ChartSpecInternal {
    pub id: u32,
    pub title: String,
    pub subtitle: String,
    pub chart_type: String,
    pub range: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone)]
pub struct ClipboardCell {
    pub dr: u32,
    pub dc: u32,
    pub raw: String,
    pub display: String,
    pub num_val: Option<f64>,
    pub source_sheet: String,
    pub source_r: u32,
    pub source_c: u32,
    pub source_col_w: Option<u32>,
    pub meta: CellMeta,
}

#[derive(Debug, Clone)]
pub struct UndoFrame {
    pub sheets_order: Vec<String>,
    pub active_sheet: String,
    pub extras: BTreeMap<String, SheetExtra>,
    pub named_ranges: Vec<NamedRangeDto>,
    pub pkg_defined_names: Vec<NamedRange>,
    pub sql_queries: Vec<SavedSqlQuery>,
    pub pr_branch: Option<PrBranchInternal>,
    pub pivot: PivotConfigDto,
    pub pkg_date_system: DateSystem,
    pub active_row: u32,
    pub active_col: u32,
    pub sel_r0: u32,
    pub sel_c0: u32,
    pub sel_r1: u32,
    pub sel_c1: u32,
    pub rev: u64,
}

#[derive(Clone)]
pub(crate) struct UiStringsCacheEntry {
    pub(crate) language: String,
    pub(crate) map: Arc<BTreeMap<String, String>>,
}

#[derive(Clone)]
pub(crate) struct RiskCacheEntry {
    pub(crate) generation: u64,
    pub(crate) sheet: String,
    pub(crate) value: Arc<(u32, String, Vec<RiskFindingDto>)>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct StatsCacheKey {
    pub(crate) generation: u64,
    pub(crate) sheet: String,
    pub(crate) r0: u32,
    pub(crate) c0: u32,
    pub(crate) r1: u32,
    pub(crate) c1: u32,
}

#[derive(Clone)]
pub(crate) struct StatsCacheEntry {
    pub(crate) key: StatsCacheKey,
    pub(crate) stats: SelectionStatsDto,
}

#[derive(Debug, Clone)]
pub struct PrBranchInternal {
    pub name: String,
    pub title: String,
    pub diffs: Vec<PrCellDiffDto>,
}

pub struct StudioState {
    pub file_name: String,
    pub file_path: Option<String>,
    pub dirty: bool,
    pub sheets_order: Vec<String>,
    pub active_sheet: String,
    pub extras: BTreeMap<String, SheetExtra>,
    pub calc_cache: BTreeMap<String, BTreeMap<(u32, u32), CellValue>>,
    #[allow(clippy::type_complexity)]
    pub spill_origins: BTreeMap<String, BTreeMap<(u32, u32), (u32, u32)>>,
    pub named_ranges: Vec<NamedRangeDto>,
    pub sql_queries: Vec<SavedSqlQuery>,
    pub active_row: u32,
    pub active_col: u32,
    pub sel_r0: u32,
    pub sel_c0: u32,
    pub sel_r1: u32,
    pub sel_c1: u32,
    pub active_eval_ms: f64,
    pub zoom: u16,
    pub undo_stack: VecDeque<UndoEntry>,
    pub redo_stack: VecDeque<UndoEntry>,
    pub(crate) content_generation: u64,
    pub(crate) ui_strings_cache: RefCell<Option<UiStringsCacheEntry>>,
    pub(crate) risk_cache: RefCell<Option<RiskCacheEntry>>,
    pub(crate) stats_cache: RefCell<Option<StatsCacheEntry>>,
    pub(crate) edit_rev: u64,
    pub(crate) saved_rev: Option<u64>,
    pub(crate) rev_seq: u64,
    pub clipboard: Vec<ClipboardCell>,
    pub clip_origin: (u32, u32),
    pub clip_is_cut: bool,
    pub clip_tsv: String,
    pub format_painter: Option<CellMeta>,
    pub pr_branch: Option<PrBranchInternal>,
    pub pivot: PivotConfigDto,
    pub recent_files: Vec<RecentFileDto>,
    pub settings: SettingsDto,
    pub trace_mode: String,
    pub trace_precedents: Vec<String>,
    pub trace_dependents: Vec<String>,
    pub status_message: String,
    pub draw_tool: String,
    pub draw_color: String,
    pub next_id: u32,
    pub pkg_kind: PackageKind,
    pub pkg_date_system: DateSystem,
    pub pkg_defined_names: Vec<NamedRange>,
    pub pkg_passthrough_parts: BTreeMap<String, Vec<u8>>,
    pub pkg_extra_content_types: Vec<String>,
    pub pkg_extra_workbook_rels: Vec<String>,
    pub pkg_extra_workbook_xml: Vec<String>,
    pub pkg_extra_workbook_xmlns: Vec<String>,
    pub pkg_passthrough_sheet_tags: Vec<(usize, String)>,
    pub strict_xlsx_functions: bool,
    pub cycle_nodes: BTreeSet<(usize, (u32, u32))>,
    #[allow(dead_code)]
    pub bridge: agent_bridge::BridgeSession,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::new_demo()
    }
}

impl StudioState {
    pub(crate) fn bump_content_generation(&mut self) {
        self.content_generation = self.content_generation.wrapping_add(1);
    }

    fn capture_undo_frame(&self) -> UndoFrame {
        UndoFrame {
            sheets_order: self.sheets_order.clone(),
            active_sheet: self.active_sheet.clone(),
            extras: self.extras.clone(),
            named_ranges: self.named_ranges.clone(),
            pkg_defined_names: self.pkg_defined_names.clone(),
            sql_queries: self.sql_queries.clone(),
            pr_branch: self.pr_branch.clone(),
            pivot: self.pivot.clone(),
            pkg_date_system: self.pkg_date_system,
            active_row: self.active_row,
            active_col: self.active_col,
            sel_r0: self.sel_r0,
            sel_c0: self.sel_c0,
            sel_r1: self.sel_r1,
            sel_c1: self.sel_c1,
            rev: self.edit_rev,
        }
    }

    fn restore_undo_frame(&mut self, frame: UndoFrame) {
        self.sheets_order = frame.sheets_order;
        self.active_sheet = frame.active_sheet;
        self.extras = frame.extras;
        self.named_ranges = frame.named_ranges;
        self.pkg_defined_names = frame.pkg_defined_names;
        self.sql_queries = frame.sql_queries;
        self.pr_branch = frame.pr_branch;
        self.pivot = frame.pivot;
        self.pkg_date_system = frame.pkg_date_system;
        self.active_row = frame.active_row;
        self.active_col = frame.active_col;
        self.sel_r0 = frame.sel_r0;
        self.sel_c0 = frame.sel_c0;
        self.sel_r1 = frame.sel_r1;
        self.sel_c1 = frame.sel_c1;
        self.edit_rev = frame.rev;
        self.bump_content_generation();
        self.sync_dirty_flag();
    }

    pub(crate) fn sync_dirty_flag(&mut self) {
        self.dirty = self.saved_rev != Some(self.edit_rev);
    }

    pub(crate) fn mark_clean(&mut self) {
        self.saved_rev = Some(self.edit_rev);
        self.dirty = false;
    }

    pub(crate) fn reset_undo_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.rev_seq = 0;
        self.edit_rev = 0;
        self.saved_rev = Some(0);
        self.dirty = false;
        self.bump_content_generation();
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= history::MAX_UNDO_HISTORY {
            self.undo_stack.pop_front();
        }
        let frame = self.capture_undo_frame();
        self.undo_stack.push_back(UndoEntry::FullSnapshot(Box::new(frame)));
        self.redo_stack.clear();
        self.rev_seq = self.rev_seq.wrapping_add(1);
        self.edit_rev = self.rev_seq;
        self.bump_content_generation();
        self.sync_dirty_flag();
    }

    pub(super) fn check_not_protected(&self) -> Result<(), String> {
        let ex = self.active_extra();
        if !ex.protected {
            return Ok(());
        }
        // On a protected sheet, cells explicitly marked `locked = false` remain editable.
        let (r0, c0, r1, c1) = self.selection_bounds();
        let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
            .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
        if area > 0 {
            let unlocked = ex
                .meta
                .iter()
                .filter(|(rc, m)| {
                    let (r, c) = **rc;
                    r >= r0 && r <= r1 && c >= c0 && c <= c1 && !m.locked
                })
                .count() as u64;
            if unlocked == area {
                return Ok(());
            }
        }
        Err("Sheet is protected. Unprotect before editing.".to_owned())
    }

    pub(super) fn check_sheet_protected(&self) -> Result<(), String> {
        if self.active_extra().protected {
            return Err("Sheet is protected. Unprotect before editing.".to_owned());
        }
        Ok(())
    }

    pub(super) fn validate_sheet_name(&self, name: &str, ignore: Option<&str>) -> Result<(), String> {
        if name.is_empty() {
            return Err("Sheet name cannot be empty.".to_owned());
        }
        if name.chars().count() > 31 {
            return Err("Sheet name cannot exceed 31 characters.".to_owned());
        }
        if let Some(bad) = name
            .chars()
            .find(|c| matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        {
            return Err(format!("Sheet name cannot contain '{bad}'."));
        }
        if name.eq_ignore_ascii_case("History") {
            return Err("Sheet name 'History' is reserved.".to_owned());
        }
        let lower = name.to_lowercase();
        if self.sheets_order.iter().any(|s| {
            ignore.is_none_or(|ig| !s.eq_ignore_ascii_case(ig))
                && s.to_lowercase() == lower
        }) {
            return Err(format!("A sheet named '{name}' already exists."));
        }
        Ok(())
    }

    pub fn active_extra(&self) -> &SheetExtra {
        self.extras.get(&self.active_sheet).expect("active sheet exists")
    }

    pub fn active_extra_mut(&mut self) -> &mut SheetExtra {
        self.bump_content_generation();
        let name = self.active_sheet.clone();
        self.extras.entry(name).or_default()
    }
}
