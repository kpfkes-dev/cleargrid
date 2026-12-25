#![forbid(unsafe_code)]

use crate::dto::*;
use crate::fn_docs::fn_catalog;
use crate::studio_helpers::*;
use auditing_views::{
    audit_workbook_risk, evaluate_formula_steps, xray_trace_formula, RiskSeverity, RiskSheetInput,
};
use calc_graph::{EvalContext, FunctionHandler};
use engine_core::{CellCoord, CellError, CellValue, DateSystem};
use functions_core::CoreFunctions;
use i18n_locales::{locale_spec, supported_locales, Direction, LocaleSpec};
use serde_json::{json, Value};
use settings_engine::{CalcMode, RefStyle, ThemeMode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;
use xlsx_io::{
    export_cgrid, import_cgrid, read_package, write_package, CellEntry, CellStyleSpec, PackageKind,
    SheetChartSpec, SheetComment, SheetCondRule, SheetModel, WorkbookPackage, ZipLimits,
};

pub const DEFAULT_COL_W: u32 = 96;
pub const DEFAULT_ROW_H: u32 = 22;

#[derive(Debug, Clone)]
pub struct CellMeta {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub font_family: String,
    pub font_size: u16,
    pub fg_color: String,
    pub bg_color: String,
    pub h_align: String,
    pub v_align: String,
    pub wrap: bool,
    pub indent: u8,
    pub border: String,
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
            strikethrough: false,
            font_family: "Inter".to_owned(),
            font_size: 11,
            fg_color: String::new(),
            bg_color: String::new(),
            h_align: "auto".to_owned(),
            v_align: "middle".to_owned(),
            wrap: false,
            indent: 0,
            border: "none".to_owned(),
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

fn rewrite_formula_refs(formula: &str, target_sheet: &str, is_same_sheet: bool, is_row: bool, at: u32, delta: i64) -> String {
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            out.push(b as char);
            i += 1;
            continue;
        }

        // Check for optional sheet prefix: Name! or 'Name'!
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty() && cand.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.');
            let valid_quoted = cand.len() >= 2 && cand.starts_with('\'') && cand.ends_with('\'');
            if valid_unquoted || valid_quoted {
                let clean = cand.trim_matches('\'');
                apply_here = clean.eq_ignore_ascii_case(target_sheet);
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
            }
        }

        // Try parsing a cell reference or range at ref_start
        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            // Make sure it's not part of a longer identifier before it (unless preceded by !)
            let prev_ok = if prefix_len > 0 {
                true
            } else if i == 0 {
                true
            } else {
                let pb = bytes[i - 1];
                !pb.is_ascii_alphanumeric() && pb != b'_'
            };
            if prev_ok && apply_here {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':') {
                    if let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..]) {
                        let end_pos = after1 + 1 + len2;
                        let next_ok = bytes.get(end_pos).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_');
                        if next_ok {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
                            let (nr1, nc1, nr2, nc2) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta);
                            out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                    }
                } else {
                    let next_ok = bytes.get(after1).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_' && *c != b'(');
                    if next_ok {
                        if prefix_len > 0 {
                            out.push_str(&formula[i..ref_start]);
                        }
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            out.push_str(&fmt_ref(nr, nc, ar1, ac1));
                        } else {
                            out.push_str("#REF!");
                        }
                        i = after1;
                        continue;
                    }
                }
            }
        }

        out.push(b as char);
        i += 1;
    }
    out
}

fn parse_single_ref(s: &str) -> Option<(u32, u32, bool, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let abs_col = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    let abs_row = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    let col_str = &s[col_start..col_start + (i - col_start).min(if abs_row { row_start - 1 - col_start } else { row_start - col_start })];
    let mut col_idx: u32 = 0;
    for ch in col_str.bytes() {
        col_idx = col_idx * 26 + u32::from(ch.to_ascii_uppercase() - b'A' + 1);
    }
    let row_num: u32 = s[row_start..i].parse().ok()?;
    if row_num == 0 || col_idx == 0 {
        return None;
    }
    Some((row_num - 1, col_idx - 1, abs_row, abs_col, i))
}

fn shift_single_coord(r: u32, c: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32)> {
    if is_row {
        if delta > 0 && r >= at {
            Some((r + delta as u32, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        Some((r, c + delta as u32))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> (u32, u32, u32, u32) {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (nlo, c1, nhi, c2)
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (r1, nlo, r2, nhi)
    }
}

fn fmt_ref(r: u32, c: u32, abs_row: bool, abs_col: bool) -> String {
    let mut s = String::new();
    if abs_col {
        s.push('$');
    }
    s.push_str(&col_to_letters(c));
    if abs_row {
        s.push('$');
    }
    s.push_str(&(r + 1).to_string());
    s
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
    pub merged: Vec<(u32, u32, u32, u32)>,
    pub cond_rules: Vec<CondRuleDto>,
    pub charts: Vec<ChartSpecInternal>,
    pub strokes: Vec<DrawingStrokeDto>,
    pub protected: bool,
    pub eval_us: BTreeMap<(u32, u32), u64>,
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
            merged: Vec::new(),
            cond_rules: Vec::new(),
            charts: Vec::new(),
            strokes: Vec::new(),
            protected: false,
            eval_us: BTreeMap::new(),
        }
    }
}

fn rewrite_formula_refs(formula: &str, target_sheet: &str, is_same_sheet: bool, is_row: bool, at: u32, delta: i64) -> String {
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            out.push(b as char);
            i += 1;
            continue;
        }

        // Check for optional sheet prefix: Name! or 'Name'!
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty() && cand.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.');
            let valid_quoted = cand.len() >= 2 && cand.starts_with('\'') && cand.ends_with('\'');
            if valid_unquoted || valid_quoted {
                let clean = cand.trim_matches('\'');
                apply_here = clean.eq_ignore_ascii_case(target_sheet);
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
            }
        }

        // Try parsing a cell reference or range at ref_start
        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            // Make sure it's not part of a longer identifier before it (unless preceded by !)
            let prev_ok = if prefix_len > 0 {
                true
            } else if i == 0 {
                true
            } else {
                let pb = bytes[i - 1];
                !pb.is_ascii_alphanumeric() && pb != b'_'
            };
            if prev_ok && apply_here {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':') {
                    if let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..]) {
                        let end_pos = after1 + 1 + len2;
                        let next_ok = bytes.get(end_pos).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_');
                        if next_ok {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
                            let (nr1, nc1, nr2, nc2) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta);
                            out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                    }
                } else {
                    let next_ok = bytes.get(after1).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_' && *c != b'(');
                    if next_ok {
                        if prefix_len > 0 {
                            out.push_str(&formula[i..ref_start]);
                        }
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            out.push_str(&fmt_ref(nr, nc, ar1, ac1));
                        } else {
                            out.push_str("#REF!");
                        }
                        i = after1;
                        continue;
                    }
                }
            }
        }

        out.push(b as char);
        i += 1;
    }
    out
}

fn parse_single_ref(s: &str) -> Option<(u32, u32, bool, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let abs_col = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    let abs_row = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    let col_str = &s[col_start..col_start + (i - col_start).min(if abs_row { row_start - 1 - col_start } else { row_start - col_start })];
    let mut col_idx: u32 = 0;
    for ch in col_str.bytes() {
        col_idx = col_idx * 26 + u32::from(ch.to_ascii_uppercase() - b'A' + 1);
    }
    let row_num: u32 = s[row_start..i].parse().ok()?;
    if row_num == 0 || col_idx == 0 {
        return None;
    }
    Some((row_num - 1, col_idx - 1, abs_row, abs_col, i))
}

fn shift_single_coord(r: u32, c: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32)> {
    if is_row {
        if delta > 0 && r >= at {
            Some((r + delta as u32, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        Some((r, c + delta as u32))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> (u32, u32, u32, u32) {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (nlo, c1, nhi, c2)
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (r1, nlo, r2, nhi)
    }
}

fn fmt_ref(r: u32, c: u32, abs_row: bool, abs_col: bool) -> String {
    let mut s = String::new();
    if abs_col {
        s.push('$');
    }
    s.push_str(&col_to_letters(c));
    if abs_row {
        s.push('$');
    }
    s.push_str(&(r + 1).to_string());
    s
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
    pub meta: CellMeta,
}

#[derive(Debug, Clone)]
pub struct UndoFrame {
    pub sheets_order: Vec<String>,
    pub active_sheet: String,
    pub extras: BTreeMap<String, SheetExtra>,
    pub named_ranges: Vec<NamedRangeDto>,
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
    pub named_ranges: Vec<NamedRangeDto>,
    pub active_row: u32,
    pub active_col: u32,
    pub sel_r0: u32,
    pub sel_c0: u32,
    pub sel_r1: u32,
    pub sel_c1: u32,
    pub active_eval_ms: f64,
    pub zoom: u16,
    pub undo_stack: Vec<UndoFrame>,
    pub redo_stack: Vec<UndoFrame>,
    pub clipboard: Vec<ClipboardCell>,
    pub clip_origin: (u32, u32),
    pub clip_is_cut: bool,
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
    #[allow(dead_code)]
    pub bridge: agent_bridge::BridgeSession,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::new_demo()
    }
}

struct CalcCtx<'a> {
    state: &'a StudioState,
    sheet_idx: usize,
    fn_handler: CoreFunctions,
}

impl<'a> EvalContext for CalcCtx<'a> {
    fn active_sheet(&self) -> usize {
        self.sheet_idx
    }

    fn find_sheet(&self, name: &str) -> Option<usize> {
        self.state
            .sheets_order
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name.trim_matches('\'')))
    }

    fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue {
        let Some(sheet_name) = self.state.sheets_order.get(sheet) else {
            return CellValue::Empty;
        };
        let r0 = coord.row.saturating_sub(1);
        let c0 = coord.col.saturating_sub(1);
        if let Some(cached) = self
            .state
            .calc_cache
            .get(sheet_name)
            .and_then(|m| m.get(&(r0, c0)))
        {
            return cached.clone();
        }
        if let Some(raw) = self
            .state
            .extras
            .get(sheet_name)
            .and_then(|e| e.raw_cells.get(&(r0, c0)))
        {
            if !raw.starts_with('=') {
                return parse_raw_to_cell_value(raw);
            }
        }
        CellValue::Empty
    }

    fn call_function(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.fn_handler.call(name, args)
    }
}

impl StudioState {
    pub fn new_demo() -> Self {
        let settings = SettingsDto {
            theme: "light".to_owned(),
            default_font: "Inter".to_owned(),
            default_font_size: 11,
            sheets_in_new: 1,
            show_mini_toolbar: true,
            calc_mode: "auto".to_owned(),
            iterative: false,
            max_iter: 100,
            max_change: 0.001,
            ref_style: "A1".to_owned(),
            precision_as_displayed: false,
            spell_check: true,
            autosave: true,
            autosave_interval: 60,
            language: "en".to_owned(),
            a11y_hints: true,
            allow_plugins: true,
            risk_badge_enabled: true,
            show_gridlines: true,
            show_headings: true,
            show_formula_bar: true,
            show_ruler: false,
            show_comments: false,
            show_formulas: false,
            view_mode: "normal".to_owned(),
            page_orientation: "landscape".to_owned(),
            page_size: "A4".to_owned(),
            page_margins: "normal".to_owned(),
            print_area: String::new(),
            page_scale: 100,
            header_text: "Q4 Budget 2026 вЂ” ClearGrid Studio".to_owned(),
            footer_text: "Page &P of &N".to_owned(),
            macro_recording: false,
            recorded_steps: Vec::new(),
            csv_delimiter: ",".to_owned(),
            csv_bom: true,
            auto_filter_tables: true,
            query_row_limit: 50_000,
            auto_correct: true,
            flag_duplicates: false,
            backup_on_save: true,
            default_save_format: "xlsx".to_owned(),
            high_contrast: false,
            reduced_motion: false,
            aria_announcements: true,
            protected_view: true,
            allow_vba: false,
            allow_udf: true,
            hidden_ribbon_tabs: Vec::new(),
            hidden_qat_items: Vec::new(),
        };

        let mut bridge = agent_bridge::BridgeSession::new();
        bridge.set_mode(agent_bridge::PermissionMode::ReadWrite);

        let mut st = Self {
            file_name: "Q4_Budget_2026.xlsx".to_owned(),
            file_path: None,
            dirty: false,
            sheets_order: vec!["Sales".to_owned(), "Forecast".to_owned(), "SQL".to_owned()],
            active_sheet: "Sales".to_owned(),
            extras: BTreeMap::new(),
            calc_cache: BTreeMap::new(),
            named_ranges: vec![
                NamedRangeDto {
                    name: "Q4_Plan".to_owned(),
                    refers_to: "Sales!$B$2:$B$7".to_owned(),
                },
                NamedRangeDto {
                    name: "Q4_Actual".to_owned(),
                    refers_to: "Sales!$C$2:$C$7".to_owned(),
                },
                NamedRangeDto {
                    name: "FY25_Legacy".to_owned(),
                    refers_to: "Forecast!$A$2:$B$4".to_owned(),
                },
            ],
            active_row: 3,
            active_col: 2,
            sel_r0: 3,
            sel_c0: 2,
            sel_r1: 3,
            sel_c1: 2,
            active_eval_ms: 0.18,
            zoom: 100,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clipboard: Vec::new(),
            clip_origin: (0, 0),
            clip_is_cut: false,
            format_painter: None,
            pr_branch: None,
            pivot: PivotConfigDto {
                open: false,
                source_sheet: "Sales".to_owned(),
                source_range: "A1:E7".to_owned(),
                fields: vec![
                    "Segment".to_owned(),
                    "Region".to_owned(),
                    "Plan ($K)".to_owned(),
                    "Actual ($K)".to_owned(),
                    "Variance".to_owned(),
                ],
                row_field: "Segment".to_owned(),
                value_fields: vec!["Actual ($K)".to_owned(), "Plan ($K)".to_owned()],
                aggregation: "sum".to_owned(),
                total_primary: 374.5,
                attainment_pct: Some(101.8),
                row_count: 5,
            },
            recent_files: Self::load_recent_files(),
            settings,
            trace_mode: "none".to_owned(),
            trace_precedents: Vec::new(),
            trace_dependents: Vec::new(),
            status_message: "Ready".to_owned(),
            draw_tool: "select".to_owned(),
            draw_color: "#0F7643".to_owned(),
            next_id: 100,
            bridge,
        };

        st.seed_demo_data();
        st.recalc_all();
        st.sync_pivot_to_active_sheet();
        st.seed_demo_pr_branch();
        st.load_persisted_settings();
        st
    }

    fn seed_demo_data(&mut self) {
        let mut sales = SheetExtra::default();
        sales.col_widths.insert(0, 124);
        sales.col_widths.insert(1, 96);
        sales.col_widths.insert(2, 102);
        sales.col_widths.insert(3, 120);
        sales.col_widths.insert(4, 98);

        let headers = ["Segment", "Plan ($K)", "Actual ($K)", "Attainment", "Variance"];
        for (c, h) in headers.iter().enumerate() {
            sales.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            if c >= 1 {
                m.h_align = "right".to_owned();
            }
            m.border = "bottom".to_owned();
            sales.meta.insert((0, c as u32), m);
        }

        let rows: &[(&str, f64, f64)] = &[
            ("Enterprise", 100.0, 105.0),
            ("Mid-Market", 120.0, 125.0),
        ];
        for (i, (seg, plan, act)) in rows.iter().enumerate() {
            let r = (i + 1) as u32;
            sales.raw_cells.insert((r, 0), (*seg).to_owned());
            sales.raw_cells.insert((r, 1), format!("{}", plan));
            sales.raw_cells.insert((r, 2), format!("{}", act));
            sales.raw_cells.insert((r, 3), format!("=C{}/B{}", r + 1, r + 1));
            sales.raw_cells.insert((r, 4), format!("=(C{}-B{})/B{}", r + 1, r + 1, r + 1));
            Self::style_sales_row(&mut sales, r, false);
        }

        // Row 4 (index 3): Core Subtotal
        sales.raw_cells.insert((3, 0), "Core Subtotal".to_owned());
        sales.raw_cells.insert((3, 1), "=SUM(B2:B3)".to_owned());
        sales.raw_cells.insert((3, 2), "=SUM(C2:C3)".to_owned());
        sales.raw_cells.insert((3, 3), "=C4/B4".to_owned());
        sales.raw_cells.insert((3, 4), "=(C4-B4)/B4".to_owned());
        Self::style_sales_row(&mut sales, 3, true);

        let more_rows: &[(&str, f64, f64)] = &[
            ("Self-Serve", 65.0, 58.0),
            ("Channel", 45.0, 44.5),
            ("Services", 38.0, 42.0),
        ];
        for (i, (seg, plan, act)) in more_rows.iter().enumerate() {
            let r = (i + 4) as u32;
            sales.raw_cells.insert((r, 0), (*seg).to_owned());
            sales.raw_cells.insert((r, 1), format!("{}", plan));
            sales.raw_cells.insert((r, 2), format!("{}", act));
            sales.raw_cells.insert((r, 3), format!("=C{}/B{}", r + 1, r + 1));
            sales.raw_cells.insert((r, 4), format!("=(C{}-B{})/B{}", r + 1, r + 1, r + 1));
            Self::style_sales_row(&mut sales, r, false);
        }

        // Row 8 (index 7): Q4 Total
        sales.raw_cells.insert((7, 0), "Q4 Total".to_owned());
        sales.raw_cells.insert((7, 1), "=SUM(B2:B3)+SUM(B5:B7)".to_owned());
        sales.raw_cells.insert((7, 2), "=SUM(C2:C3)+SUM(C5:C7)".to_owned());
        sales.raw_cells.insert((7, 3), "=C8/B8".to_owned());
        sales.raw_cells.insert((7, 4), "=(C8-B8)/B8".to_owned());
        Self::style_sales_row(&mut sales, 7, true);

        // Comment on C2
        if let Some(m) = sales.meta.get_mut(&(1, 2)) {
            m.comment = Some("Enterprise actuals verified against closed-won ledger.".to_owned());
            m.comment_author = "Finance Ops".to_owned();
        }

        // Conditional formatting rules matching Stitch screen
        sales.cond_rules.push(CondRuleDto {
            id: 1,
            range: "D2:D8".to_owned(),
            preset: "data_bar_blue".to_owned(),
            threshold: "0".to_owned(),
        });
        sales.cond_rules.push(CondRuleDto {
            id: 2,
            range: "E2:E8".to_owned(),
            preset: "icon_set_arrows".to_owned(),
            threshold: "0".to_owned(),
        });

        // Embedded Revenue vs Plan Bar Chart
        sales.charts.push(ChartSpecInternal {
            id: 1,
            title: "Revenue vs Plan".to_owned(),
            subtitle: "Q4 FY2026 ($K)".to_owned(),
            chart_type: "bar".to_owned(),
            range: "A1:C7".to_owned(),
            x: 560.0,
            y: 12.0,
            w: 500.0,
            h: 242.0,
        });

        self.extras.insert("Sales".to_owned(), sales);

        // Forecast sheet (with volatile OFFSET formula for real Risk Audit findings)
        let mut fc = SheetExtra::default();
        fc.col_widths.insert(0, 128);
        fc.col_widths.insert(1, 100);
        fc.col_widths.insert(2, 100);
        fc.col_widths.insert(3, 120);
        for (c, h) in ["Period", "Base ($K)", "Upside ($K)", "Dynamic Offset"].iter().enumerate() {
            fc.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            fc.meta.insert((0, c as u32), m);
        }
        let fc_rows = [("Q1 2027", 380.0, 412.0), ("Q2 2027", 405.0, 448.0), ("Q3 2027", 430.0, 476.0)];
        for (i, (p, b, u)) in fc_rows.iter().enumerate() {
            let r = (i + 1) as u32;
            fc.raw_cells.insert((r, 0), (*p).to_owned());
            fc.raw_cells.insert((r, 1), format!("{}", b));
            fc.raw_cells.insert((r, 2), format!("{}", u));
            fc.raw_cells.insert((r, 3), format!("=OFFSET(B{},0,1)", r + 1));
            for c in [1u32, 2, 3] {
                let mut m = CellMeta::default();
                m.num_fmt = "currency".to_owned();
                fc.meta.insert((r, c), m);
            }
        }
        fc.raw_cells.insert((11, 3), "=OFFSET(B2,1,0)".to_owned());
        self.extras.insert("Forecast".to_owned(), fc);

        // SQL sheet
        let mut sql = SheetExtra::default();
        sql.col_widths.insert(0, 110);
        sql.col_widths.insert(1, 110);
        sql.col_widths.insert(2, 95);
        sql.col_widths.insert(3, 95);
        for (c, h) in ["Region", "Account", "ARR ($K)", "Margin"].iter().enumerate() {
            sql.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            sql.meta.insert((0, c as u32), m);
        }
        let sql_rows = [
            ("AMER", "Acme Corp", 120.0, 0.78),
            ("EMEA", "Nordic AB", 94.0, 0.74),
            ("APAC", "Kuro Labs", 82.0, 0.81),
            ("AMER", "Solis Inc", 68.0, 0.72),
        ];
        for (i, (reg, acc, arr, mar)) in sql_rows.iter().enumerate() {
            let r = (i + 1) as u32;
            sql.raw_cells.insert((r, 0), (*reg).to_owned());
            sql.raw_cells.insert((r, 1), (*acc).to_owned());
            sql.raw_cells.insert((r, 2), format!("{}", arr));
            sql.raw_cells.insert((r, 3), format!("{}", mar));
            let mut mc = CellMeta::default();
            mc.num_fmt = "currency".to_owned();
            sql.meta.insert((r, 2), mc);
            let mut md = CellMeta::default();
            md.num_fmt = "percent".to_owned();
            sql.meta.insert((r, 3), md);
        }
        self.extras.insert("SQL".to_owned(), sql);
    }

    fn style_sales_row(sales: &mut SheetExtra, r: u32, bold: bool) {
        let mut m0 = CellMeta::default();
        m0.bold = bold;
        if bold {
            m0.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 0), m0);

        for c in [1u32, 2] {
            let mut m = CellMeta::default();
            m.bold = bold;
            m.num_fmt = "currency".to_owned();
            m.h_align = "right".to_owned();
            if bold {
                m.border = "top_bottom".to_owned();
            }
            sales.meta.insert((r, c), m);
        }
        let mut m3 = CellMeta::default();
        m3.bold = bold;
        m3.num_fmt = "percent".to_owned();
        m3.h_align = "right".to_owned();
        if bold {
            m3.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 3), m3);

        let mut m4 = CellMeta::default();
        m4.bold = bold;
        m4.num_fmt = "percent1".to_owned();
        m4.h_align = "right".to_owned();
        if bold {
            m4.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 4), m4);
    }

    fn seed_demo_pr_branch(&mut self) {
        self.pr_branch = Some(PrBranchInternal {
            name: "pr-42-q4-forecast".to_owned(),
            title: "PR #42 В· Q4 Forecast Update".to_owned(),
            diffs: vec![
                PrCellDiffDto {
                    addr: "C5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Actual".to_owned(),
                    before: "$58.00".to_owned(),
                    after: "=Forecast!C2*0.145".to_owned(),
                    status: "Formula Conflict".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "B5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Plan".to_owned(),
                    before: "65".to_owned(),
                    after: "68".to_owned(),
                    status: "Clean Merge".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "D5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Attainment".to_owned(),
                    before: "89%".to_owned(),
                    after: "=C5/B5".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "E5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Variance".to_owned(),
                    before: "-10.8%".to_owned(),
                    after: "=(C5-B5)/B5".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
            ],
        });
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 100 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(UndoFrame {
            sheets_order: self.sheets_order.clone(),
            active_sheet: self.active_sheet.clone(),
            extras: self.extras.clone(),
            named_ranges: self.named_ranges.clone(),
        });
        self.redo_stack.clear();
    }

    pub fn active_extra(&self) -> &SheetExtra {
        self.extras.get(&self.active_sheet).expect("active sheet exists")
    }

    pub fn active_extra_mut(&mut self) -> &mut SheetExtra {
        let name = self.active_sheet.clone();
        self.extras.entry(name).or_default()
    }

    pub fn recalc_all(&mut self) {
        // Seed non-formula values into cache first
        let mut next_cache: BTreeMap<String, BTreeMap<(u32, u32), CellValue>> = BTreeMap::new();
        for name in &self.sheets_order {
            let mut m = BTreeMap::new();
            if let Some(ex) = self.extras.get(name) {
                for (&rc, raw) in &ex.raw_cells {
                    if !raw.starts_with('=') {
                        m.insert(rc, parse_raw_to_cell_value(raw));
                    }
                }
            }
            next_cache.insert(name.clone(), m);
        }
        self.calc_cache = next_cache;

        // Multi-pass evaluation for inter-sheet and chained formulas
        let mut timings: BTreeMap<String, BTreeMap<(u32, u32), u64>> = BTreeMap::new();
        let active_t0 = Instant::now();
        for pass in 0..4 {
            let mut changed = false;
            for (s_idx, name) in self.sheets_order.iter().cloned().enumerate() {
                let formulas: Vec<((u32, u32), String)> = self
                    .extras
                    .get(&name)
                    .map(|e| {
                        e.raw_cells
                            .iter()
                            .filter(|(_, raw)| raw.starts_with('='))
                            .map(|(&rc, raw)| (rc, raw.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                for (rc, formula) in formulas {
                    let t0 = Instant::now();
                    let val = self.eval_formula_in_sheet(s_idx, &formula);
                    let us = t0.elapsed().as_micros() as u64;
                    if pass == 3 {
                        timings.entry(name.clone()).or_default().insert(rc, us.max(1));
                    }
                    let prev = self.calc_cache.get(&name).and_then(|m| m.get(&rc));
                    if prev != Some(&val) {
                        changed = true;
                        self.calc_cache.entry(name.clone()).or_default().insert(rc, val);
                    }
                }
            }
            if !changed && pass >= 1 {
                for name in &self.sheets_order {
                    if let Some(ex) = self.extras.get(name) {
                        let tm = timings.entry(name.clone()).or_default();
                        for (&rc, raw) in &ex.raw_cells {
                            if raw.starts_with('=') {
                                tm.entry(rc).or_insert(1);
                            }
                        }
                    }
                }
                break;
            }
        }
        self.active_eval_ms = (active_t0.elapsed().as_secs_f64() * 1000.0).max(0.01);
        for (name, tm) in timings {
            if let Some(ex) = self.extras.get_mut(&name) {
                ex.eval_us = tm;
            }
        }
    }

    fn eval_subtotal_respecting_hidden(&self, sheet_idx: usize, formula: &str) -> Option<CellValue> {
        let up = formula.trim().to_ascii_uppercase();
        if !up.starts_with("=SUBTOTAL(") || !up.ends_with(')') {
            return None;
        }
        let inner = &formula.trim()[10..formula.trim().len() - 1];
        let (fn_num_s, rng_s) = inner.split_once(',')?;
        let fn_num = fn_num_s.trim().parse::<u32>().ok()?;
        let (r0, c0, r1, c1) = parse_range(rng_s.trim())?;
        let sheet_name = self.sheets_order.get(sheet_idx)?;
        let ex = self.extras.get(sheet_name)?;
        let cache = self.calc_cache.get(sheet_name)?;
        let skip_hidden = fn_num >= 100 || ex.filter_range.is_some();
        let base_fn = if fn_num >= 100 { fn_num - 100 } else { fn_num };
        let mut vals = Vec::new();
        for r in r0..=r1 {
            if skip_hidden && ex.hidden_rows.contains(&r) {
                continue;
            }
            for c in c0..=c1 {
                if let Some(CellValue::Number(n)) = cache.get(&(r, c)) {
                    if n.is_finite() {
                        vals.push(*n);
                    }
                }
            }
        }
        let out = match base_fn {
            1 => if vals.is_empty() { 0.0 } else { vals.iter().sum::<f64>() / vals.len() as f64 },
            2 | 3 => vals.len() as f64,
            4 => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            5 => vals.iter().copied().fold(f64::INFINITY, f64::min),
            9 => vals.iter().sum::<f64>(),
            _ => return None,
        };
        Some(if out.is_finite() { CellValue::Number(out) } else { CellValue::Number(0.0) })
    }

    fn eval_formula_in_sheet(&self, sheet_idx: usize, formula: &str) -> CellValue {
        let stripped = formula.trim();
        let body = stripped.strip_prefix('=').unwrap_or(stripped);
        if let Some(sub) = self.eval_subtotal_respecting_hidden(sheet_idx, stripped) {
            return sub;
        }
        let ctx = CalcCtx {
            state: self,
            sheet_idx,
            fn_handler: CoreFunctions,
        };
        let eval_sub = |sub: &str| self.eval_formula_in_sheet(sheet_idx, sub);
        if let Some(special) = CoreFunctions.eval_special_formula(stripped, &eval_sub) {
            return special;
        }
        match formula_parser::parse_formula(body) {
            Ok(ast) => calc_graph::eval_expr(&ast, &ctx),
            Err(_) => CellValue::Error(CellError::Value),
        }
    }

    fn format_display(&self, sheet: &str, rc: (u32, u32)) -> (String, String, bool, bool) {
        let raw = self
            .extras
            .get(sheet)
            .and_then(|e| e.raw_cells.get(&rc))
            .map(String::as_str)
            .unwrap_or("");
        if raw.is_empty() {
            return (String::new(), "empty".to_owned(), false, false);
        }
        let is_formula = raw.starts_with('=');
        if is_formula && self.settings.show_formulas {
            return (raw.to_owned(), "formula".to_owned(), true, false);
        }
        let val = self
            .calc_cache
            .get(sheet)
            .and_then(|m| m.get(&rc))
            .cloned()
            .unwrap_or_else(|| parse_raw_to_cell_value(raw));
        let meta = self.extras.get(sheet).and_then(|e| e.meta.get(&rc));
        let fmt = meta.map(|m| m.num_fmt.as_str()).unwrap_or("general");
        let custom = meta.map(|m| m.custom_fmt.as_str()).unwrap_or("");
        match val {
            CellValue::Empty => (String::new(), "empty".to_owned(), is_formula, false),
            CellValue::Number(n) => (format_number_value(n, fmt, custom), "number".to_owned(), is_formula, false),
            CellValue::Text(s) => (s, "text".to_owned(), is_formula, false),
            CellValue::Bool(b) => (if b { "TRUE" } else { "FALSE" }.to_owned(), "bool".to_owned(), is_formula, false),
            CellValue::Error(e) => (e.as_str().to_owned(), "error".to_owned(), is_formula, true),
            CellValue::Array { values, .. } => {
                let first = values.first().map(cell_value_to_string).unwrap_or_default();
                (first, "array".to_owned(), is_formula, false)
            }
            CellValue::Image(img) => (img.alt_text, "text".to_owned(), is_formula, false),
        }
    }

    pub fn selection_bounds(&self) -> (u32, u32, u32, u32) {
        (
            self.sel_r0.min(self.sel_r1),
            self.sel_c0.min(self.sel_c1),
            self.sel_r0.max(self.sel_r1),
            self.sel_c0.max(self.sel_c1),
        )
    }

    fn compute_stats(&self) -> SelectionStatsDto {
        let (r0, c0, r1, c1) = self.selection_bounds();
        let mut count = 0usize;
        let mut num_count = 0usize;
        let mut sum = 0.0f64;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let sheet = &self.active_sheet;
        for r in r0..=r1.min(r0 + 200) {
            for c in c0..=c1.min(c0 + 50) {
                let raw = self.extras.get(sheet).and_then(|e| e.raw_cells.get(&(r, c)));
                if raw.map(|s| !s.is_empty()).unwrap_or(false) {
                    count += 1;
                    if let Some(CellValue::Number(n)) = self.calc_cache.get(sheet).and_then(|m| m.get(&(r, c))) {
                        if n.is_finite() {
                            num_count += 1;
                            sum += *n;
                            min = min.min(*n);
                            max = max.max(*n);
                        }
                    }
                }
            }
        }
        SelectionStatsDto {
            count,
            num_count,
            sum,
            average: if num_count > 0 { sum / num_count as f64 } else { 0.0 },
            min: if num_count > 0 { min } else { 0.0 },
            max: if num_count > 0 { max } else { 0.0 },
        }
    }

    fn compute_risk_findings(&self) -> (u32, String, Vec<RiskFindingDto>) {
        let mut inputs = Vec::new();
        for s_name in &self.sheets_order {
            if let Some(ex) = self.extras.get(s_name) {
                let cells: Vec<(String, String)> = ex
                    .raw_cells
                    .iter()
                    .map(|(&(r, c), raw)| (addr_a1(r, c), raw.clone()))
                    .collect();
                inputs.push(RiskSheetInput {
                    name: s_name.clone(),
                    hidden: false,
                    cells,
                });
            }
        }
        let report = audit_workbook_risk(&inputs);
        let mut findings: Vec<RiskFindingDto> = report
            .findings
            .iter()
            .map(|f| {
                let (sh, cell) = f
                    .location
                    .split_once('!')
                    .unwrap_or((&self.active_sheet, &f.location));
                RiskFindingDto {
                    severity: match f.severity {
                        RiskSeverity::Critical => "HIGH",
                        RiskSeverity::Warning => "MED",
                        RiskSeverity::Info => "LOW",
                    }
                    .to_owned(),
                    message: f.message.clone(),
                    sheet: sh.to_owned(),
                    cell: cell.to_owned(),
                }
            })
            .collect();

        // Add unused named range detection
        for nr in &self.named_ranges {
            let needle = nr.name.to_ascii_uppercase();
            let used = self.extras.values().any(|ex| {
                ex.raw_cells
                    .values()
                    .any(|raw| raw.starts_with('=') && raw.to_ascii_uppercase().contains(&needle))
            });
            if !used {
                let (sh, cell) = nr
                    .refers_to
                    .split_once('!')
                    .unwrap_or((&self.active_sheet, &nr.refers_to));
                let first_cell = cell.split(':').next().unwrap_or("A1").replace('$', "");
                findings.push(RiskFindingDto {
                    severity: "LOW".to_owned(),
                    message: format!("Unused named range {}", nr.name),
                    sheet: sh.to_owned(),
                    cell: first_cell,
                });
            }
        }
        let score = report.risk_score as u32;
        let label = if findings.iter().any(|f| f.severity == "HIGH") {
            "Medium"
        } else if !findings.is_empty() {
            "Low"
        } else {
            "Clean"
        };
        let display_score = if findings.is_empty() { 0 } else { (findings.len() as u32).max(score / 10) };
        (display_score, label.to_owned(), findings)
    }

    fn build_chart_dto(&self, spec: &ChartSpecInternal) -> ChartDto {
        let mut labels = Vec::new();
        let mut series = Vec::new();
        let mut bounds = parse_range(&spec.range);
        if let Some((r0, c0, r1, c1)) = bounds {
            if r1 <= r0 || c1 <= c0 {
                bounds = Some(self.detect_table_bounds());
            }
        } else {
            bounds = Some(self.detect_table_bounds());
        }
        if let Some((r0, c0, r1, c1)) = bounds {
            let ex = self.active_extra();
            let cache = self.calc_cache.get(&self.active_sheet);
            let mut valid_rows = Vec::new();
            for r in (r0 + 1)..=r1 {
                let lbl = ex.raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                let low = lbl.to_ascii_lowercase();
                if lbl.trim().is_empty() || low.contains("subtotal") || low.contains("total") {
                    continue;
                }
                let has_any_num = ((c0 + 1)..=c1).any(|c| matches!(cache.and_then(|m| m.get(&(r, c))), Some(CellValue::Number(n)) if n.is_finite()));
                if has_any_num {
                    valid_rows.push((r, lbl));
                }
            }
            for (_, lbl) in &valid_rows {
                labels.push(lbl.clone());
            }
            let palette = ["#0F7643", "#2563EB", "#D97706", "#7C3AED", "#DC2626"];
            let mut si = 0usize;
            for c in (c0 + 1)..=c1 {
                let has_col_num = valid_rows
                    .iter()
                    .any(|(r, _)| matches!(cache.and_then(|m| m.get(&(*r, c))), Some(CellValue::Number(n)) if n.is_finite()));
                if !has_col_num {
                    continue;
                }
                let name = ex
                    .raw_cells
                    .get(&(r0, c))
                    .cloned()
                    .unwrap_or_else(|| format!("Series {}", si + 1));
                let vals: Vec<f64> = valid_rows
                    .iter()
                    .map(|(r, _)| match cache.and_then(|m| m.get(&(*r, c))) {
                        Some(CellValue::Number(n)) if n.is_finite() => *n,
                        _ => 0.0,
                    })
                    .collect();
                series.push(ChartSeriesDto {
                    name,
                    color: palette[si % palette.len()].to_owned(),
                    values: vals,
                });
                si += 1;
            }
        }
        ChartDto {
            id: spec.id,
            title: spec.title.clone(),
            subtitle: spec.subtitle.clone(),
            chart_type: spec.chart_type.clone(),
            range: spec.range.clone(),
            x: spec.x,
            y: spec.y,
            w: spec.w,
            h: spec.h,
            labels,
            series,
        }
    }

    fn locale_spec(&self) -> LocaleSpec {
        locale_spec(&self.settings.language)
    }

    fn build_locale_dto(loc: &LocaleSpec) -> LocaleInfoDto {
        let (name, native) = locale_display_names(loc.code);
        LocaleInfoDto {
            code: loc.code.to_owned(),
            name: name.to_owned(),
            native_name: native.to_owned(),
            direction: match loc.direction {
                Direction::Rtl => "rtl",
                Direction::Ltr => "ltr",
            }
            .to_owned(),
            decimal_sep: loc.separators.decimal.to_string(),
            arg_sep: loc.separators.argument.to_string(),
            thousands_sep: loc.separators.thousands.to_string(),
        }
    }

    fn ui_strings(&self, loc: &LocaleSpec) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        let en = locale_spec("en");
        for (k, v) in en.ui {
            map.insert((*k).to_owned(), (*v).to_owned());
        }
        for (k, v) in loc.ui {
            map.insert((*k).to_owned(), (*v).to_owned());
        }
        map
    }

    pub fn build_xray_report(&self) -> XRayReportDto {
        let sheet_name = self.active_sheet.clone();
        let target = format!("{}!{}", sheet_name, addr_a1(self.active_row, self.active_col));
        let raw = self
            .active_extra()
            .raw_cells
            .get(&(self.active_row, self.active_col))
            .cloned()
            .unwrap_or_default();
        let (display, _, _, _) = self.format_display(&sheet_name, (self.active_row, self.active_col));

        let mut env: BTreeMap<String, String> = BTreeMap::new();
        for (&rc, r) in &self.active_extra().raw_cells {
            env.insert(addr_a1(rc.0, rc.1), r.clone());
        }
        let get_val_f64 = |addr: &str| -> Option<f64> {
            let (r, c) = parse_a1(addr)?;
            match self.calc_cache.get(&sheet_name).and_then(|m| m.get(&(r, c))) {
                Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
                _ => None,
            }
        };
        let get_val_cv = |addr: &str| -> CellValue {
            if let Some((r, c)) = parse_a1(addr) {
                if let Some(v) = self.calc_cache.get(&sheet_name).and_then(|m| m.get(&(r, c))) {
                    return v.clone();
                }
            }
            CellValue::Empty
        };

        let mut steps = Vec::new();
        let mut precedents = Vec::new();
        let mut dependents = Vec::new();
        if raw.starts_with('=') {
            precedents = extract_cell_refs(&raw)
                .into_iter()
                .map(|(r, c)| addr_a1(r, c))
                .collect();
            let get_val_str = |addr: &str| -> Option<String> {
                let (r, c) = parse_a1(addr)?;
                self.calc_cache
                    .get(&sheet_name)
                    .and_then(|m| m.get(&(r, c)))
                    .map(cell_value_to_string)
            };
            let trace = xray_trace_formula(&raw, get_val_str, |expr| {
                let v = self.eval_formula_in_sheet(
                    self.sheets_order.iter().position(|s| s == &sheet_name).unwrap_or(0),
                    expr,
                );
                cell_value_to_string(&v)
            });
            for (i, step) in evaluate_formula_steps(&raw, get_val_f64).into_iter().enumerate() {
                let is_err = step.result.starts_with('#');
                steps.push(XRayStepDto {
                    index: i + 1,
                    label: step.expression,
                    detail: format!("Reduced: {}", step.underlined),
                    result: step.result,
                    is_error: is_err,
                    refs: precedents.clone(),
                });
            }
            if steps.is_empty() {
                steps.push(XRayStepDto {
                    index: 1,
                    label: raw.clone(),
                    detail: format!("Nodes traced: {}", trace.steps.len()),
                    result: trace.final_value.clone(),
                    is_error: trace.error_origin.is_some(),
                    refs: precedents.clone(),
                });
            }
            let prec_vals: Vec<String> = precedents
                .iter()
                .map(|a| format!("{}={}", a, cell_value_to_string(&get_val_cv(a))))
                .collect();
            if !prec_vals.is_empty() {
                steps.insert(
                    0,
                    XRayStepDto {
                        index: 1,
                        label: format!("Resolve References ({})", precedents.len()),
                        detail: prec_vals.join(", "),
                        result: format!("{} inputs", precedents.len()),
                        is_error: false,
                        refs: precedents.clone(),
                    },
                );
                for (i, s) in steps.iter_mut().enumerate() {
                    s.index = i + 1;
                }
            }
        } else {
            steps.push(XRayStepDto {
                index: 1,
                label: "Literal Value".to_owned(),
                detail: format!("Cell {} holds a constant value.", target),
                result: display.clone(),
                is_error: false,
                refs: Vec::new(),
            });
        }

        let target_a1 = addr_a1(self.active_row, self.active_col);
        for (&rc, r) in &self.active_extra().raw_cells {
            if r.starts_with('=') && extract_cell_refs(r).contains(&(self.active_row, self.active_col)) {
                dependents.push(addr_a1(rc.0, rc.1));
            }
        }

        let (risk_score, risk_label, findings) = self.compute_risk_findings();

        // Heatmap: top slowest formula cells
        let mut heatmap = Vec::new();
        for (&rc, &us) in &self.active_extra().eval_us {
            let f = self.active_extra().raw_cells.get(&rc).cloned().unwrap_or_default();
            let up = f.to_ascii_uppercase();
            let volatile = up.contains("OFFSET(") || up.contains("INDIRECT(") || up.contains("NOW(") || up.contains("TODAY(") || up.contains("RAND");
            let dep_cnt = self
                .active_extra()
                .raw_cells
                .values()
                .filter(|r| r.starts_with('=') && extract_cell_refs(r).contains(&rc))
                .count();
            heatmap.push(HeatmapCellDto {
                addr: addr_a1(rc.0, rc.1),
                formula: f,
                eval_us: us,
                volatile,
                dependents: dep_cnt,
            });
        }
        heatmap.sort_by(|a, b| b.eval_us.cmp(&a.eval_us));
        heatmap.truncate(12);

        let circular_ok = !self.detect_cycle_from(&sheet_name, (self.active_row, self.active_col));
        let _ = target_a1;

        XRayReportDto {
            target,
            formula: if raw.is_empty() { "(empty)".to_owned() } else { raw },
            result: display,
            eval_ms: self.active_eval_ms,
            circular_ok,
            precedents,
            dependents,
            steps,
            risk_score,
            risk_label,
            findings,
            heatmap,
        }
    }

    pub fn snapshot(&self) -> WorkbookSnapshotDto {
        let sheet_name = self.active_sheet.clone();
        let ex = self.active_extra();
        let cache = self.calc_cache.get(&sheet_name);

        // Precompute min/max for conditional formatting bars/icon sets
        let mut cond_stats: Vec<(u32, (u32, u32, u32, u32), &str, f64, f64)> = Vec::new();
        for rule in &ex.cond_rules {
            if let Some(b) = parse_range(&rule.range) {
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                for r in b.0..=b.2 {
                    for c in b.1..=b.3 {
                        if let Some(CellValue::Number(n)) = cache.and_then(|m| m.get(&(r, c))) {
                            if n.is_finite() {
                                mn = mn.min(*n);
                                mx = mx.max(*n);
                            }
                        }
                    }
                }
                if !mn.is_finite() {
                    mn = 0.0;
                    mx = 1.0;
                }
                cond_stats.push((rule.id, b, rule.preset.as_str(), mn, mx));
            }
        }

        let (risk_score, risk_label, risk_findings) = self.compute_risk_findings();
        let mut risk_map: BTreeMap<String, String> = BTreeMap::new();
        for f in &risk_findings {
            if f.sheet == sheet_name {
                risk_map.insert(f.cell.clone(), f.severity.clone());
            }
        }

        let mut pr_map: BTreeMap<String, String> = BTreeMap::new();
        if let Some(br) = &self.pr_branch {
            for d in &br.diffs {
                if d.sheet == sheet_name && d.accepted.is_none() {
                    pr_map.insert(d.addr.clone(), d.status.clone());
                }
            }
        }

        let mut cells = Vec::new();
        let mut seen: BTreeSet<(u32, u32)> = BTreeSet::new();
        for &rc in ex.raw_cells.keys().chain(ex.meta.keys()) {
            if !seen.insert(rc) {
                continue;
            }
            let addr = addr_a1(rc.0, rc.1);
            let raw = ex.raw_cells.get(&rc).cloned().unwrap_or_default();
            let (display, kind, is_formula, is_error) = self.format_display(&sheet_name, rc);
            let m = ex.meta.get(&rc).cloned().unwrap_or_default();
            let num_val = match cache.and_then(|cm| cm.get(&rc)) {
                Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
                _ => None,
            };

            let mut data_bar_pct = None;
            let mut data_bar_color = None;
            let mut icon_tier = None;
            let mut cond_fg = None;
            let mut cond_bg = None;
            for (_, b, preset, mn, mx) in &cond_stats {
                if rc.0 >= b.0 && rc.0 <= b.2 && rc.1 >= b.1 && rc.1 <= b.3 {
                    if let Some(nv) = num_val {
                        match *preset {
                            "data_bar_blue" => {
                                data_bar_pct = Some(cond_bar_fraction(nv, 0.0_f64.min(*mn), (*mx).max(0.01)));
                                data_bar_color = Some("#93C5FD".to_owned());
                            }
                            "data_bar_green" => {
                                data_bar_pct = Some(cond_bar_fraction(nv, 0.0_f64.min(*mn), (*mx).max(0.01)));
                                data_bar_color = Some("#86EFAC".to_owned());
                            }
                            "icon_set_arrows" => {
                                icon_tier = Some(if nv > 0.02 { 1 } else if nv < -0.02 { -1 } else { 0 });
                                cond_fg = Some(if nv > 0.02 {
                                    "#0F7643".to_owned()
                                } else if nv < -0.02 {
                                    "#DC2626".to_owned()
                                } else {
                                    "#D97706".to_owned()
                                });
                            }
                            "negative_red" if nv < 0.0 => {
                                cond_fg = Some("#DC2626".to_owned());
                                cond_bg = Some("#FEE2E2".to_owned());
                            }
                            "greater_than" if nv > 100.0 => {
                                cond_fg = Some("#0F7643".to_owned());
                                cond_bg = Some("#DCFCE7".to_owned());
                            }
                            _ => {}
                        }
                    }
                }
            }

            let sparkline = m.sparkline_range.as_deref().and_then(|rng| {
                let (sr0, sc0, sr1, sc1) = parse_range(rng)?;
                let mut pts = Vec::new();
                for sr in sr0..=sr1 {
                    for sc in sc0..=sc1 {
                        if let Some(CellValue::Number(n)) = cache.and_then(|cm| cm.get(&(sr, sc))) {
                            if n.is_finite() {
                                pts.push(*n);
                            }
                        }
                    }
                }
                if pts.is_empty() { None } else { Some(pts) }
            });

            let merged_span = ex
                .merged
                .iter()
                .find(|m| m.0 == rc.0 && m.1 == rc.1)
                .map(|m| (m.2 - m.0 + 1, m.3 - m.1 + 1));

            let in_filter_row = ex
                .filter_range
                .map(|fr| rc.0 == fr.0 && rc.1 >= fr.1 && rc.1 <= fr.3)
                .unwrap_or(false);

            let trace_role = if self.trace_precedents.contains(&addr) {
                Some("precedent".to_owned())
            } else if self.trace_dependents.contains(&addr) {
                Some("dependent".to_owned())
            } else {
                None
            };

            cells.push(CellDto {
                row: rc.0,
                col: rc.1,
                addr: addr.clone(),
                raw,
                display,
                kind,
                is_formula,
                is_error,
                bold: m.bold,
                italic: m.italic,
                underline: m.underline,
                strikethrough: m.strikethrough,
                font_family: m.font_family,
                font_size: m.font_size,
                fg_color: m.fg_color,
                bg_color: m.bg_color,
                h_align: m.h_align,
                v_align: m.v_align,
                wrap: m.wrap,
                indent: m.indent,
                border: m.border,
                num_fmt: m.num_fmt,
                custom_fmt: m.custom_fmt,
                comment: m.comment,
                hyperlink: m.hyperlink,
                sparkline,
                checkbox: m.checkbox,
                data_bar_pct,
                data_bar_color,
                icon_tier,
                cond_fg,
                cond_bg,
                merged_span,
                in_filter_row,
                trace_role,
                pr_status: pr_map.get(&addr).cloned(),
                eval_us: ex.eval_us.get(&rc).copied(),
                has_risk: risk_map.get(&addr).cloned(),
            });
        }

        let sheets: Vec<SheetSummaryDto> = self
            .sheets_order
            .iter()
            .map(|name| {
                let sex = self.extras.get(name);
                let cell_count = sex.map(|e| e.raw_cells.len()).unwrap_or(0);
                let formula_count = sex
                    .map(|e| e.raw_cells.values().filter(|r| r.starts_with('=')).count())
                    .unwrap_or(0);
                let error_count = self
                    .calc_cache
                    .get(name)
                    .map(|cm| cm.values().filter(|v| matches!(v, CellValue::Error(_))).count())
                    .unwrap_or(0);
                SheetSummaryDto {
                    name: name.clone(),
                    cell_count,
                    formula_count,
                    error_count,
                }
            })
            .collect();

        let mut filter_columns = Vec::new();
        let mut hidden_rows = ex.hidden_rows.clone();
        if let Some((fr0, fc0, fr1, fc1)) = ex.filter_range {
            for col in fc0..=fc1 {
                let label = ex.raw_cells.get(&(fr0, col)).cloned().unwrap_or_else(|| col_to_letters(col));
                let mut uniq = BTreeSet::new();
                for row in (fr0 + 1)..=fr1 {
                    let (disp, _, _, _) = self.format_display(&sheet_name, (row, col));
                    uniq.insert(disp);
                }
                let hidden = ex.filter_hidden.get(&col).cloned().unwrap_or_default();
                for row in (fr0 + 1)..=fr1 {
                    let (disp, _, _, _) = self.format_display(&sheet_name, (row, col));
                    if hidden.contains(&disp) {
                        hidden_rows.insert(row);
                    }
                }
                filter_columns.push(FilterColumnDto {
                    col,
                    label,
                    unique_values: uniq.into_iter().collect(),
                    hidden_values: hidden.into_iter().collect(),
                });
            }
        }

        let comments: Vec<CommentDto> = ex
            .meta
            .iter()
            .filter_map(|(&rc, m)| {
                m.comment.as_ref().map(|txt| CommentDto {
                    addr: addr_a1(rc.0, rc.1),
                    text: txt.clone(),
                    author: m.comment_author.clone(),
                })
            })
            .collect();

        let charts: Vec<ChartDto> = ex.charts.iter().map(|c| self.build_chart_dto(c)).collect();

        let pr_branch = self.pr_branch.as_ref().map(|b| {
            let conflicts = b.diffs.iter().filter(|d| d.status.contains("Conflict") && d.accepted.is_none()).count();
            let pending = b.diffs.iter().filter(|d| d.accepted.is_none()).count();
            PrBranchDto {
                name: b.name.clone(),
                title: b.title.clone(),
                total: pending,
                conflicts,
                diffs: b.diffs.clone(),
            }
        });

        let (r0, c0, r1, c1) = self.selection_bounds();
        let active_formula = ex
            .raw_cells
            .get(&(self.active_row, self.active_col))
            .cloned()
            .unwrap_or_default();
        let (active_display, _, _, _) = self.format_display(&sheet_name, (self.active_row, self.active_col));

        let loc = self.locale_spec();
        let locales: Vec<LocaleInfoDto> = supported_locales()
            .iter()
            .map(|code| Self::build_locale_dto(&locale_spec(code)))
            .collect();
        let ui_strings = self.ui_strings(&loc);

        WorkbookSnapshotDto {
            file_name: self.file_name.clone(),
            file_path: self.file_path.clone(),
            dirty: self.dirty,
            active_sheet: sheet_name,
            sheets,
            active_row: self.active_row,
            active_col: self.active_col,
            active_addr: addr_a1(self.active_row, self.active_col),
            sel_r0: r0,
            sel_c0: c0,
            sel_r1: r1,
            sel_c1: c1,
            sel_range: range_a1(r0, c0, r1, c1),
            active_formula,
            active_display,
            active_eval_ms: self.active_eval_ms,
            cells,
            col_widths: ex.col_widths.clone(),
            row_heights: ex.row_heights.clone(),
            hidden_rows: hidden_rows.into_iter().collect(),
            hidden_cols: ex.hidden_cols.iter().copied().collect(),
            freeze_rows: ex.freeze_rows,
            freeze_cols: ex.freeze_cols,
            filter_range: ex.filter_range.map(|(a, b, c, d)| range_a1(a, b, c, d)),
            filter_columns,
            charts,
            cond_rules: ex.cond_rules.clone(),
            comments,
            named_ranges: self.named_ranges.clone(),
            strokes: ex.strokes.clone(),
            protected: ex.protected,
            zoom: self.zoom,
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            stats: self.compute_stats(),
            risk_score,
            risk_count: risk_findings.len(),
            risk_label,
            pr_branch,
            pivot: self.pivot.clone(),
            recent_files: self.recent_files.clone(),
            settings: self.settings.clone(),
            locale: Self::build_locale_dto(&loc),
            locales,
            ui_strings,
            trace_mode: self.trace_mode.clone(),
            trace_precedents: self.trace_precedents.clone(),
            trace_dependents: self.trace_dependents.clone(),
            status_message: self.status_message.clone(),
            fn_count: fn_catalog::FUNCTION_CATALOG.len(),
            draw_tool: self.draw_tool.clone(),
            draw_color: self.draw_color.clone(),
        }
    }

    pub fn dispatch(&mut self, cmd: &str, payload: Value) -> Result<CommandResultDto, String> {
        let mut extra_data: Option<Value> = None;
        let msg: String;

        if self.settings.macro_recording
            && !matches!(
                cmd,
                "automate.record_toggle" | "automate.replay" | "automate.clear" | "cell.select"
            )
        {
            self.settings.recorded_steps.push(format!("{} {}", cmd, payload));
        }

        match cmd {
            // === NAVIGATION / EDITING ===
            "cell.select" => {
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                if let Some(sh) = payload.get("sheet").and_then(Value::as_str) {
                    if self.sheets_order.iter().any(|s| s == sh) {
                        self.active_sheet = sh.to_owned();
                    }
                }
                let r2 = payload.get("rowEnd").and_then(Value::as_u64).unwrap_or(r as u64) as u32;
                let c2 = payload.get("colEnd").and_then(Value::as_u64).unwrap_or(c as u64) as u32;
                self.active_row = r;
                self.active_col = c;
                self.sel_r0 = r.min(r2);
                self.sel_c0 = c.min(c2);
                self.sel_r1 = r.max(r2);
                self.sel_c1 = c.max(c2);
                msg = format!("Selected {}", range_a1(self.sel_r0, self.sel_c0, self.sel_r1, self.sel_c1));
            }
            "cell.set" => {
                if self.active_extra().protected {
                    return Err("Sheet is protected. Unprotect before editing.".to_owned());
                }
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let val = payload.get("value").and_then(Value::as_str).unwrap_or("").to_owned();
                let prev = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                if prev != val {
                    self.push_undo();
                    if val.is_empty() {
                        self.active_extra_mut().raw_cells.remove(&(r, c));
                    } else {
                        self.active_extra_mut().raw_cells.insert((r, c), val.clone());
                    }
                    self.dirty = true;
                    if self.settings.calc_mode != "manual" {
                        self.recalc_all();
                    }
                    msg = format!("Updated {} to {}", addr_a1(r, c), if val.is_empty() { "(empty)" } else { &val });
                } else {
                    msg = "No change".to_owned();
                }
            }
            "cell.toggle_checkbox" => {
                if self.active_extra().protected {
                    return Err("Sheet is protected.".to_owned());
                }
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                let next = !m.checkbox.unwrap_or(false);
                m.checkbox = Some(next);
                self.active_extra_mut().raw_cells.insert((r, c), if next { "TRUE" } else { "FALSE" }.to_owned());
                self.dirty = true;
                self.recalc_all();
                msg = format!("Checkbox {} = {}", addr_a1(r, c), next);
            }

            // === FILE / BACKSTAGE ===
            "file.new_blank" | "file.new_budget" | "file.new_tracker" | "file.new_schedule" => {
                self.create_from_template(cmd);
                msg = format!("Created {}", self.file_name);
            }
            "file.open" => {
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .add_filter("Spreadsheets", &["xlsx", "cgrid", "csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Open cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.open_path(&path)?;
                msg = format!("Opened {}", self.file_name);
            }
            "file.save" => {
                let path = payload
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| self.file_path.clone())
                    .or_else(|| {
                        rfd::FileDialog::new()
                            .set_file_name(&self.file_name)
                            .add_filter("Excel Workbook", &["xlsx"])
                            .add_filter("ClearGrid Native", &["cgrid"])
                            .save_file()
                            .map(|p| p.to_string_lossy().to_string())
                    });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Save cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.save_path(&path)?;
                msg = format!("Saved {}", self.file_name);
            }
            "file.save_as" | "file.export_xlsx" | "file.export_cgrid" | "file.export_csv" | "file.export_tsv" => {
                let ext = match cmd {
                    "file.export_cgrid" => "cgrid",
                    "file.export_csv" => "csv",
                    "file.export_tsv" => "tsv",
                    _ => "xlsx",
                };
                let stem = self.file_name.split('.').next().unwrap_or("ClearGrid_Workbook");
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .set_file_name(&format!("{}.{}", stem, ext))
                        .add_filter(ext.to_uppercase(), &[ext])
                        .save_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Export cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.save_path(&path)?;
                extra_data = Some(json!({ "path": path }));
                msg = format!("Exported {}", path);
            }
            "file.print" => {
                extra_data = Some(json!({
                    "orientation": self.settings.page_orientation,
                    "size": self.settings.page_size,
                    "margins": self.settings.page_margins,
                    "scale": self.settings.page_scale,
                    "header": self.settings.header_text,
                    "footer": self.settings.footer_text,
                }));
                msg = "Print preview ready".to_owned();
            }
            "file.toggle_autosave" => {
                self.settings.autosave = !self.settings.autosave;
                self.persist_settings();
                msg = format!("AutoSave {}", if self.settings.autosave { "ON" } else { "OFF" });
            }
            "file.pin_recent" => {
                let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
                if let Some(rf) = self.recent_files.iter_mut().find(|r| r.path == path || r.name == path) {
                    rf.pinned = !rf.pinned;
                    msg = format!("{} {}", if rf.pinned { "Pinned" } else { "Unpinned" }, rf.name);
                } else {
                    return Err(format!("Recent file not found: {}", path));
                }
            }

            // === HOME: UNDO / REDO / CLIPBOARD ===
            "home.undo" => {
                let Some(frame) = self.undo_stack.pop() else {
                    return Ok(CommandResultDto { ok: true, message: "Nothing to undo".to_owned(), snapshot: self.snapshot(), data: None });
                };
                self.redo_stack.push(UndoFrame {
                    sheets_order: self.sheets_order.clone(),
                    active_sheet: self.active_sheet.clone(),
                    extras: self.extras.clone(),
                    named_ranges: self.named_ranges.clone(),
                });
                self.sheets_order = frame.sheets_order;
                self.active_sheet = frame.active_sheet;
                self.extras = frame.extras;
                self.named_ranges = frame.named_ranges;
                self.recalc_all();
                self.dirty = true;
                msg = "Undid last action".to_owned();
            }
            "home.redo" => {
                let Some(frame) = self.redo_stack.pop() else {
                    return Ok(CommandResultDto { ok: true, message: "Nothing to redo".to_owned(), snapshot: self.snapshot(), data: None });
                };
                self.undo_stack.push(UndoFrame {
                    sheets_order: self.sheets_order.clone(),
                    active_sheet: self.active_sheet.clone(),
                    extras: self.extras.clone(),
                    named_ranges: self.named_ranges.clone(),
                });
                self.sheets_order = frame.sheets_order;
                self.active_sheet = frame.active_sheet;
                self.extras = frame.extras;
                self.named_ranges = frame.named_ranges;
                self.recalc_all();
                self.dirty = true;
                msg = "Redid action".to_owned();
            }
            "home.copy" | "home.cut" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let is_cut = cmd == "home.cut";
                if is_cut {
                    self.push_undo();
                }
                let mut buf = Vec::new();
                let sheet = self.active_sheet.clone();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let raw = self.extras.get(&sheet).and_then(|e| e.raw_cells.get(&(r, c))).cloned().unwrap_or_default();
                        let (display, _, _, _) = self.format_display(&sheet, (r, c));
                        let meta = self.extras.get(&sheet).and_then(|e| e.meta.get(&(r, c))).cloned().unwrap_or_default();
                        buf.push(ClipboardCell { dr: r - r0, dc: c - c0, raw, display, meta });
                        if is_cut {
                            self.active_extra_mut().raw_cells.remove(&(r, c));
                        }
                    }
                }
                self.clipboard = buf;
                self.clip_origin = (r0, c0);
                self.clip_is_cut = is_cut;
                if is_cut {
                    self.dirty = true;
                    self.recalc_all();
                }
                msg = format!("{} {}", if is_cut { "Cut" } else { "Copied" }, range_a1(r0, c0, r1, c1));
            }
            "home.paste" | "home.paste_values" | "home.paste_formulas" | "home.paste_format" | "home.paste_transpose" => {
                if self.clipboard.is_empty() {
                    return Ok(CommandResultDto { ok: true, message: "Clipboard is empty".to_owned(), snapshot: self.snapshot(), data: None });
                }
                self.push_undo();
                let (tr, tc) = (self.active_row, self.active_col);
                let drow = tr as i64 - self.clip_origin.0 as i64;
                let dcol = tc as i64 - self.clip_origin.1 as i64;
                let skip_blanks = payload.get("skipBlanks").and_then(Value::as_bool).unwrap_or(false);
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or(cmd);
                let transpose = mode == "home.paste_transpose" || mode == "transpose" || payload.get("transpose").and_then(Value::as_bool).unwrap_or(false);
                let items = self.clipboard.clone();
                let is_cut = self.clip_is_cut;
                for item in &items {
                    if skip_blanks && item.raw.is_empty() {
                        continue;
                    }
                    let (nr, nc) = if transpose { (tr + item.dc, tc + item.dr) } else { (tr + item.dr, tc + item.dc) };
                    match mode {
                        "home.paste_values" | "values" => {
                            if item.display.is_empty() {
                                self.active_extra_mut().raw_cells.remove(&(nr, nc));
                            } else {
                                self.active_extra_mut().raw_cells.insert((nr, nc), item.display.clone());
                            }
                        }
                        "home.paste_format" | "format" => {
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                        }
                        "home.paste_formulas" | "formulas" => {
                            let val = if !is_cut && item.raw.starts_with('=') {
                                shift_formula_refs(&item.raw, drow, dcol)
                            } else {
                                item.raw.clone()
                            };
                            if val.is_empty() {
                                self.active_extra_mut().raw_cells.remove(&(nr, nc));
                            } else {
                                self.active_extra_mut().raw_cells.insert((nr, nc), val);
                            }
                        }
                        _ => {
                            let val = if !is_cut && item.raw.starts_with('=') {
                                shift_formula_refs(&item.raw, drow, dcol)
                            } else {
                                item.raw.clone()
                            };
                            if val.is_empty() {
                                self.active_extra_mut().raw_cells.remove(&(nr, nc));
                            } else {
                                self.active_extra_mut().raw_cells.insert((nr, nc), val);
                            }
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                        }
                    }
                }
                self.clip_is_cut = false;
                self.dirty = true;
                self.recalc_all();
                msg = format!("Pasted at {}", addr_a1(tr, tc));
            }
            "home.format_painter" => {
                if let Some(fp) = self.format_painter.take() {
                    self.push_undo();
                    self.apply_to_selection(|m| *m = fp.clone());
                    self.dirty = true;
                    msg = "Applied painted format".to_owned();
                } else {
                    let cur = self.active_extra().meta.get(&(self.active_row, self.active_col)).cloned().unwrap_or_default();
                    self.format_painter = Some(cur);
                    msg = "Format Painter active вЂ” select target cell and click again".to_owned();
                }
            }

            // === HOME: FONT / ALIGN / NUMBER / STYLES ===
            "home.bold" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.bold).unwrap_or(false);
                self.apply_to_selection(|m| m.bold = next);
                self.dirty = true;
                msg = format!("Bold {}", if next { "ON" } else { "OFF" });
            }
            "home.italic" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.italic).unwrap_or(false);
                self.apply_to_selection(|m| m.italic = next);
                self.dirty = true;
                msg = format!("Italic {}", if next { "ON" } else { "OFF" });
            }
            "home.underline" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.underline).unwrap_or(false);
                self.apply_to_selection(|m| m.underline = next);
                self.dirty = true;
                msg = format!("Underline {}", if next { "ON" } else { "OFF" });
            }
            "home.strike" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.strikethrough).unwrap_or(false);
                self.apply_to_selection(|m| m.strikethrough = next);
                self.dirty = true;
                msg = format!("Strikethrough {}", if next { "ON" } else { "OFF" });
            }
            "home.font_family" => {
                let fam = payload.get("value").and_then(Value::as_str).unwrap_or("Inter").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.font_family = fam.clone());
                self.dirty = true;
                msg = format!("Font set to {}", fam);
            }
            "home.font_size" => {
                let sz = payload.get("value").and_then(Value::as_u64).unwrap_or(11).clamp(6, 72) as u16;
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = sz);
                self.dirty = true;
                msg = format!("Font size {}pt", sz);
            }
            "home.font_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = (m.font_size + 1).min(72));
                self.dirty = true;
                msg = "Increased font size".to_owned();
            }
            "home.font_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = m.font_size.saturating_sub(1).max(6));
                self.dirty = true;
                msg = "Decreased font size".to_owned();
            }
            "home.fg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.fg_color = col.clone());
                self.dirty = true;
                msg = format!("Font color {}", if col.is_empty() { "Auto" } else { &col });
            }
            "home.bg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.bg_color = col.clone());
                self.dirty = true;
                msg = format!("Fill color {}", if col.is_empty() { "None" } else { &col });
            }
            "home.border" => {
                let b = payload.get("style").and_then(Value::as_str).unwrap_or("all").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.border = b.clone());
                self.dirty = true;
                msg = format!("Border: {}", b);
            }
            "home.align_h" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("left").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.h_align = a.clone());
                self.dirty = true;
                msg = format!("Align {}", a);
            }
            "home.align_v" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("middle").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.v_align = a.clone());
                self.dirty = true;
                msg = format!("Vertical align {}", a);
            }
            "home.indent_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = (m.indent + 1).min(8));
                self.dirty = true;
                msg = "Increased indent".to_owned();
            }
            "home.indent_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = m.indent.saturating_sub(1));
                self.dirty = true;
                msg = "Decreased indent".to_owned();
            }
            "home.wrap" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.wrap).unwrap_or(false);
                self.apply_to_selection(|m| m.wrap = next);
                self.dirty = true;
                msg = format!("Wrap Text {}", if next { "ON" } else { "OFF" });
            }
            "home.merge" => {
                let bounds = self.selection_bounds();
                self.push_undo();
                if let Some(pos) = self.active_extra().merged.iter().position(|m| *m == bounds) {
                    self.active_extra_mut().merged.remove(pos);
                    msg = "Unmerged cells".to_owned();
                } else if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                    self.active_extra_mut().merged.push(bounds);
                    self.apply_to_selection(|m| m.h_align = "center".to_owned());
                    msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                } else {
                    msg = "Select multiple cells to merge".to_owned();
                }
                self.dirty = true;
            }
            "home.num_fmt" => {
                let fmt = payload.get("value").and_then(Value::as_str).unwrap_or("general").to_owned();
                let custom = payload.get("custom").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = fmt.clone();
                    if !custom.is_empty() {
                        m.custom_fmt = custom.clone();
                    }
                });
                self.dirty = true;
                msg = format!("Format: {}", if !custom.is_empty() { &custom } else { &fmt });
            }
            "home.currency" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "currency".to_owned());
                self.dirty = true;
                msg = "Applied Accounting Currency".to_owned();
            }
            "home.percent" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "percent".to_owned());
                self.dirty = true;
                msg = "Applied Percent Style".to_owned();
            }
            "home.comma" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "comma".to_owned());
                self.dirty = true;
                msg = "Applied Comma Style".to_owned();
            }
            "home.dec_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "integer" | "number0" => "number2".to_owned(),
                        "percent" => "percent2".to_owned(),
                        _ => "number2".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Increased decimal places".to_owned();
            }
            "home.dec_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "number2" | "comma" => "number0".to_owned(),
                        "percent2" | "percent1" => "percent".to_owned(),
                        _ => "integer".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Decreased decimal places".to_owned();
            }
            "home.cond_fmt_add" => {
                let preset = payload.get("preset").and_then(Value::as_str).unwrap_or("data_bar_blue").to_owned();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        range_a1(b.0, b.1, b.2, b.3)
                    });
                let threshold = payload.get("threshold").and_then(Value::as_str).unwrap_or("0").to_owned();
                self.push_undo();
                let id = self.next_id;
                self.next_id += 1;
                self.active_extra_mut().cond_rules.push(CondRuleDto { id, range: range.clone(), preset: preset.clone(), threshold });
                self.dirty = true;
                msg = format!("Added {} on {}", preset, range);
            }
            "home.cond_fmt_clear" => {
                self.push_undo();
                self.active_extra_mut().cond_rules.clear();
                self.dirty = true;
                msg = "Cleared conditional formatting".to_owned();
            }
            "home.format_table" | "insert.table" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                for c in bounds.1..=bounds.3 {
                    let m = self.active_extra_mut().meta.entry((bounds.0, c)).or_default();
                    m.bold = true;
                    m.fg_color = "#FFFFFF".to_owned();
                    m.bg_color = "#0F7643".to_owned();
                }
                for r in (bounds.0 + 1)..=bounds.2 {
                    if (r - bounds.0) % 2 == 0 {
                        for c in bounds.1..=bounds.3 {
                            let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                            m.bg_color = "#F0FDF4".to_owned();
                        }
                    }
                }
                self.active_extra_mut().filter_range = Some(bounds);
                self.dirty = true;
                msg = format!("Formatted table {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
            }
            "home.cell_style" => {
                let style = payload.get("style").and_then(Value::as_str).unwrap_or("accent");
                self.push_undo();
                self.apply_to_selection(|m| match style {
                    "good" => { m.bg_color = "#DCFCE7".to_owned(); m.fg_color = "#0F7643".to_owned(); m.bold = true; }
                    "bad" => { m.bg_color = "#FEE2E2".to_owned(); m.fg_color = "#DC2626".to_owned(); m.bold = true; }
                    "neutral" => { m.bg_color = "#FEF3C7".to_owned(); m.fg_color = "#92400E".to_owned(); }
                    "heading" => { m.bold = true; m.border = "bottom".to_owned(); m.font_size = 13; }
                    "total" => { m.bold = true; m.border = "top_bottom".to_owned(); m.bg_color = "#F3F4F6".to_owned(); }
                    _ => { m.bg_color = "#EFF6FF".to_owned(); m.fg_color = "#1D4ED8".to_owned(); }
                });
                self.dirty = true;
                msg = format!("Applied '{}' style", style);
            }
            "home.insert_row" => {
                self.push_undo();
                let at = self.active_row;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .map(|((r, c), v)| ((if r >= at { r + 1 } else { r }, c), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .map(|((r, c), v)| ((if r >= at { r + 1 } else { r }, c), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, true, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted row {}", at + 1);
            }
            "home.delete_row" => {
                self.push_undo();
                let at = self.active_row;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter(|((r, _), _)| *r != at)
                    .map(|((r, c), v)| ((if r > at { r - 1 } else { r }, c), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter(|((r, _), _)| *r != at)
                    .map(|((r, c), v)| ((if r > at { r - 1 } else { r }, c), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, true, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted row {}", at + 1);
            }
            "home.insert_col" => {
                self.push_undo();
                let at = self.active_col;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .map(|((r, c), v)| ((r, if c >= at { c + 1 } else { c }), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .map(|((r, c), v)| ((r, if c >= at { c + 1 } else { c }), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, false, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted column {}", col_to_letters(at));
            }
            "home.delete_col" => {
                self.push_undo();
                let at = self.active_col;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter(|((_, c), _)| *c != at)
                    .map(|((r, c), v)| ((r, if c > at { c - 1 } else { c }), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter(|((_, c), _)| *c != at)
                    .map(|((r, c), v)| ((r, if c > at { c - 1 } else { c }), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, false, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted column {}", col_to_letters(at));
            }
            "home.clear_all" | "home.clear_contents" | "home.clear_formats" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.push_undo();
                let ex = self.active_extra_mut();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        if cmd != "home.clear_formats" {
                            ex.raw_cells.remove(&(r, c));
                        }
                        if cmd != "home.clear_contents" {
                            ex.meta.remove(&(r, c));
                        }
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Cleared {}", range_a1(r0, c0, r1, c1));
            }
            "home.fill_series" => {
                let sr0 = payload.get("sr0").and_then(Value::as_u64).unwrap_or(self.sel_r0 as u64) as u32;
                let sc0 = payload.get("sc0").and_then(Value::as_u64).unwrap_or(self.sel_c0 as u64) as u32;
                let sr1 = payload.get("sr1").and_then(Value::as_u64).unwrap_or(self.sel_r1 as u64) as u32;
                let sc1 = payload.get("sc1").and_then(Value::as_u64).unwrap_or(self.sel_c1 as u64) as u32;
                let tr1 = payload.get("tr1").and_then(Value::as_u64).unwrap_or(sr1 as u64) as u32;
                let tc1 = payload.get("tc1").and_then(Value::as_u64).unwrap_or(sc1 as u64) as u32;
                if tr1 > sr1 {
                    self.push_undo();
                    for c in sc0..=sc1 {
                        let seed_count = (sr1 - sr0 + 1) as usize;
                        let seeds: Vec<String> = (sr0..=sr1)
                            .map(|r| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                            .collect();
                        let nums: Vec<f64> = seeds.iter().filter_map(|s| s.trim().parse::<f64>().ok()).collect();
                        let is_linear = nums.len() == seed_count && seed_count >= 2;
                        let step = if is_linear { nums[1] - nums[0] } else { 0.0 };
                        for r in (sr1 + 1)..=tr1 {
                            let val = if is_linear {
                                let n = nums[nums.len() - 1] + step * ((r - sr1) as f64);
                                if (n - n.round()).abs() < 1e-12 { format!("{}", n.round() as i64) } else { format!("{n}") }
                            } else {
                                let idx = ((r - sr1 - 1) as usize) % seed_count;
                                let src = &seeds[idx];
                                if src.starts_with('=') {
                                    shift_formula_refs(src, (r - (sr0 + idx as u32)) as i64, 0)
                                } else {
                                    src.clone()
                                }
                            };
                            self.active_extra_mut().raw_cells.insert((r, c), val);
                        }
                    }
                    self.sel_r0 = sr0;
                    self.sel_c0 = sc0;
                    self.sel_r1 = tr1;
                    self.sel_c1 = sc1;
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled series {}", range_a1(sr0, sc0, tr1, sc1));
                } else if tc1 > sc1 {
                    self.push_undo();
                    for r in sr0..=sr1 {
                        let src = self.active_extra().raw_cells.get(&(r, sc1)).cloned().unwrap_or_default();
                        for c in (sc1 + 1)..=tc1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c - sc1) as i64) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.sel_r0 = sr0;
                    self.sel_c0 = sc0;
                    self.sel_r1 = sr1;
                    self.sel_c1 = tc1;
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled right {}", range_a1(sr0, sc0, sr1, tc1));
                } else {
                    msg = "Nothing to fill".to_owned();
                }
            }
            "home.fill_down" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                if r1 > r0 {
                    self.push_undo();
                    for c in c0..=c1 {
                        let src = self.active_extra().raw_cells.get(&(r0, c)).cloned().unwrap_or_default();
                        for r in (r0 + 1)..=r1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, (r - r0) as i64, 0) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled down {}", range_a1(r0, c0, r1, c1));
                } else {
                    msg = "Select at least 2 rows to fill down".to_owned();
                }
            }
            "home.fill_right" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                if c1 > c0 {
                    self.push_undo();
                    for r in r0..=r1 {
                        let src = self.active_extra().raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                        for c in (c0 + 1)..=c1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c - c0) as i64) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled right {}", range_a1(r0, c0, r1, c1));
                } else {
                    msg = "Select at least 2 columns to fill right".to_owned();
                }
            }
            "home.autosum" => {
                let func = payload.get("func").and_then(Value::as_str).unwrap_or("SUM").to_ascii_uppercase();
                let (r0, c0, r1, _c1) = self.selection_bounds();
                self.push_undo();
                let (tr, tc, formula) = if r1 > r0 {
                    (r1 + 1, c0, format!("={}({}:{})", func, addr_a1(r0, c0), addr_a1(r1, c0)))
                } else if r0 > 0 {
                    let mut start = r0 - 1;
                    while start > 0 && self.active_extra().raw_cells.contains_key(&(start - 1, c0)) {
                        start -= 1;
                    }
                    (r0, c0, format!("={}({}:{})", func, addr_a1(start, c0), addr_a1(r0 - 1, c0)))
                } else {
                    (r0, c0, format!("={}(0)", func))
                };
                self.active_extra_mut().raw_cells.insert((tr, tc), formula.clone());
                self.active_row = tr;
                self.active_col = tc;
                self.sel_r0 = tr;
                self.sel_c0 = tc;
                self.sel_r1 = tr;
                self.sel_c1 = tc;
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted {} in {}", formula, addr_a1(tr, tc));
            }
            "home.autofit_col" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let sheet = self.active_sheet.clone();
                let rows: Vec<u32> = self.active_extra().raw_cells.keys().filter(|(_, c)| *c == col).map(|(r, _)| *r).collect();
                let mut max_len = 6usize;
                for r in rows {
                    let (disp, _, _, _) = self.format_display(&sheet, (r, col));
                    max_len = max_len.max(disp.chars().count());
                }
                let width = ((max_len as u32) * 7 + 28).clamp(56, 360);
                self.active_extra_mut().col_widths.insert(col, width);
                msg = format!("AutoFit column {} to {}px", col_to_letters(col), width);
            }
            "home.set_col_width" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let w = payload.get("width").and_then(Value::as_u64).unwrap_or(DEFAULT_COL_W as u64).clamp(40, 480) as u32;
                self.active_extra_mut().col_widths.insert(col, w);
                msg = format!("Column {} width {}px", col_to_letters(col), w);
            }
            "home.set_row_height" => {
                let row = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let h = payload.get("height").and_then(Value::as_u64).unwrap_or(DEFAULT_ROW_H as u64).clamp(16, 160) as u32;
                self.active_extra_mut().row_heights.insert(row, h);
                msg = format!("Row {} height {}px", row + 1, h);
            }
            "home.apply_format" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    if let Some(v) = payload.get("numFmt").and_then(Value::as_str) { m.num_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("customFmt").and_then(Value::as_str) { m.custom_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("fontFamily").and_then(Value::as_str) { m.font_family = v.to_owned(); }
                    if let Some(v) = payload.get("fontSize").and_then(Value::as_u64) { m.font_size = v.clamp(6, 72) as u16; }
                    if let Some(v) = payload.get("bold").and_then(Value::as_bool) { m.bold = v; }
                    if let Some(v) = payload.get("italic").and_then(Value::as_bool) { m.italic = v; }
                    if let Some(v) = payload.get("underline").and_then(Value::as_bool) { m.underline = v; }
                    if let Some(v) = payload.get("strikethrough").and_then(Value::as_bool) { m.strikethrough = v; }
                    if let Some(v) = payload.get("fgColor").and_then(Value::as_str) { m.fg_color = v.to_owned(); }
                    if let Some(v) = payload.get("bgColor").and_then(Value::as_str) { m.bg_color = v.to_owned(); }
                    if let Some(v) = payload.get("hAlign").and_then(Value::as_str) { m.h_align = v.to_owned(); }
                    if let Some(v) = payload.get("vAlign").and_then(Value::as_str) { m.v_align = v.to_owned(); }
                    if let Some(v) = payload.get("wrap").and_then(Value::as_bool) { m.wrap = v; }
                    if let Some(v) = payload.get("border").and_then(Value::as_str) { m.border = v.to_owned(); }
                });
                self.dirty = true;
                msg = format!("Applied Format Cells to {}", range_a1(self.sel_r0, self.sel_c0, self.sel_r1, self.sel_c1));
            }

            // === INSERT ===
            "insert.pivot" | "data.pivot_config" => {
                if let Some(rf) = payload.get("rowField").and_then(Value::as_str) {
                    self.pivot.row_field = rf.to_owned();
                }
                if let Some(vf) = payload.get("valueFields").and_then(Value::as_array) {
                    self.pivot.value_fields = vf.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                if let Some(agg) = payload.get("aggregation").and_then(Value::as_str) {
                    self.pivot.aggregation = agg.to_owned();
                }
                if let Some(rng) = payload.get("sourceRange").and_then(Value::as_str) {
                    self.pivot.source_range = rng.to_owned();
                }
                self.rebuild_pivot_sheet();
                self.pivot.open = true;
                msg = format!("Built Pivot Summary ({})", self.pivot.aggregation);
            }
            "data.pivot_toggle" => {
                self.pivot.open = !self.pivot.open;
                if self.pivot.open {
                    self.sync_pivot_to_active_sheet();
                }
                msg = format!("PivotTable Fields {}", if self.pivot.open { "opened" } else { "closed" });
            }
            "insert.chart_bar" | "insert.chart_line" | "insert.chart_pie" => {
                let ctype = match cmd {
                    "insert.chart_line" => "line",
                    "insert.chart_pie" => "pie",
                    _ => "bar",
                };
                let (r0, c0, r1, c1) = self.selection_bounds();
                let (dr0, dc0, dr1, dc1) = if r0 == r1 && c0 == c1 {
                    self.detect_table_bounds()
                } else {
                    (r0, c0, r1, c1)
                };
                let range = range_a1(dr0, dc0, dr1, dc1);
                let title = payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{} вЂ” {}", self.active_sheet, match ctype { "line" => "Trend", "pie" => "Share", _ => "Comparison" }));
                self.push_undo();
                let id = self.next_id;
                self.next_id += 1;
                let offset = (self.active_extra().charts.len() as f32) * 24.0;
                let sub = format!("{}!{}", self.active_sheet, range);
                self.active_extra_mut().charts.push(ChartSpecInternal {
                    id,
                    title,
                    subtitle: sub,
                    chart_type: ctype.to_owned(),
                    range: range.clone(),
                    x: 420.0 + offset,
                    y: 18.0 + offset,
                    w: 480.0,
                    h: 242.0,
                });
                self.dirty = true;
                msg = format!("Inserted {} chart ({})", ctype, range);
            }
            "insert.chart_delete" => {
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                self.push_undo();
                self.active_extra_mut().charts.retain(|c| c.id != id);
                self.dirty = true;
                msg = format!("Deleted chart #{}", id);
            }
            "insert.chart_move" => {
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                if let Some(ch) = self.active_extra_mut().charts.iter_mut().find(|c| c.id == id) {
                    if let Some(x) = payload.get("x").and_then(Value::as_f64) { ch.x = x as f32; }
                    if let Some(y) = payload.get("y").and_then(Value::as_f64) { ch.y = y as f32; }
                    if let Some(w) = payload.get("w").and_then(Value::as_f64) { ch.w = (w as f32).max(260.0); }
                    if let Some(h) = payload.get("h").and_then(Value::as_f64) { ch.h = (h as f32).max(160.0); }
                }
                msg = format!("Moved chart #{}", id);
            }
            "insert.sparkline" => {
                let rng = payload.get("range").and_then(Value::as_str).unwrap_or("B2:B7").to_owned();
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                self.active_extra_mut().meta.entry((r, c)).or_default().sparkline_range = Some(rng.clone());
                self.dirty = true;
                msg = format!("Inserted sparkline ({}) at {}", rng, addr_a1(r, c));
            }
            "insert.checkbox" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.push_undo();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        self.active_extra_mut().meta.entry((r, c)).or_default().checkbox = Some(false);
                        self.active_extra_mut().raw_cells.insert((r, c), "FALSE".to_owned());
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted checkbox at {}", range_a1(r0, c0, r1, c1));
            }
            "insert.link" => {
                let url = payload.get("url").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let text = payload.get("text").and_then(Value::as_str).unwrap_or(&url).to_owned();
                if url.is_empty() {
                    return Err("URL cannot be empty".to_owned());
                }
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                m.hyperlink = Some(url.clone());
                m.fg_color = "#2563EB".to_owned();
                m.underline = true;
                self.active_extra_mut().raw_cells.insert((r, c), text);
                self.dirty = true;
                msg = format!("Inserted link {}", url);
            }
            "insert.symbol" => {
                let sym = payload.get("symbol").and_then(Value::as_str).unwrap_or("В±");
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let cur = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                self.active_extra_mut().raw_cells.insert((r, c), format!("{}{}", cur, sym));
                self.dirty = true;
                msg = format!("Inserted symbol {}", sym);
            }
            "insert.header_footer" => {
                if let Some(h) = payload.get("header").and_then(Value::as_str) {
                    self.settings.header_text = h.to_owned();
                }
                if let Some(f) = payload.get("footer").and_then(Value::as_str) {
                    self.settings.footer_text = f.to_owned();
                }
                msg = "Updated header / footer".to_owned();
            }
            "insert.sheet" => {
                self.push_undo();
                let mut idx = self.sheets_order.len() + 1;
                let mut name = format!("Sheet{}", idx);
                while self.sheets_order.contains(&name) {
                    idx += 1;
                    name = format!("Sheet{}", idx);
                }
                self.sheets_order.push(name.clone());
                self.extras.insert(name.clone(), SheetExtra::default());
                self.calc_cache.insert(name.clone(), BTreeMap::new());
                self.active_sheet = name.clone();
                self.active_row = 0;
                self.active_col = 0;
                self.sel_r0 = 0;
                self.sel_c0 = 0;
                self.sel_r1 = 0;
                self.sel_c1 = 0;
                self.dirty = true;
                msg = format!("Added sheet {}", name);
            }

            // === DRAW ===
            "draw.tool" => {
                self.draw_tool = payload.get("tool").and_then(Value::as_str).unwrap_or("select").to_owned();
                msg = format!("Draw tool: {}", self.draw_tool);
            }
            "draw.color" => {
                self.draw_color = payload.get("color").and_then(Value::as_str).unwrap_or("#0F7643").to_owned();
                msg = format!("Ink color: {}", self.draw_color);
            }
            "draw.stroke_add" => {
                let pts: Vec<(f32, f32)> = payload
                    .get("points")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                let x = p.get(0)?.as_f64()? as f32;
                                let y = p.get(1)?.as_f64()? as f32;
                                Some((x, y))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if pts.len() >= 2 {
                    let id = self.next_id;
                    self.next_id += 1;
                    let width = payload.get("width").and_then(Value::as_f64).unwrap_or(2.2) as f32;
                    let color = self.draw_color.clone();
                    let tool = self.draw_tool.clone();
                    self.active_extra_mut().strokes.push(DrawingStrokeDto { id, tool, color, width, points: pts });
                    self.dirty = true;
                }
                msg = "Added ink stroke".to_owned();
            }
            "draw.clear" => {
                self.push_undo();
                self.active_extra_mut().strokes.clear();
                self.dirty = true;
                msg = "Cleared all ink strokes".to_owned();
            }

            // === PAGE LAYOUT ===
            "page.orientation" => {
                let next = payload
                    .get("value")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| if self.settings.page_orientation == "portrait" { "landscape" } else { "portrait" }.to_owned());
                self.settings.page_orientation = next.clone();
                msg = format!("Orientation: {}", next);
            }
            "page.size" => {
                self.settings.page_size = payload.get("value").and_then(Value::as_str).unwrap_or("A4").to_owned();
                msg = format!("Paper size: {}", self.settings.page_size);
            }
            "page.margins" => {
                self.settings.page_margins = payload.get("value").and_then(Value::as_str).unwrap_or("normal").to_owned();
                msg = format!("Margins: {}", self.settings.page_margins);
            }
            "page.print_area" => {
                let rng = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        range_a1(b.0, b.1, b.2, b.3)
                    });
                self.settings.print_area = rng.clone();
                msg = format!("Print Area set to {}", rng);
            }
            "page.scale" => {
                let sc = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(25, 200) as u16;
                self.settings.page_scale = sc;
                msg = format!("Print scale {}%", sc);
            }

            // === FORMULAS ===
            "formulas.insert_fn" => {
                let expr = payload.get("formula").and_then(Value::as_str).unwrap_or("=SUM()");
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                self.active_extra_mut().raw_cells.insert((r, c), expr.to_owned());
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted {} at {}", expr, addr_a1(r, c));
            }
            "formulas.define_name" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let refers = payload
                    .get("refersTo")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        format!("{}!{}", self.active_sheet, range_a1(b.0, b.1, b.2, b.3))
                    });
                if name.is_empty() {
                    return Err("Name cannot be empty".to_owned());
                }
                self.push_undo();
                if let Some(nr) = self.named_ranges.iter_mut().find(|n| n.name.eq_ignore_ascii_case(&name)) {
                    nr.refers_to = refers.clone();
                } else {
                    self.named_ranges.push(NamedRangeDto { name: name.clone(), refers_to: refers.clone() });
                }
                self.dirty = true;
                msg = format!("Defined name {} = {}", name, refers);
            }
            "formulas.delete_name" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                self.push_undo();
                self.named_ranges.retain(|n| !n.name.eq_ignore_ascii_case(name));
                self.dirty = true;
                msg = format!("Deleted name {}", name);
            }
            "formulas.trace_precedents" => {
                let raw = self.active_extra().raw_cells.get(&(self.active_row, self.active_col)).cloned().unwrap_or_default();
                self.trace_precedents = extract_cell_refs(&raw).into_iter().map(|(r, c)| addr_a1(r, c)).collect();
                self.trace_mode = "precedents".to_owned();
                msg = format!("Tracing {} precedent(s)", self.trace_precedents.len());
            }
            "formulas.trace_dependents" => {
                let target = (self.active_row, self.active_col);
                self.trace_dependents = self
                    .active_extra()
                    .raw_cells
                    .iter()
                    .filter(|(_, r)| r.starts_with('=') && extract_cell_refs(r).contains(&target))
                    .map(|(&(r, c), _)| addr_a1(r, c))
                    .collect();
                self.trace_mode = "dependents".to_owned();
                msg = format!("Tracing {} dependent(s)", self.trace_dependents.len());
            }
            "formulas.remove_arrows" => {
                self.trace_precedents.clear();
                self.trace_dependents.clear();
                self.trace_mode = "none".to_owned();
                msg = "Removed trace arrows".to_owned();
            }
            "formulas.show_formulas" => {
                self.settings.show_formulas = !self.settings.show_formulas;
                msg = format!("Show Formulas {}", if self.settings.show_formulas { "ON" } else { "OFF" });
            }
            "formulas.xray" | "formulas.heatmap" => {
                let rep = self.build_xray_report();
                extra_data = Some(serde_json::to_value(&rep).map_err(|e| e.to_string())?);
                msg = if cmd == "formulas.heatmap" {
                    format!("Recalc heatmap ready ({} hot cells)", rep.heatmap.len())
                } else {
                    format!("X-Ray trace ready for {}", rep.target)
                };
            }
            "formulas.recalc" => {
                self.recalc_all();
                msg = format!("Recalculated in {:.2} ms", self.active_eval_ms);
            }
            "formulas.calc_mode" => {
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("auto");
                let _ = CalcMode::from_xml(mode);
                self.settings.calc_mode = mode.to_owned();
                msg = format!("Calculation mode: {}", mode);
            }

            // === DATA ===
            "data.sort_asc" | "data.sort_desc" => {
                let asc = cmd == "data.sort_asc";
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                let sort_col = self.active_col.clamp(bounds.1, bounds.3);
                self.push_undo();
                let sheet = self.active_sheet.clone();
                let mut rows_data: Vec<(String, f64, Vec<(String, CellMeta)>)> = Vec::new();
                for r in (bounds.0 + 1)..=bounds.2 {
                    let (disp, _, _, _) = self.format_display(&sheet, (r, sort_col));
                    let num = match self.calc_cache.get(&sheet).and_then(|m| m.get(&(r, sort_col))) {
                        Some(CellValue::Number(n)) => *n,
                        _ => f64::NAN,
                    };
                    let cells_row: Vec<(String, CellMeta)> = (bounds.1..=bounds.3)
                        .map(|c| {
                            let raw = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                            let meta = self.active_extra().meta.get(&(r, c)).cloned().unwrap_or_default();
                            (raw, meta)
                        })
                        .collect();
                    rows_data.push((disp, num, cells_row));
                }
                rows_data.sort_by(|a, b| {
                    let ord = if a.1.is_finite() && b.1.is_finite() {
                        a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)
                    } else {
                        a.0.to_lowercase().cmp(&b.0.to_lowercase())
                    };
                    if asc { ord } else { ord.reverse() }
                });
                for (i, (_, _, row_cells)) in rows_data.into_iter().enumerate() {
                    let r = bounds.0 + 1 + i as u32;
                    for (j, (raw, meta)) in row_cells.into_iter().enumerate() {
                        let c = bounds.1 + j as u32;
                        if raw.is_empty() {
                            self.active_extra_mut().raw_cells.remove(&(r, c));
                        } else {
                            self.active_extra_mut().raw_cells.insert((r, c), raw);
                        }
                        self.active_extra_mut().meta.insert((r, c), meta);
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Sorted {} {}", col_to_letters(sort_col), if asc { "Aв†’Z" } else { "Zв†’A" });
            }
            "data.filter_toggle" => {
                if self.active_extra().filter_range.is_some() {
                    self.active_extra_mut().filter_range = None;
                    self.active_extra_mut().filter_hidden.clear();
                    msg = "AutoFilter turned OFF".to_owned();
                } else {
                    let b = self.detect_table_bounds();
                    self.active_extra_mut().filter_range = Some(b);
                    msg = format!("AutoFilter enabled on {}", range_a1(b.0, b.1, b.2, b.3));
                }
            }
            "data.filter_apply" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(0) as u32;
                let hidden: BTreeSet<String> = payload
                    .get("hidden")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                if hidden.is_empty() {
                    self.active_extra_mut().filter_hidden.remove(&col);
                } else {
                    self.active_extra_mut().filter_hidden.insert(col, hidden);
                }
                msg = format!("Updated filter on column {}", col_to_letters(col));
            }
            "data.filter_clear" => {
                self.active_extra_mut().filter_hidden.clear();
                msg = "Cleared column filters".to_owned();
            }
            "data.dedupe" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                let mut seen_keys = BTreeSet::new();
                let mut kept = Vec::new();
                let mut removed = 0usize;
                for r in bounds.0..=bounds.2 {
                    let key: Vec<String> = (bounds.1..=bounds.3)
                        .map(|c| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                        .collect();
                    if seen_keys.insert(key.join("\u{1f}")) {
                        let meta_row: Vec<CellMeta> = (bounds.1..=bounds.3)
                            .map(|c| self.active_extra().meta.get(&(r, c)).cloned().unwrap_or_default())
                            .collect();
                        kept.push((key, meta_row));
                    } else {
                        removed += 1;
                    }
                }
                for r in bounds.0..=bounds.2 {
                    for c in bounds.1..=bounds.3 {
                        self.active_extra_mut().raw_cells.remove(&(r, c));
                    }
                }
                for (i, (vals, metas)) in kept.into_iter().enumerate() {
                    let r = bounds.0 + i as u32;
                    for (j, (v, m)) in vals.into_iter().zip(metas).enumerate() {
                        let c = bounds.1 + j as u32;
                        if !v.is_empty() {
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                        self.active_extra_mut().meta.insert((r, c), m);
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Removed {} duplicate row(s)", removed);
            }
            "data.text_to_columns" => {
                let delim = payload.get("delimiter").and_then(Value::as_str).unwrap_or(",");
                let (r0, c0, r1, _c1) = self.selection_bounds();
                self.push_undo();
                let mut split_count = 0usize;
                for r in r0..=r1 {
                    if let Some(raw) = self.active_extra().raw_cells.get(&(r, c0)).cloned() {
                        let parts: Vec<&str> = raw.split(delim).collect();
                        if parts.len() > 1 {
                            for (i, part) in parts.iter().enumerate() {
                                self.active_extra_mut().raw_cells.insert((r, c0 + i as u32), part.trim().to_owned());
                            }
                            split_count += 1;
                        }
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Split {} row(s) by '{}'", split_count, delim);
            }
            "data.goal_seek" => {
                let target_addr = payload.get("targetCell").and_then(Value::as_str).unwrap_or("C8");
                let target_val = payload.get("targetValue").and_then(Value::as_f64).unwrap_or(400.0);
                let changing_addr = payload.get("changingCell").and_then(Value::as_str).unwrap_or("C2");
                let (Some(t_rc), Some(c_rc)) = (parse_a1(target_addr), parse_a1(changing_addr)) else {
                    return Err("Invalid cell reference for Goal Seek".to_owned());
                };
                self.push_undo();
                let orig = self.active_extra().raw_cells.get(&c_rc).cloned().unwrap_or_else(|| "0".to_owned());
                let x0 = orig.parse::<f64>().unwrap_or(0.0);
                let mut eval_at = |x: f64| -> f64 {
                    self.active_extra_mut().raw_cells.insert(c_rc, format!("{}", x));
                    self.recalc_all();
                    match self.calc_cache.get(&self.active_sheet).and_then(|m| m.get(&t_rc)) {
                        Some(CellValue::Number(n)) => *n,
                        _ => f64::NAN,
                    }
                };
                let sol = analytics_solver::goal_seek(|x| eval_at(x), target_val, x0, 1e-6, 100);
                match sol {
                    Ok(res) => {
                        let rounded = (res * 10000.0).round() / 10000.0;
                        self.active_extra_mut().raw_cells.insert(c_rc, format!("{}", rounded));
                        self.dirty = true;
                        self.recalc_all();
                        msg = format!("Goal Seek converged: {} = {}", changing_addr, rounded);
                    }
                    Err(e) => {
                        self.active_extra_mut().raw_cells.insert(c_rc, orig);
                        self.recalc_all();
                        return Err(format!("Goal Seek failed: {:?}", e));
                    }
                }
            }
            "data.subtotal" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                let sr = bounds.2 + 1;
                self.active_extra_mut().raw_cells.insert((sr, bounds.1), "Subtotal".to_owned());
                self.active_extra_mut().meta.entry((sr, bounds.1)).or_default().bold = true;
                for c in (bounds.1 + 1)..=bounds.3 {
                    let f = format!("=SUM({}:{})", addr_a1(bounds.0 + 1, c), addr_a1(bounds.2, c));
                    self.active_extra_mut().raw_cells.insert((sr, c), f);
                    let m = self.active_extra_mut().meta.entry((sr, c)).or_default();
                    m.bold = true;
                    m.border = "top_bottom".to_owned();
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted Subtotal row {}", sr + 1);
            }
            "data.import_csv" => {
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .add_filter("CSV/TSV", &["csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto { ok: true, message: "Import cancelled".to_owned(), snapshot: self.snapshot(), data: None });
                };
                self.import_csv_into_sheet(&path)?;
                msg = format!("Imported {}", path);
            }

            // === REVIEW ===
            "review.comment_add" => {
                let text = payload.get("text").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                m.comment = if text.is_empty() { None } else { Some(text.clone()) };
                self.dirty = true;
                msg = format!("{} comment on {}", if text.is_empty() { "Removed" } else { "Saved" }, addr_a1(r, c));
            }
            "review.comment_delete" => {
                let addr = payload.get("addr").and_then(Value::as_str);
                let rc = addr.and_then(parse_a1).unwrap_or((self.active_row, self.active_col));
                self.push_undo();
                if let Some(m) = self.active_extra_mut().meta.get_mut(&rc) {
                    m.comment = None;
                }
                self.dirty = true;
                msg = format!("Deleted comment on {}", addr_a1(rc.0, rc.1));
            }
            "review.comments_toggle" => {
                self.settings.show_comments = !self.settings.show_comments;
                msg = format!("Comments {}", if self.settings.show_comments { "shown" } else { "hidden" });
            }
            "review.protect_toggle" => {
                let sh_name = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                ex.protected = !ex.protected;
                let prot = ex.protected;
                msg = format!("Sheet {} {}", sh_name, if prot { "protected" } else { "unprotected" });
            }
            "review.risk_audit" => {
                let (score, label, findings) = self.compute_risk_findings();
                extra_data = Some(json!({ "score": score, "label": label, "findings": findings }));
                msg = format!("Risk Audit complete: {} findings ({})", findings.len(), label);
            }
            "review.pr_accept_all" => {
                self.push_undo();
                if let Some(br) = self.pr_branch.as_mut() {
                    let changes: Vec<_> = br.diffs.iter().filter(|d| d.accepted.is_none()).cloned().collect();
                    for d in &changes {
                        if let Some((r, c)) = parse_a1(&d.addr) {
                            self.extras.entry(d.sheet.clone()).or_default().raw_cells.insert((r, c), d.after.clone());
                        }
                    }
                    for d in &mut br.diffs {
                        if d.accepted.is_none() {
                            d.accepted = Some(true);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Accepted {} agent change(s)", changes.len());
                } else {
                    msg = "No active agent PR branch".to_owned();
                }
            }
            "review.pr_reject_all" => {
                if let Some(br) = self.pr_branch.as_mut() {
                    for d in &mut br.diffs {
                        if d.accepted.is_none() {
                            d.accepted = Some(false);
                        }
                    }
                    msg = "Rejected all pending agent changes".to_owned();
                } else {
                    msg = "No active agent PR branch".to_owned();
                }
            }
            "review.pr_accept_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("").to_owned();
                let sheet = payload
                    .get("sheet")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_sheet.clone());
                self.push_undo();
                let mut applied = None;
                if let Some(br) = self.pr_branch.as_mut() {
                    if let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                        d.accepted = Some(true);
                        applied = Some((d.sheet.clone(), d.addr.clone(), d.after.clone()));
                    }
                }
                if let Some((sh, a, after)) = applied {
                    if let Some((r, c)) = parse_a1(&a) {
                        self.extras.entry(sh.clone()).or_default().raw_cells.insert((r, c), after);
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Accepted {}!{}", sh, a);
                } else {
                    return Err(format!("PR diff not found for {}!{}", sheet, addr));
                }
            }
            "review.pr_reject_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("");
                let sheet = payload.get("sheet").and_then(Value::as_str).unwrap_or(&self.active_sheet);
                if let Some(br) = self.pr_branch.as_mut() {
                    if let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                        d.accepted = Some(false);
                        msg = format!("Rejected {}!{}", sheet, addr);
                    } else {
                        return Err(format!("PR diff not found for {}!{}", sheet, addr));
                    }
                } else {
                    return Err("No active agent PR branch".to_owned());
                }
            }
            "review.pr_create_demo" => {
                self.seed_demo_pr_branch();
                msg = "Loaded agent branch PR #42".to_owned();
            }

            // === VIEW ===
            "view.mode" => {
                self.settings.view_mode = payload.get("mode").and_then(Value::as_str).unwrap_or("normal").to_owned();
                msg = format!("View mode: {}", self.settings.view_mode);
            }
            "view.gridlines" => {
                self.settings.show_gridlines = !self.settings.show_gridlines;
                msg = format!("Gridlines {}", if self.settings.show_gridlines { "ON" } else { "OFF" });
            }
            "view.headings" => {
                self.settings.show_headings = !self.settings.show_headings;
                msg = format!("Headings {}", if self.settings.show_headings { "ON" } else { "OFF" });
            }
            "view.formula_bar" => {
                self.settings.show_formula_bar = !self.settings.show_formula_bar;
                msg = format!("Formula bar {}", if self.settings.show_formula_bar { "ON" } else { "OFF" });
            }
            "view.ruler" => {
                self.settings.show_ruler = !self.settings.show_ruler;
                msg = format!("Ruler {}", if self.settings.show_ruler { "ON" } else { "OFF" });
            }
            "view.freeze_top_row" => {
                self.active_extra_mut().freeze_rows = 1;
                self.active_extra_mut().freeze_cols = 0;
                msg = "Froze top row".to_owned();
            }
            "view.freeze_first_col" => {
                self.active_extra_mut().freeze_rows = 0;
                self.active_extra_mut().freeze_cols = 1;
                msg = "Froze first column".to_owned();
            }
            "view.freeze_panes" => {
                let r = self.active_row;
                let c = self.active_col;
                self.active_extra_mut().freeze_rows = r;
                self.active_extra_mut().freeze_cols = c;
                msg = format!("Froze panes at {}", addr_a1(r, c));
            }
            "view.unfreeze" => {
                self.active_extra_mut().freeze_rows = 0;
                self.active_extra_mut().freeze_cols = 0;
                msg = "Unfroze panes".to_owned();
            }
            "view.zoom" => {
                let z = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(50, 200) as u16;
                self.zoom = z;
                msg = format!("Zoom {}%", z);
            }
            "view.theme" => {
                let next = payload
                    .get("theme")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| if self.settings.theme == "dark" { "light" } else { "dark" }.to_owned());
                let _ = ThemeMode::parse(&next);
                self.settings.theme = next.clone();
                self.persist_settings();
                msg = format!("Theme: {}", next);
            }

            // === AUTOMATE ===
            "automate.record_toggle" => {
                self.settings.macro_recording = !self.settings.macro_recording;
                msg = format!("Macro recording {}", if self.settings.macro_recording { "started" } else { "stopped" });
            }
            "automate.replay" => {
                let steps = self.settings.recorded_steps.clone();
                let was = self.settings.macro_recording;
                self.settings.macro_recording = false;
                let mut replayed = 0usize;
                for s in &steps {
                    if let Some((c, p)) = s.split_once(' ') {
                        let pv: Value = serde_json::from_str(p).unwrap_or(json!({}));
                        if self.dispatch(c, pv).is_ok() {
                            replayed += 1;
                        }
                    }
                }
                self.settings.macro_recording = was;
                msg = format!("Replayed {} recorded step(s)", replayed);
            }
            "automate.clear" => {
                self.settings.recorded_steps.clear();
                msg = "Cleared recorded steps".to_owned();
            }

            // === SHEETS ===
            "sheet.select" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                if !self.sheets_order.iter().any(|s| s == name) {
                    return Err(format!("Sheet not found: {}", name));
                }
                self.active_sheet = name.to_owned();
                self.trace_precedents.clear();
                self.trace_dependents.clear();
                self.trace_mode = "none".to_owned();
                self.sync_pivot_to_active_sheet();
                msg = format!("Switched to {}", name);
            }
            "sheet.rename" => {
                let old = payload.get("oldName").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                let new_name = payload.get("newName").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                if new_name.is_empty() || self.sheets_order.contains(&new_name) {
                    return Err("Invalid or duplicate sheet name".to_owned());
                }
                self.push_undo();
                if let Some(pos) = self.sheets_order.iter().position(|s| s == &old) {
                    self.sheets_order[pos] = new_name.clone();
                }
                if let Some(ex) = self.extras.remove(&old) {
                    self.extras.insert(new_name.clone(), ex);
                }
                if let Some(cc) = self.calc_cache.remove(&old) {
                    self.calc_cache.insert(new_name.clone(), cc);
                }
                if self.active_sheet == old {
                    self.active_sheet = new_name.clone();
                }
                self.dirty = true;
                msg = format!("Renamed {} to {}", old, new_name);
            }
            "sheet.delete" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                if self.sheets_order.len() <= 1 {
                    return Err("Cannot delete the last sheet".to_owned());
                }
                self.push_undo();
                self.sheets_order.retain(|s| s != &name);
                self.extras.remove(&name);
                self.calc_cache.remove(&name);
                if self.active_sheet == name {
                    self.active_sheet = self.sheets_order[0].clone();
                }
                self.dirty = true;
                msg = format!("Deleted sheet {}", name);
            }
            "sheet.move" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet);
                let delta = payload.get("delta").and_then(Value::as_i64).unwrap_or(0);
                if let Some(pos) = self.sheets_order.iter().position(|s| s == name) {
                    let next = (pos as i64 + delta).clamp(0, (self.sheets_order.len() - 1) as i64) as usize;
                    let item = self.sheets_order.remove(pos);
                    self.sheets_order.insert(next, item);
                    self.dirty = true;
                }
                msg = format!("Moved sheet {}", name);
            }

            // === SETTINGS ===
            "settings.save" => {
                if let Some(v) = payload.get("theme").and_then(Value::as_str) { self.settings.theme = ThemeMode::parse(v).as_str().to_owned(); }
                if let Some(v) = payload.get("defaultFont").and_then(Value::as_str) { self.settings.default_font = v.to_owned(); }
                if let Some(v) = payload.get("defaultFontSize").and_then(Value::as_u64) { self.settings.default_font_size = u16::from(settings_engine::clamp_font_size(v as u32)); }
                if let Some(v) = payload.get("sheetsInNew").and_then(Value::as_u64) { self.settings.sheets_in_new = u32::from(settings_engine::clamp_sheet_count(v as u32)); }
                if let Some(v) = payload.get("showMiniToolbar").and_then(Value::as_bool) { self.settings.show_mini_toolbar = v; }
                if let Some(v) = payload.get("calcMode").and_then(Value::as_str) { self.settings.calc_mode = CalcMode::from_xml(v).as_xml().to_owned(); }
                if let Some(v) = payload.get("iterative").and_then(Value::as_bool) { self.settings.iterative = v; }
                if let Some(v) = payload.get("maxIter").and_then(Value::as_u64) { self.settings.max_iter = v.clamp(1, 32_767) as u32; }
                if let Some(v) = payload.get("maxChange").and_then(Value::as_f64) { if v > 0.0 { self.settings.max_change = v; } }
                if let Some(v) = payload.get("refStyle").and_then(Value::as_str) {
                    let _ = if v == "R1C1" { RefStyle::R1C1 } else { RefStyle::A1 };
                    self.settings.ref_style = if v == "R1C1" { "R1C1" } else { "A1" }.to_owned();
                }
                if let Some(v) = payload.get("precisionAsDisplayed").and_then(Value::as_bool) { self.settings.precision_as_displayed = v; }
                if let Some(v) = payload.get("spellCheck").and_then(Value::as_bool) { self.settings.spell_check = v; }
                if let Some(v) = payload.get("autosave").and_then(Value::as_bool) { self.settings.autosave = v; }
                if let Some(v) = payload.get("autosaveInterval").and_then(Value::as_u64) { self.settings.autosave_interval = settings_engine::clamp_autosave_secs(v as u32); }
                if let Some(v) = payload.get("language").and_then(Value::as_str) {
                    if supported_locales().contains(&v) {
                        self.settings.language = v.to_owned();
                    }
                }
                if let Some(v) = payload.get("a11yHints").and_then(Value::as_bool) { self.settings.a11y_hints = v; }
                if let Some(v) = payload.get("allowPlugins").and_then(Value::as_bool) { self.settings.allow_plugins = v; }
                if let Some(v) = payload.get("riskBadgeEnabled").and_then(Value::as_bool) { self.settings.risk_badge_enabled = v; }
                if let Some(v) = payload.get("showGridlines").and_then(Value::as_bool) { self.settings.show_gridlines = v; }
                if let Some(v) = payload.get("showHeadings").and_then(Value::as_bool) { self.settings.show_headings = v; }
                if let Some(v) = payload.get("showFormulaBar").and_then(Value::as_bool) { self.settings.show_formula_bar = v; }
                if let Some(v) = payload.get("showRuler").and_then(Value::as_bool) { self.settings.show_ruler = v; }
                if let Some(v) = payload.get("showFormulas").and_then(Value::as_bool) { self.settings.show_formulas = v; }
                if let Some(v) = payload.get("zoom").and_then(Value::as_u64) { self.zoom = v.clamp(50, 200) as u16; }
                if let Some(v) = payload.get("csvDelimiter").and_then(Value::as_str) { self.settings.csv_delimiter = v.to_owned(); }
                if let Some(v) = payload.get("csvBom").and_then(Value::as_bool) { self.settings.csv_bom = v; }
                if let Some(v) = payload.get("autoFilterTables").and_then(Value::as_bool) { self.settings.auto_filter_tables = v; }
                if let Some(v) = payload.get("queryRowLimit").and_then(Value::as_u64) { self.settings.query_row_limit = v.clamp(100, 1_048_576) as u32; }
                if let Some(v) = payload.get("autoCorrect").and_then(Value::as_bool) { self.settings.auto_correct = v; }
                if let Some(v) = payload.get("flagDuplicates").and_then(Value::as_bool) { self.settings.flag_duplicates = v; }
                if let Some(v) = payload.get("backupOnSave").and_then(Value::as_bool) { self.settings.backup_on_save = v; }
                if let Some(v) = payload.get("defaultSaveFormat").and_then(Value::as_str) { self.settings.default_save_format = v.to_owned(); }
                if let Some(v) = payload.get("highContrast").and_then(Value::as_bool) { self.settings.high_contrast = v; }
                if let Some(v) = payload.get("reducedMotion").and_then(Value::as_bool) { self.settings.reduced_motion = v; }
                if let Some(v) = payload.get("ariaAnnouncements").and_then(Value::as_bool) { self.settings.aria_announcements = v; }
                if let Some(v) = payload.get("protectedView").and_then(Value::as_bool) { self.settings.protected_view = v; }
                if let Some(v) = payload.get("allowVba").and_then(Value::as_bool) { self.settings.allow_vba = v; }
                if let Some(v) = payload.get("allowUdf").and_then(Value::as_bool) { self.settings.allow_udf = v; }
                if let Some(arr) = payload.get("hiddenRibbonTabs").and_then(Value::as_array) {
                    self.settings.hidden_ribbon_tabs = arr.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                if let Some(arr) = payload.get("hiddenQatItems").and_then(Value::as_array) {
                    self.settings.hidden_qat_items = arr.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                self.persist_settings();
                msg = "Options saved".to_owned();
            }
            "settings.language" => {
                let code = payload.get("code").and_then(Value::as_str).unwrap_or("en");
                if !supported_locales().contains(&code) {
                    return Err(format!("Unsupported locale: {}", code));
                }
                self.settings.language = code.to_owned();
                self.persist_settings();
                msg = format!("Language set to {}", code);
            }
            "settings.reset" => {
                let prev = self.settings.recorded_steps.clone();
                let fresh = Self {
                    settings: SettingsDto {
                        theme: "light".to_owned(),
                        default_font: "Inter".to_owned(),
                        default_font_size: 11,
                        sheets_in_new: 1,
                        show_mini_toolbar: true,
                        calc_mode: "auto".to_owned(),
                        iterative: false,
                        max_iter: 100,
                        max_change: 0.001,
                        ref_style: "A1".to_owned(),
                        precision_as_displayed: false,
                        spell_check: true,
                        autosave: true,
                        autosave_interval: 60,
                        language: "en".to_owned(),
                        a11y_hints: true,
                        allow_plugins: true,
                        risk_badge_enabled: true,
                        show_gridlines: true,
                        show_headings: true,
                        show_formula_bar: true,
                        show_ruler: false,
                        show_comments: false,
                        show_formulas: false,
                        view_mode: "normal".to_owned(),
                        page_orientation: "landscape".to_owned(),
                        page_size: "A4".to_owned(),
                        page_margins: "normal".to_owned(),
                        print_area: String::new(),
                        page_scale: 100,
                        header_text: String::new(),
                        footer_text: "Page &P of &N".to_owned(),
                        macro_recording: false,
                        recorded_steps: prev,
                        csv_delimiter: ",".to_owned(),
                        csv_bom: true,
                        auto_filter_tables: true,
                        query_row_limit: 50_000,
                        auto_correct: true,
                        flag_duplicates: false,
                        backup_on_save: true,
                        default_save_format: "xlsx".to_owned(),
                        high_contrast: false,
                        reduced_motion: false,
                        aria_announcements: true,
                        protected_view: true,
                        allow_vba: false,
                        allow_udf: true,
                        hidden_ribbon_tabs: Vec::new(),
                        hidden_qat_items: Vec::new(),
                    },
                    ..Self::new_demo()
                };
                self.settings = fresh.settings;
                self.persist_settings();
                msg = "Options reset to defaults".to_owned();
            }

            other => {
                return Err(format!("Unknown command: {}", other));
            }
        }

        self.status_message = msg.clone();
        Ok(CommandResultDto {
            ok: true,
            message: msg,
            snapshot: self.snapshot(),
            data: extra_data,
        })
    }

    fn apply_to_selection(&mut self, mut f: impl FnMut(&mut CellMeta)) {
        let (r0, c0, r1, c1) = self.selection_bounds();
        let ex = self.active_extra_mut();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let m = ex.meta.entry((r, c)).or_default();
                f(m);
            }
        }
    }

    fn detect_table_bounds(&self) -> (u32, u32, u32, u32) {
        let ex = self.active_extra();
        if ex.raw_cells.is_empty() {
            return (0, 0, 0, 0);
        }
        let mut r0 = u32::MAX;
        let mut c0 = u32::MAX;
        let mut r1 = 0u32;
        let mut c1 = 0u32;
        for &(r, c) in ex.raw_cells.keys() {
            r0 = r0.min(r);
            c0 = c0.min(c);
            r1 = r1.max(r);
            c1 = c1.max(c);
        }
        (r0, c0, r1, c1)
    }

    fn rebuild_pivot_sheet(&mut self) {
        let src_name = self.pivot.source_sheet.clone();
        let bounds = parse_range(&self.pivot.source_range).unwrap_or((0, 0, 6, 4));
        let Some(src_ex) = self.extras.get(&src_name).cloned() else { return };
        let src_cache = self.calc_cache.get(&src_name).cloned().unwrap_or_default();

        // Map headers to columns
        let mut header_map: BTreeMap<String, u32> = BTreeMap::new();
        for c in bounds.1..=bounds.3 {
            if let Some(h) = src_ex.raw_cells.get(&(bounds.0, c)) {
                header_map.insert(h.clone(), c);
            }
        }
        let row_col = header_map.get(&self.pivot.row_field).copied().unwrap_or(bounds.1);
        let val_cols: Vec<(String, u32)> = self
            .pivot
            .value_fields
            .iter()
            .filter_map(|vf| header_map.get(vf).copied().map(|c| (vf.clone(), c)))
            .collect();
        let val_cols = if val_cols.is_empty() {
            vec![("Actual ($K)".to_owned(), (bounds.1 + 2).min(bounds.3))]
        } else {
            val_cols
        };

        let mut groups: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
        for r in (bounds.0 + 1)..=bounds.2 {
            let key = src_ex.raw_cells.get(&(r, row_col)).cloned().unwrap_or_default();
            if key.is_empty() || key.to_ascii_lowercase().contains("subtotal") || key.to_ascii_lowercase().contains("total") {
                continue;
            }
            let entry = groups.entry(key).or_insert_with(|| vec![Vec::new(); val_cols.len()]);
            for (i, (_, vc)) in val_cols.iter().enumerate() {
                if let Some(CellValue::Number(n)) = src_cache.get(&(r, *vc)) {
                    if n.is_finite() {
                        entry[i].push(*n);
                    }
                }
            }
        }

        let agg = |vals: &[f64], mode: &str| -> f64 {
            if vals.is_empty() {
                return 0.0;
            }
            match mode {
                "average" | "avg" => vals.iter().sum::<f64>() / vals.len() as f64,
                "count" => vals.len() as f64,
                "min" => vals.iter().copied().fold(f64::INFINITY, f64::min),
                "max" => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                _ => vals.iter().sum::<f64>(),
            }
        };

        let mut pv = SheetExtra::default();
        pv.col_widths.insert(0, 140);
        pv.raw_cells.insert((0, 0), "Row Labels".to_owned());
        let mut hm = CellMeta::default();
        hm.bold = true;
        hm.bg_color = "#EEF2F6".to_owned();
        hm.border = "bottom".to_owned();
        pv.meta.insert((0, 0), hm);

        let agg_lbl = match self.pivot.aggregation.as_str() {
            "average" | "avg" => "Average",
            "count" => "Count",
            "min" => "Min",
            "max" => "Max",
            _ => "Sum",
        };

        for (i, (vname, _)) in val_cols.iter().enumerate() {
            let c = (i + 1) as u32;
            pv.col_widths.insert(c, 130);
            pv.raw_cells.insert((0, c), format!("{} of {}", agg_lbl, vname));
            let mut m = CellMeta::default();
            m.bold = true;
            m.h_align = "right".to_owned();
            m.bg_color = "#EEF2F6".to_owned();
            m.border = "bottom".to_owned();
            pv.meta.insert((0, c), m);
        }
        let att_col = (val_cols.len() + 1) as u32;
        if val_cols.len() >= 2 {
            pv.col_widths.insert(att_col, 118);
            pv.raw_cells.insert((0, att_col), "Attainment".to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            m.h_align = "right".to_owned();
            m.bg_color = "#EEF2F6".to_owned();
            m.border = "bottom".to_owned();
            pv.meta.insert((0, att_col), m);
        }

        let mut totals = vec![0.0f64; val_cols.len()];
        let mut r = 1u32;
        for (gname, col_vals) in &groups {
            pv.raw_cells.insert((r, 0), gname.clone());
            for (i, vs) in col_vals.iter().enumerate() {
                let v = agg(vs, &self.pivot.aggregation);
                totals[i] += v;
                pv.raw_cells.insert((r, (i + 1) as u32), format!("{}", v));
                let mut m = CellMeta::default();
                m.num_fmt = if self.pivot.aggregation == "count" { "integer".to_owned() } else { "currency".to_owned() };
                m.h_align = "right".to_owned();
                pv.meta.insert((r, (i + 1) as u32), m);
            }
            if val_cols.len() >= 2 {
                pv.raw_cells.insert((r, att_col), format!("=B{}/C{}", r + 1, r + 1));
                let mut m = CellMeta::default();
                m.num_fmt = "percent".to_owned();
                m.h_align = "right".to_owned();
                pv.meta.insert((r, att_col), m);
            }
            r += 1;
        }
        // Grand Total
        pv.raw_cells.insert((r, 0), "Grand Total".to_owned());
        let mut gm = CellMeta::default();
        gm.bold = true;
        gm.bg_color = "#F3F4F6".to_owned();
        gm.border = "top_bottom".to_owned();
        pv.meta.insert((r, 0), gm);
        for (i, tot) in totals.iter().enumerate() {
            pv.raw_cells.insert((r, (i + 1) as u32), format!("=SUM({}:{})", addr_a1(1, (i + 1) as u32), addr_a1(r - 1, (i + 1) as u32)));
            let mut m = CellMeta::default();
            m.bold = true;
            m.bg_color = "#F3F4F6".to_owned();
            m.border = "top_bottom".to_owned();
            m.num_fmt = if self.pivot.aggregation == "count" { "integer".to_owned() } else { "currency".to_owned() };
            m.h_align = "right".to_owned();
            pv.meta.insert((r, (i + 1) as u32), m);
            let _ = tot;
        }
        if val_cols.len() >= 2 {
            pv.raw_cells.insert((r, att_col), format!("=B{}/C{}", r + 1, r + 1));
            let mut m = CellMeta::default();
            m.bold = true;
            m.bg_color = "#F3F4F6".to_owned();
            m.border = "top_bottom".to_owned();
            m.num_fmt = "percent".to_owned();
            m.h_align = "right".to_owned();
            pv.meta.insert((r, att_col), m);
            pv.cond_rules.push(CondRuleDto {
                id: 90,
                range: format!("{}:{}", addr_a1(1, att_col), addr_a1(r, att_col)),
                preset: "data_bar_blue".to_owned(),
                threshold: "0".to_owned(),
            });
        }

        self.pivot.row_count = groups.len();
        self.pivot.total_primary = totals.first().copied().unwrap_or(0.0);
        self.pivot.attainment_pct = if totals.len() >= 2 && totals[1].abs() > 1e-9 {
            let n0 = self.pivot.value_fields.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let n1 = self.pivot.value_fields.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let is_plan_pair = (n0.contains("actual") && (n1.contains("plan") || n1.contains("budget") || n1.contains("target")))
                || (n1.contains("actual") && (n0.contains("plan") || n0.contains("budget") || n0.contains("target")));
            if is_plan_pair {
                Some((totals[0] / totals[1]) * 100.0)
            } else {
                None
            }
        } else {
            None
        };

        let pv_name = "Pivot Summary".to_owned();
        if !self.sheets_order.contains(&pv_name) {
            self.sheets_order.insert(0, pv_name.clone());
        }
        self.extras.insert(pv_name.clone(), pv);
        self.active_sheet = pv_name;
        self.active_row = 1;
        self.active_col = 1;
        self.sel_r0 = 1;
        self.sel_c0 = 1;
        self.sel_r1 = 1;
        self.sel_c1 = 1;
        self.dirty = true;
        self.recalc_all();
    }

    pub fn search_cells(&self, query: &str, case_sensitive: bool) -> Vec<FindMatchDto> {
        let q = if case_sensitive { query.to_owned() } else { query.to_lowercase() };
        if q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for s_name in &self.sheets_order {
            if let Some(ex) = self.extras.get(s_name) {
                for (&rc, raw) in &ex.raw_cells {
                    let (disp, _, _, _) = self.format_display(s_name, rc);
                    let hit = if case_sensitive {
                        raw.contains(&q) || disp.contains(&q)
                    } else {
                        raw.to_lowercase().contains(&q) || disp.to_lowercase().contains(&q)
                    };
                    if hit {
                        out.push(FindMatchDto {
                            sheet: s_name.clone(),
                            addr: addr_a1(rc.0, rc.1),
                            raw: raw.clone(),
                            display: disp,
                        });
                    }
                }
            }
        }
        out
    }

    pub fn replace_cells(&mut self, find: &str, replace: &str, all: bool, case_sensitive: bool) -> usize {
        if find.is_empty() {
            return 0;
        }
        self.push_undo();
        let mut count = 0usize;
        let matches = self.search_cells(find, case_sensitive);
        for m in matches {
            if !all && count >= 1 {
                break;
            }
            if let Some((r, c)) = parse_a1(&m.addr) {
                if let Some(ex) = self.extras.get_mut(&m.sheet) {
                    if let Some(raw) = ex.raw_cells.get_mut(&(r, c)) {
                        let next = if case_sensitive {
                            raw.replace(find, replace)
                        } else {
                            let lo = raw.to_lowercase();
                            let flo = find.to_lowercase();
                            let mut res = String::new();
                            let mut i = 0;
                            while let Some(pos) = lo[i..].find(&flo) {
                                res.push_str(&raw[i..i + pos]);
                                res.push_str(replace);
                                i += pos + flo.len();
                            }
                            res.push_str(&raw[i..]);
                            res
                        };
                        if next != *raw {
                            *raw = next;
                            count += 1;
                        }
                    }
                }
            }
        }
        if count > 0 {
            self.dirty = true;
            self.recalc_all();
        }
        count
    }

    fn create_from_template(&mut self, cmd: &str) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.file_path = None;
        self.dirty = false;
        self.pr_branch = None;
        self.named_ranges.clear();
        self.pivot.open = false;
        self.trace_precedents.clear();
        self.trace_dependents.clear();
        self.trace_mode = "none".to_owned();
        self.extras.clear();
        self.calc_cache.clear();
        match cmd {
            "file.new_budget" => {
                *self = Self::new_demo();
                self.file_name = "Monthly_Budget.xlsx".to_owned();
            }
            "file.new_tracker" => {
                self.file_name = "Task_Tracker.xlsx".to_owned();
                self.sheets_order = vec!["Tasks".to_owned()];
                self.active_sheet = "Tasks".to_owned();
                let mut ex = SheetExtra::default();
                for (c, h) in ["Task", "Owner", "Status", "Done", "Hours"].iter().enumerate() {
                    ex.raw_cells.insert((0, c as u32), (*h).to_owned());
                    ex.meta.entry((0, c as u32)).or_default().bold = true;
                }
                let items = [("Q4 audit", "Alex", "In Progress", false, 8.0), ("Board slides", "Maya", "Done", true, 5.0), ("SQL sync", "Leo", "Open", false, 12.0)];
                for (i, (t, o, s, d, h)) in items.iter().enumerate() {
                    let r = (i + 1) as u32;
                    ex.raw_cells.insert((r, 0), (*t).to_owned());
                    ex.raw_cells.insert((r, 1), (*o).to_owned());
                    ex.raw_cells.insert((r, 2), (*s).to_owned());
                    ex.raw_cells.insert((r, 3), if *d { "TRUE" } else { "FALSE" }.to_owned());
                    ex.meta.entry((r, 3)).or_default().checkbox = Some(*d);
                    ex.raw_cells.insert((r, 4), format!("{}", h));
                }
                ex.raw_cells.insert((4, 0), "Total Hours".to_owned());
                ex.raw_cells.insert((4, 4), "=SUM(E2:E4)".to_owned());
                self.extras.insert("Tasks".to_owned(), ex);
                self.recalc_all();
            }
            "file.new_schedule" => {
                self.file_name = "Project_Schedule.xlsx".to_owned();
                self.sheets_order = vec!["Schedule".to_owned()];
                self.active_sheet = "Schedule".to_owned();
                let mut ex = SheetExtra::default();
                for (c, h) in ["Phase", "Start Day", "Duration", "End Day"].iter().enumerate() {
                    ex.raw_cells.insert((0, c as u32), (*h).to_owned());
                    ex.meta.entry((0, c as u32)).or_default().bold = true;
                }
                ex.raw_cells.insert((1, 0), "Discovery".to_owned());
                ex.raw_cells.insert((1, 1), "1".to_owned());
                ex.raw_cells.insert((1, 2), "5".to_owned());
                ex.raw_cells.insert((1, 3), "=B2+C2".to_owned());
                ex.raw_cells.insert((2, 0), "Build".to_owned());
                ex.raw_cells.insert((2, 1), "=D2".to_owned());
                ex.raw_cells.insert((2, 2), "14".to_owned());
                ex.raw_cells.insert((2, 3), "=B3+C3".to_owned());
                ex.raw_cells.insert((3, 0), "Launch".to_owned());
                ex.raw_cells.insert((3, 1), "=D3".to_owned());
                ex.raw_cells.insert((3, 2), "3".to_owned());
                ex.raw_cells.insert((3, 3), "=B4+C4".to_owned());
                self.extras.insert("Schedule".to_owned(), ex);
                self.recalc_all();
            }
            _ => {
                self.file_name = "Book1.xlsx".to_owned();
                self.sheets_order = vec!["Sheet1".to_owned()];
                self.active_sheet = "Sheet1".to_owned();
                self.extras.insert("Sheet1".to_owned(), SheetExtra::default());
                self.calc_cache.insert("Sheet1".to_owned(), BTreeMap::new());
            }
        }
        self.sync_pivot_to_active_sheet();
    }

    pub fn save_path(&mut self, path: &str) -> Result<(), String> {
        let lower = path.to_ascii_lowercase();
        let file_name = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("ClearGrid.xlsx")
            .to_owned();

        if lower.ends_with(".csv") || lower.ends_with(".tsv") {
            let sep = if lower.ends_with(".tsv") { '\t' } else { ',' };
            let ex = self.active_extra();
            let mut max_r = 0u32;
            let mut max_c = 0u32;
            for &(r, c) in ex.raw_cells.keys() {
                max_r = max_r.max(r);
                max_c = max_c.max(c);
            }
            let mut lines = Vec::new();
            for r in 0..=max_r {
                let mut row_s = Vec::new();
                for c in 0..=max_c {
                    let (disp, _, _, _) = self.format_display(&self.active_sheet, (r, c));
                    row_s.push(csv_escape(&disp, sep));
                }
                lines.push(row_s.join(&sep.to_string()));
            }
            std::fs::write(path, lines.join("\n")).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".cgrid") {
            let pkg = self.to_workbook_package();
            let text = export_cgrid(&pkg);
            std::fs::write(path, text).map_err(|e| e.to_string())?;
        } else {
            let pkg = self.to_workbook_package();
            let bytes = write_package(&pkg).map_err(|e| format!("{:?}", e))?;
            std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        }

        self.file_path = Some(path.to_owned());
        self.file_name = file_name.clone();
        self.dirty = false;
        self.push_recent(&file_name, path);
        Ok(())
    }

    pub fn open_path(&mut self, path: &str) -> Result<(), String> {
        let lower = path.to_ascii_lowercase();
        let file_name = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workbook.xlsx")
            .to_owned();

        if lower.ends_with(".csv") || lower.ends_with(".tsv") {
            self.create_from_template("file.new_blank");
            self.import_csv_into_sheet(path)?;
        } else if lower.ends_with(".cgrid") {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let pkg = import_cgrid(&text).map_err(|e| format!("{:?}", e))?;
            self.from_workbook_package(&pkg);
        } else {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let pkg = read_package(&bytes, &ZipLimits::default()).map_err(|e| format!("{:?}", e))?;
            self.from_workbook_package(&pkg);
        }

        self.file_path = Some(path.to_owned());
        self.file_name = file_name.clone();
        self.dirty = false;
        self.recalc_all();
        self.push_recent(&file_name, path);
        Ok(())
    }

    fn import_csv_into_sheet(&mut self, path: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let sep = if path.to_ascii_lowercase().ends_with(".tsv") { '\t' } else { ',' };
        let rows = parse_delimited(&text, sep);
        self.push_undo();
        let ex = self.active_extra_mut();
        for (r, row) in rows.into_iter().enumerate() {
            for (c, val) in row.into_iter().enumerate() {
                if !val.is_empty() {
                    ex.raw_cells.insert((r as u32, c as u32), val);
                }
            }
        }
        self.dirty = true;
        self.recalc_all();
        Ok(())
    }

    fn to_workbook_package(&self) -> WorkbookPackage {
        let mut sheets = Vec::new();
        for s_name in &self.sheets_order {
            let ex = self.extras.get(s_name).cloned().unwrap_or_default();
            let cache = self.calc_cache.get(s_name);
            let mut cells = BTreeMap::new();
            for (&(r, c), raw) in &ex.raw_cells {
                let (formula, cached) = if raw.starts_with('=') {
                    let val = cache.and_then(|m| m.get(&(r, c))).cloned().unwrap_or(CellValue::Empty);
                    (Some(raw.trim_start_matches('=').to_owned()), val)
                } else {
                    (None, parse_raw_to_cell_value(raw))
                };
                if let Ok(coord) = CellCoord::new(r + 1, c + 1) {
                    cells.insert(coord, CellEntry { value: cached, formula });
                }
            }
            let comments: Vec<SheetComment> = ex
                .meta
                .iter()
                .filter_map(|(&(r, c), m)| {
                    m.comment.as_ref().map(|txt| SheetComment {
                        cell: addr_a1(r, c),
                        author: m.comment_author.clone(),
                        text: txt.clone(),
                    })
                })
                .collect();
            let cond_rules: Vec<SheetCondRule> = ex
                .cond_rules
                .iter()
                .map(|cr| SheetCondRule {
                    sqref: cr.range.clone(),
                    operator: "greaterThan".to_owned(),
                    value: cr.threshold.clone(),
                    preset: cr.preset.clone(),
                })
                .collect();
            let charts: Vec<SheetChartSpec> = ex
                .charts
                .iter()
                .map(|ch| {
                    let b = parse_range(&ch.range).unwrap_or((0, 0, 6, 2));
                    SheetChartSpec {
                        title: ch.title.clone(),
                        chart_type: match ch.chart_type.as_str() {
                            "line" => 1,
                            "pie" => 2,
                            _ => 0,
                        },
                        r0: b.0,
                        c0: b.1,
                        r1: b.2,
                        c1: b.3,
                        pos_x: ch.x,
                        pos_y: ch.y,
                        width: ch.w,
                        height: ch.h,
                    }
                })
                .collect();
            let col_widths: BTreeMap<u32, f64> = ex
                .col_widths
                .iter()
                .map(|(&c, &w)| (c + 1, w as f64 / 7.5))
                .collect();
            let mut cell_styles = BTreeMap::new();
            for (&(r, c), m) in &ex.meta {
                let nf_code = match m.num_fmt.as_str() {
                    "custom" => m.custom_fmt.clone(),
                    "currency" | "accounting" => "$#,##0.00".to_owned(),
                    "percent" => "0%".to_owned(),
                    "percent1" => "+0.0%;-0.0%;0.0%".to_owned(),
                    "percent2" => "0.00%".to_owned(),
                    "comma" => "#,##0.00".to_owned(),
                    "number0" => "#,##0".to_owned(),
                    "number2" => "0.00".to_owned(),
                    "integer" => "0".to_owned(),
                    "scientific" => "0.00E+00".to_owned(),
                    "date" => "d-mmm-yy".to_owned(),
                    "time" => "hh:mm".to_owned(),
                    _ => String::new(),
                };
                let ha = if m.h_align == "auto" { String::new() } else { m.h_align.clone() };
                let va = if m.v_align == "middle" { String::new() } else { m.v_align.clone() };
                let spec = CellStyleSpec {
                    num_fmt: nf_code,
                    font_name: if m.font_family == "Inter" { String::new() } else { m.font_family.clone() },
                    font_size: if m.font_size == 11 { 0 } else { m.font_size },
                    bold: m.bold,
                    italic: m.italic,
                    underline: m.underline,
                    strikethrough: m.strikethrough,
                    border: if m.border == "none" { String::new() } else { m.border.clone() },
                    font_color: m.fg_color.clone(),
                    fill_color: m.bg_color.clone(),
                    h_align: ha,
                    v_align: va,
                    wrap: m.wrap,
                };
                if !spec.is_default() {
                    if let Ok(coord) = CellCoord::new(r + 1, c + 1) {
                        cell_styles.insert(coord, spec);
                    }
                }
            }
            sheets.push(SheetModel {
                name: s_name.clone(),
                visibility: "visible".to_owned(),
                cells,
                cell_styles,
                merges: ex.merged.iter().map(|&(a, b, c, d)| range_a1(a, b, c, d)).collect(),
                hidden_rows: ex.hidden_rows.iter().copied().collect(),
                hidden_cols: ex.hidden_cols.iter().copied().collect(),
                col_widths,
                auto_filter: ex.filter_range.map(|(a, b, c, d)| range_a1(a, b, c, d)),
                freeze_rows: ex.freeze_rows,
                freeze_cols: ex.freeze_cols,
                comments,
                cond_rules,
                charts,
            });
        }
        WorkbookPackage {
            kind: PackageKind::Xlsx,
            date_system: DateSystem::Date1900,
            sheets,
            defined_names: Vec::new(),
            passthrough_parts: BTreeMap::new(),
        }
    }

    fn from_workbook_package(&mut self, pkg: &WorkbookPackage) {
        self.sheets_order.clear();
        self.extras.clear();
        for sh in &pkg.sheets {
            let mut ex = SheetExtra::default();
            for (coord, entry) in &sh.cells {
                let raw = if let Some(f) = &entry.formula {
                    format!("={}", f.trim_start_matches('='))
                } else {
                    cell_value_to_string(&entry.value)
                };
                if !raw.is_empty() {
                    ex.raw_cells.insert((coord.row.saturating_sub(1), coord.col.saturating_sub(1)), raw);
                }
            }
            for (coord, st) in &sh.cell_styles {
                let r = coord.row.saturating_sub(1);
                let c = coord.col.saturating_sub(1);
                let m = ex.meta.entry((r, c)).or_default();
                if !st.num_fmt.is_empty() {
                    match st.num_fmt.as_str() {
                        "$#,##0.00" => m.num_fmt = "currency".to_owned(),
                        "0%" => m.num_fmt = "percent".to_owned(),
                        "+0.0%;-0.0%;0.0%" => m.num_fmt = "percent1".to_owned(),
                        "0.00%" => m.num_fmt = "percent2".to_owned(),
                        "#,##0.00" => m.num_fmt = "comma".to_owned(),
                        "#,##0" => m.num_fmt = "number0".to_owned(),
                        "0.00" => m.num_fmt = "number2".to_owned(),
                        "0" => m.num_fmt = "integer".to_owned(),
                        "0.00E+00" => m.num_fmt = "scientific".to_owned(),
                        "d-mmm-yy" => m.num_fmt = "date".to_owned(),
                        "hh:mm" => m.num_fmt = "time".to_owned(),
                        other => {
                            m.num_fmt = "custom".to_owned();
                            m.custom_fmt = other.to_owned();
                        }
                    }
                }
                if !st.font_name.is_empty() {
                    m.font_family = st.font_name.clone();
                }
                if st.font_size > 0 {
                    m.font_size = st.font_size;
                }
                m.bold = st.bold;
                m.italic = st.italic;
                m.underline = st.underline;
                m.strikethrough = st.strikethrough;
                if !st.border.is_empty() {
                    m.border = st.border.clone();
                }
                if !st.font_color.is_empty() {
                    let fc = st.font_color.trim_start_matches('#');
                    let rgb = if fc.len() == 8 { &fc[2..] } else { fc };
                    m.fg_color = format!("#{rgb}");
                }
                if !st.fill_color.is_empty() {
                    let bg = st.fill_color.trim_start_matches('#');
                    let rgb = if bg.len() == 8 { &bg[2..] } else { bg };
                    m.bg_color = format!("#{rgb}");
                }
                if !st.h_align.is_empty() {
                    m.h_align = st.h_align.clone();
                }
                if !st.v_align.is_empty() {
                    m.v_align = st.v_align.clone();
                }
                m.wrap = st.wrap;
            }
            for cm in &sh.comments {
                if let Some((r, c)) = parse_a1(&cm.cell) {
                    let m = ex.meta.entry((r, c)).or_default();
                    m.comment = Some(cm.text.clone());
                    m.comment_author = cm.author.clone();
                }
            }
            for (i, cr) in sh.cond_rules.iter().enumerate() {
                ex.cond_rules.push(CondRuleDto {
                    id: (i + 1) as u32,
                    range: cr.sqref.clone(),
                    preset: cr.preset.clone(),
                    threshold: cr.value.clone(),
                });
            }
            for (i, ch) in sh.charts.iter().enumerate() {
                let ctype = match ch.chart_type {
                    1 => "line",
                    2 => "pie",
                    _ => "bar",
                };
                ex.charts.push(ChartSpecInternal {
                    id: (i + 1) as u32,
                    title: ch.title.clone(),
                    subtitle: sh.name.clone(),
                    chart_type: ctype.to_owned(),
                    range: range_a1(ch.r0, ch.c0, ch.r1, ch.c1),
                    x: ch.pos_x,
                    y: ch.pos_y,
                    w: ch.width.max(260.0),
                    h: ch.height.max(160.0),
                });
            }
            for (&c1, &w) in &sh.col_widths {
                let c0 = c1.saturating_sub(1);
                ex.col_widths.insert(c0, (w * 7.5).round().clamp(40.0, 480.0) as u32);
            }
            ex.filter_range = sh.auto_filter.as_deref().and_then(parse_range);
            ex.freeze_rows = sh.freeze_rows;
            ex.freeze_cols = sh.freeze_cols;
            self.sheets_order.push(sh.name.clone());
            self.extras.insert(sh.name.clone(), ex);
        }
        if self.sheets_order.is_empty() {
            self.sheets_order.push("Sheet1".to_owned());
            self.extras.insert("Sheet1".to_owned(), SheetExtra::default());
        }
        self.active_sheet = self.sheets_order[0].clone();
        self.sync_pivot_to_active_sheet();
    }

    fn push_recent(&mut self, name: &str, path: &str) {
        let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("xlsx").to_ascii_lowercase();
        let folder = Path::new(path).parent().and_then(|p| p.to_str()).unwrap_or("Local").to_owned();
        self.recent_files.retain(|r| r.path != path);
        self.recent_files.insert(
            0,
            RecentFileDto {
                name: name.to_owned(),
                path: path.to_owned(),
                folder,
                ext,
                modified: "Just now".to_owned(),
                pinned: false,
            },
        );
        self.recent_files.truncate(12);
        self.persist_recent_files();
    }

    fn detect_cycle_from(&self, sheet: &str, start: (u32, u32)) -> bool {
        let Some(ex) = self.extras.get(sheet) else {
            return false;
        };
        let mut stack: Vec<((u32, u32), Vec<(u32, u32)>)> = vec![(start, vec![start])];
        let mut visited: BTreeSet<(u32, u32)> = BTreeSet::new();
        while let Some((cur, path)) = stack.pop() {
            if let Some(raw) = ex.raw_cells.get(&cur) {
                if raw.starts_with('=') {
                    for dep in extract_cell_refs(raw) {
                        if path.contains(&dep) {
                            return true;
                        }
                        if visited.insert(dep) {
                            let mut next_path = path.clone();
                            next_path.push(dep);
                            stack.push((dep, next_path));
                        }
                    }
                }
            }
        }
        false
    }

    pub fn sync_pivot_to_active_sheet(&mut self) {
        if self.active_sheet == "Pivot Summary" {
            return;
        }
        let (r0, c0, r1, c1) = self.detect_table_bounds();
        let ex = self.active_extra();
        let cache = self.calc_cache.get(&self.active_sheet);
        let mut fields = Vec::new();
        let mut numeric_fields = Vec::new();
        for c in c0..=c1 {
            if let Some(h) = ex.raw_cells.get(&(r0, c)) {
                let h = h.trim();
                if !h.is_empty() {
                    fields.push(h.to_owned());
                    let is_num = ((r0 + 1)..=r1).any(|r| {
                        matches!(cache.and_then(|m| m.get(&(r, c))), Some(CellValue::Number(n)) if n.is_finite())
                    });
                    if is_num {
                        numeric_fields.push((h.to_owned(), c));
                    }
                }
            }
        }
        let row_field = fields.first().cloned().unwrap_or_default();
        let value_fields: Vec<String> = numeric_fields.iter().take(2).map(|(n, _)| n.clone()).collect();
        let mut totals = vec![0.0f64; value_fields.len()];
        let mut row_count = 0usize;
        let is_empty = ex.raw_cells.is_empty();
        if !is_empty && r1 > r0 {
            for r in (r0 + 1)..=r1 {
                let key = ex.raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                let low = key.to_ascii_lowercase();
                if key.trim().is_empty() || low.contains("subtotal") || low.contains("total") {
                    continue;
                }
                row_count += 1;
                for (i, (_, vc)) in numeric_fields.iter().take(2).enumerate() {
                    if let Some(CellValue::Number(n)) = cache.and_then(|m| m.get(&(r, *vc))) {
                        if n.is_finite() {
                            totals[i] += *n;
                        }
                    }
                }
            }
        }
        let src_range = if is_empty { "A1:A1".to_owned() } else { range_a1(r0, c0, r1, c1) };
        self.pivot.source_sheet = self.active_sheet.clone();
        self.pivot.source_range = src_range;
        self.pivot.fields = fields;
        self.pivot.row_field = row_field;
        self.pivot.value_fields = value_fields;
        self.pivot.total_primary = totals.first().copied().unwrap_or(0.0);
        self.pivot.attainment_pct = if totals.len() >= 2 && totals[1].abs() > 1e-9 {
            let n0 = self.pivot.value_fields.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let n1 = self.pivot.value_fields.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let is_plan_pair = (n0.contains("actual") && (n1.contains("plan") || n1.contains("budget") || n1.contains("target")))
                || (n1.contains("actual") && (n0.contains("plan") || n0.contains("budget") || n0.contains("target")));
            if is_plan_pair {
                Some((totals[0] / totals[1]) * 100.0)
            } else {
                None
            }
        } else {
            None
        };
        self.pivot.row_count = row_count;
    }

    #[cfg(not(test))]
    fn config_dir() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("HOME"))
            .map(std::path::PathBuf::from)?;
        Some(base.join("ClearGrid"))
    }

    #[cfg(not(test))]
    fn settings_file_path() -> Option<std::path::PathBuf> {
        Some(Self::config_dir()?.join("studio_settings.kv"))
    }

    #[cfg(not(test))]
    fn recent_file_path() -> Option<std::path::PathBuf> {
        Some(Self::config_dir()?.join("studio_recent.tsv"))
    }

    fn load_persisted_settings(&mut self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::settings_file_path() else { return };
            let Ok(raw) = std::fs::read_to_string(p) else { return };
            let app = settings_engine::AppSettings::from_kv(&raw);
            if supported_locales().contains(&app.locale.as_str()) {
                self.settings.language = app.locale;
            }
            self.settings.theme = app.theme.as_str().to_owned();
            self.settings.default_font = app.default_font;
            self.settings.default_font_size = u16::from(app.default_font_size);
            self.settings.sheets_in_new = u32::from(app.default_sheet_count);
            self.settings.autosave = app.autosave_enabled;
            self.settings.autosave_interval = app.autosave_interval_secs;
        }
    }

    fn persist_settings(&self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::settings_file_path() else { return };
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let app = settings_engine::AppSettings {
                locale: self.settings.language.clone(),
                theme: ThemeMode::parse(&self.settings.theme),
                default_font: self.settings.default_font.clone(),
                default_font_size: settings_engine::clamp_font_size(u32::from(self.settings.default_font_size)),
                default_sheet_count: settings_engine::clamp_sheet_count(self.settings.sheets_in_new),
                autosave_enabled: self.settings.autosave,
                autosave_interval_secs: settings_engine::clamp_autosave_secs(self.settings.autosave_interval),
            };
            let _ = std::fs::write(p, app.to_kv());
        }
    }

    fn load_recent_files() -> Vec<RecentFileDto> {
        #[cfg(test)]
        {
            return Vec::new();
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::recent_file_path() else { return Vec::new() };
            let Ok(raw) = std::fs::read_to_string(p) else { return Vec::new() };
            raw.lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(3, '\t');
                    let pinned = parts.next()? == "1";
                    let name = parts.next()?.to_owned();
                    let path = parts.next()?.to_owned();
                    if path.is_empty() || !Path::new(&path).exists() {
                        return None;
                    }
                    let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("xlsx").to_ascii_lowercase();
                    let folder = Path::new(&path).parent().and_then(|d| d.to_str()).unwrap_or("Local").to_owned();
                    Some(RecentFileDto {
                        name,
                        path,
                        folder,
                        ext,
                        modified: "Local".to_owned(),
                        pinned,
                    })
                })
                .collect()
        }
    }

    fn rewrite_formulas_structural(&mut self, target_sheet: &str, is_row: bool, at: u32, delta: i64) {
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let is_same_sheet = sh.eq_ignore_ascii_case(target_sheet);
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_formula_refs(&raw, target_sheet, is_same_sheet, is_row, at, delta);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
    }

    fn rewrite_formulas_structural(&mut self, target_sheet: &str, is_row: bool, at: u32, delta: i64) {
        let sheets: Vec<String> = self.sheets_order.clone();
        for sh in sheets {
            let is_same_sheet = sh.eq_ignore_ascii_case(target_sheet);
            let Some(ex) = self.extras.get_mut(&sh) else { continue };
            let keys: Vec<(u32, u32)> = ex
                .raw_cells
                .iter()
                .filter(|(_, v)| v.starts_with('='))
                .map(|(&k, _)| k)
                .collect();
            for k in keys {
                if let Some(raw) = ex.raw_cells.get(&k).cloned() {
                    let updated = rewrite_formula_refs(&raw, target_sheet, is_same_sheet, is_row, at, delta);
                    if updated != raw {
                        ex.raw_cells.insert(k, updated);
                    }
                }
            }
        }
    }

    fn persist_recent_files(&self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::recent_file_path() else { return };
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let body: String = self
                .recent_files
                .iter()
                .map(|r| format!("{}\t{}\t{}\n", if r.pinned { "1" } else { "0" }, r.name.replace('\t', " "), r.path.replace('\t', " ")))
                .collect();
            let _ = std::fs::write(p, body);
        }
    }
}

fn rewrite_formula_refs(formula: &str, target_sheet: &str, is_same_sheet: bool, is_row: bool, at: u32, delta: i64) -> String {
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            out.push(b as char);
            i += 1;
            continue;
        }

        // Check for optional sheet prefix: Name! or 'Name'!
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty() && cand.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.');
            let valid_quoted = cand.len() >= 2 && cand.starts_with('\'') && cand.ends_with('\'');
            if valid_unquoted || valid_quoted {
                let clean = cand.trim_matches('\'');
                apply_here = clean.eq_ignore_ascii_case(target_sheet);
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
            }
        }

        // Try parsing a cell reference or range at ref_start
        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            // Make sure it's not part of a longer identifier before it (unless preceded by !)
            let prev_ok = if prefix_len > 0 {
                true
            } else if i == 0 {
                true
            } else {
                let pb = bytes[i - 1];
                !pb.is_ascii_alphanumeric() && pb != b'_'
            };
            if prev_ok && apply_here {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':') {
                    if let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..]) {
                        let end_pos = after1 + 1 + len2;
                        let next_ok = bytes.get(end_pos).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_');
                        if next_ok {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
                            let (nr1, nc1, nr2, nc2) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta);
                            out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                    }
                } else {
                    let next_ok = bytes.get(after1).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_' && *c != b'(');
                    if next_ok {
                        if prefix_len > 0 {
                            out.push_str(&formula[i..ref_start]);
                        }
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            out.push_str(&fmt_ref(nr, nc, ar1, ac1));
                        } else {
                            out.push_str("#REF!");
                        }
                        i = after1;
                        continue;
                    }
                }
            }
        }

        out.push(b as char);
        i += 1;
    }
    out
}

fn parse_single_ref(s: &str) -> Option<(u32, u32, bool, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let abs_col = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    let abs_row = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    let col_str = &s[col_start..col_start + (i - col_start).min(if abs_row { row_start - 1 - col_start } else { row_start - col_start })];
    let mut col_idx: u32 = 0;
    for ch in col_str.bytes() {
        col_idx = col_idx * 26 + u32::from(ch.to_ascii_uppercase() - b'A' + 1);
    }
    let row_num: u32 = s[row_start..i].parse().ok()?;
    if row_num == 0 || col_idx == 0 {
        return None;
    }
    Some((row_num - 1, col_idx - 1, abs_row, abs_col, i))
}

fn shift_single_coord(r: u32, c: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32)> {
    if is_row {
        if delta > 0 && r >= at {
            Some((r + delta as u32, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        Some((r, c + delta as u32))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> (u32, u32, u32, u32) {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (nlo, c1, nhi, c2)
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (r1, nlo, r2, nhi)
    }
}

fn fmt_ref(r: u32, c: u32, abs_row: bool, abs_col: bool) -> String {
    let mut s = String::new();
    if abs_col {
        s.push('$');
    }
    s.push_str(&col_to_letters(c));
    if abs_row {
        s.push('$');
    }
    s.push_str(&(r + 1).to_string());
    s
}

fn rewrite_formula_refs(formula: &str, target_sheet: &str, is_same_sheet: bool, is_row: bool, at: u32, delta: i64) -> String {
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            out.push(b as char);
            i += 1;
            continue;
        }

        // Check for optional sheet prefix: Name! or 'Name'!
        let mut ref_start = i;
        let mut apply_here = is_same_sheet;
        let mut prefix_len = 0usize;
        if let Some(excl) = formula[i..].find('!') {
            let cand = &formula[i..i + excl];
            let valid_unquoted = !cand.is_empty() && cand.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.');
            let valid_quoted = cand.len() >= 2 && cand.starts_with('\'') && cand.ends_with('\'');
            if valid_unquoted || valid_quoted {
                let clean = cand.trim_matches('\'');
                apply_here = clean.eq_ignore_ascii_case(target_sheet);
                prefix_len = excl + 1;
                ref_start = i + prefix_len;
            }
        }

        // Try parsing a cell reference or range at ref_start
        if let Some((r1, c1, ar1, ac1, len1)) = parse_single_ref(&formula[ref_start..]) {
            // Make sure it's not part of a longer identifier before it (unless preceded by !)
            let prev_ok = if prefix_len > 0 {
                true
            } else if i == 0 {
                true
            } else {
                let pb = bytes[i - 1];
                !pb.is_ascii_alphanumeric() && pb != b'_'
            };
            if prev_ok && apply_here {
                let after1 = ref_start + len1;
                if bytes.get(after1) == Some(&b':') {
                    if let Some((r2, c2, ar2, ac2, len2)) = parse_single_ref(&formula[after1 + 1..]) {
                        let end_pos = after1 + 1 + len2;
                        let next_ok = bytes.get(end_pos).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_');
                        if next_ok {
                            if prefix_len > 0 {
                                out.push_str(&formula[i..ref_start]);
                            }
                            let (nr1, nc1, nr2, nc2) = shift_range_bounds(r1, c1, r2, c2, is_row, at, delta);
                            out.push_str(&fmt_ref(nr1, nc1, ar1, ac1));
                            out.push(':');
                            out.push_str(&fmt_ref(nr2, nc2, ar2, ac2));
                            i = end_pos;
                            continue;
                        }
                    }
                } else {
                    let next_ok = bytes.get(after1).map_or(true, |c| !c.is_ascii_alphanumeric() && *c != b'_' && *c != b'(');
                    if next_ok {
                        if prefix_len > 0 {
                            out.push_str(&formula[i..ref_start]);
                        }
                        if let Some((nr, nc)) = shift_single_coord(r1, c1, is_row, at, delta) {
                            out.push_str(&fmt_ref(nr, nc, ar1, ac1));
                        } else {
                            out.push_str("#REF!");
                        }
                        i = after1;
                        continue;
                    }
                }
            }
        }

        out.push(b as char);
        i += 1;
    }
    out
}

fn parse_single_ref(s: &str) -> Option<(u32, u32, bool, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let abs_col = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return None;
    }
    let abs_row = if bytes.get(i) == Some(&b'$') { i += 1; true } else { false };
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start {
        return None;
    }
    let col_str = &s[col_start..col_start + (i - col_start).min(if abs_row { row_start - 1 - col_start } else { row_start - col_start })];
    let mut col_idx: u32 = 0;
    for ch in col_str.bytes() {
        col_idx = col_idx * 26 + u32::from(ch.to_ascii_uppercase() - b'A' + 1);
    }
    let row_num: u32 = s[row_start..i].parse().ok()?;
    if row_num == 0 || col_idx == 0 {
        return None;
    }
    Some((row_num - 1, col_idx - 1, abs_row, abs_col, i))
}

fn shift_single_coord(r: u32, c: u32, is_row: bool, at: u32, delta: i64) -> Option<(u32, u32)> {
    if is_row {
        if delta > 0 && r >= at {
            Some((r + delta as u32, c))
        } else if delta < 0 && r == at {
            None
        } else if delta < 0 && r > at {
            Some((r.saturating_sub((-delta) as u32), c))
        } else {
            Some((r, c))
        }
    } else if delta > 0 && c >= at {
        Some((r, c + delta as u32))
    } else if delta < 0 && c == at {
        None
    } else if delta < 0 && c > at {
        Some((r, c.saturating_sub((-delta) as u32)))
    } else {
        Some((r, c))
    }
}

fn shift_range_bounds(r1: u32, c1: u32, r2: u32, c2: u32, is_row: bool, at: u32, delta: i64) -> (u32, u32, u32, u32) {
    if is_row {
        let lo = r1.min(r2);
        let hi = r1.max(r2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (nlo, c1, nhi, c2)
    } else {
        let lo = c1.min(c2);
        let hi = c1.max(c2);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            if at <= lo { (lo + d, hi + d) }
            else if at <= hi { (lo, hi + d) }
            else { (lo, hi) }
        } else {
            let d = (-delta) as u32;
            if at < lo { (lo.saturating_sub(d), hi.saturating_sub(d)) }
            else if at <= hi { (lo, hi.saturating_sub(d).max(lo)) }
            else { (lo, hi) }
        };
        (r1, nlo, r2, nhi)
    }
}

fn fmt_ref(r: u32, c: u32, abs_row: bool, abs_col: bool) -> String {
    let mut s = String::new();
    if abs_col {
        s.push('$');
    }
    s.push_str(&col_to_letters(c));
    if abs_row {
        s.push('$');
    }
    s.push_str(&(r + 1).to_string());
    s
}
