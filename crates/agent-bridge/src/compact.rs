#![forbid(unsafe_code)]

//! Low-token MCP tools for AI agents:
//! - `get_outline`: schema-first workbook overview without dumping cell contents
//! - `read_range_compact`: compact TSV range reader with lossless R1C1 formula compression
//! - `patch_cells`: delta-only atomic edits with `dry_run` preview, dependent recalc, and new Risk X-Ray diff

use std::collections::{BTreeMap, BTreeSet};

use auditing_views::{
    audit_workbook_risk_with_errors, RiskBaseline, RiskFinding, RiskSheetInput,
};
use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{
    col_index_to_label, format_sheet_name, parse_a1_ref, parse_error_code, resolve_r1c1_ref,
    round_to_15_sig_digits, unescape_sheet_name, CellCoord, CellError, CellRange1, CellValue,
    NamedRange, TableDef,
};
use functions_core::CoreFunctions;

use crate::{BridgeError, BridgeSession, EditDelta};

pub const DEFAULT_SHEET_NAME: &str = "Sheet1";

/// Structured table metadata attached to a [`BridgeSession`] (sheet-name keyed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableMeta {
    pub name: String,
    pub sheet: String,
    pub range: String,
    pub columns: Vec<String>,
    pub header_row_count: u32,
    pub totals_row_count: u32,
}

/// Workbook- or sheet-scoped defined name metadata attached to a [`BridgeSession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRangeMeta {
    pub name: String,
    pub scope_sheet: Option<String>,
    pub refers_to: String,
}

/// Per-sheet summary inside [`WorkbookOutline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetOutline {
    pub name: String,
    pub hidden: bool,
    pub bounds: Option<String>,
    pub rows: u32,
    pub cols: u32,
    pub non_empty_cells: usize,
    pub formula_count: usize,
    pub error_count: usize,
    pub header_preview: Vec<String>,
}

/// Schema-first workbook overview returned by `get_outline`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbookOutline {
    pub sheets: Vec<SheetOutline>,
    pub tables: Vec<TableMeta>,
    pub named_ranges: Vec<NamedRangeMeta>,
    pub total_cells: usize,
    pub total_formulas: usize,
    pub total_errors: usize,
    pub risk_score: u8,
}

impl WorkbookOutline {
    pub fn to_json(&self) -> String {
        let sheets = self
            .sheets
            .iter()
            .map(|s| {
                let bounds = opt_json_str(s.bounds.as_deref());
                let headers = s
                    .header_preview
                    .iter()
                    .map(|h| format!("\"{}\"", json_escape(h)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{\"n\":\"{}\",\"hid\":{},\"b\":{bounds},\"r\":{},\"c\":{},\"cells\":{},\"f\":{},\"err\":{},\"hdr\":[{headers}]}}",
                    json_escape(&s.name),
                    s.hidden,
                    s.rows,
                    s.cols,
                    s.non_empty_cells,
                    s.formula_count,
                    s.error_count
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let tables = self
            .tables
            .iter()
            .map(|t| {
                let cols = t
                    .columns
                    .iter()
                    .map(|c| format!("\"{}\"", json_escape(c)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{\"n\":\"{}\",\"s\":\"{}\",\"rng\":\"{}\",\"hdr_rows\":{},\"tot_rows\":{},\"cols\":[{cols}]}}",
                    json_escape(&t.name),
                    json_escape(&t.sheet),
                    json_escape(&t.range),
                    t.header_row_count,
                    t.totals_row_count
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let names = self
            .named_ranges
            .iter()
            .map(|n| {
                let scope = opt_json_str(n.scope_sheet.as_deref());
                format!(
                    "{{\"n\":\"{}\",\"scope\":{scope},\"ref\":\"{}\"}}",
                    json_escape(&n.name),
                    json_escape(&n.refers_to)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"sheets\":[{sheets}],\"tables\":[{tables}],\"names\":[{names}],\"cells\":{},\"formulas\":{},\"errors\":{},\"risk\":{}}}",
            self.total_cells, self.total_formulas, self.total_errors, self.risk_score
        )
    }
}

/// Rectangular block of repeated formulas sharing an identical R1C1 pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R1C1Block {
    pub range: String,
    pub r1c1: String,
}

/// Compact TSV range output returned by `read_range_compact`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactRange {
    pub sheet: String,
    pub range: String,
    pub rows: u32,
    pub cols: u32,
    pub compressed: bool,
    pub r1c1_blocks: Vec<R1C1Block>,
    pub tsv: String,
}

impl CompactRange {
    /// Minimal-key JSON serialization.
    /// When `compressed` is true, cells covered by `r1c1` blocks are emitted as `^` in `tsv`
    /// (literal cell values equal to `"^"` are escaped as `\^`). If every non-empty cell in the
    /// range is covered by an `r1c1` block, `tsv` is empty (`""`).
    pub fn to_json(&self) -> String {
        let qualified = if self.range.is_empty() {
            String::new()
        } else if self.sheet == DEFAULT_SHEET_NAME {
            self.range.clone()
        } else {
            format!("{}!{}", format_sheet_name(&self.sheet), self.range)
        };
        if self.r1c1_blocks.is_empty() {
            format!(
                "{{\"rng\":\"{}\",\"tsv\":\"{}\"}}",
                json_escape(&qualified),
                json_escape(&self.tsv)
            )
        } else {
            let blocks = self
                .r1c1_blocks
                .iter()
                .map(|b| {
                    format!(
                        "[\"{}\",\"{}\"]",
                        json_escape(&b.range),
                        json_escape(&b.r1c1)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"rng\":\"{}\",\"r1c1\":[{blocks}],\"tsv\":\"{}\"}}",
                json_escape(&qualified),
                json_escape(&self.tsv)
            )
        }
    }

    /// Reconstructs all non-empty cells inside this range back into A1 notation.
    /// Proves lossless round-trip of TSV escaping and R1C1 formula compression.
    pub fn decode_to_cells(&self) -> Result<BTreeMap<String, String>, BridgeError> {
        let mut out = BTreeMap::new();
        if self.range.is_empty() {
            return Ok(out);
        }
        let parsed = parse_a1_range_strict(&self.range).ok_or(BridgeError::InvalidParams)?;
        let norm = parsed.normalized();

        // 1. Expand R1C1 blocks back into exact A1 formulas.
        for block in &self.r1c1_blocks {
            let br = parse_a1_range_strict(&block.range)
                .ok_or(BridgeError::InvalidParams)?
                .normalized();
            for r in br.start_row.get()..=br.end_row.get() {
                for c in br.start_col.get()..=br.end_col.get() {
                    let coord = CellCoord::new(r, c).map_err(|_| BridgeError::InvalidParams)?;
                    let a1 = formula_r1c1_to_a1(&block.r1c1, coord);
                    out.insert(coord.format_a1(), a1);
                }
            }
        }

        // 2. Decode TSV rows (when present).
        if !self.tsv.is_empty() {
            let lines: Vec<&str> = self.tsv.split('\n').collect();
            for (r_off, line) in lines.iter().enumerate() {
                let row = norm
                    .start_row
                    .get()
                    .checked_add(r_off as u32)
                    .ok_or(BridgeError::InvalidParams)?;
                if row > norm.end_row.get() {
                    return Err(BridgeError::InvalidParams);
                }
                let fields: Vec<&str> = line.split('\t').collect();
                for (c_off, field) in fields.iter().enumerate() {
                    let col = norm
                        .start_col
                        .get()
                        .checked_add(c_off as u32)
                        .ok_or(BridgeError::InvalidParams)?;
                    if col > norm.end_col.get() {
                        return Err(BridgeError::InvalidParams);
                    }
                    if field.is_empty() {
                        continue;
                    }
                    if self.compressed && *field == "^" {
                        continue;
                    }
                    let coord = CellCoord::new(row, col).map_err(|_| BridgeError::InvalidParams)?;
                    out.insert(coord.format_a1(), tsv_unescape(field, self.compressed));
                }
            }
        }

        Ok(out)
    }
}

/// Single delta edit passed to `patch_cells`. `value: None` clears the cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchEdit {
    pub cell_ref: String,
    pub value: Option<String>,
}

/// Raw and evaluated before/after snapshot for one edited cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchCellChange {
    pub cell_ref: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub before_eval: String,
    pub after_eval: String,
}

/// Evaluated before/after delta for a non-edited dependent formula cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependentDelta {
    pub cell_ref: String,
    pub before: String,
    pub after: String,
}

/// Delta-only response returned by `patch_cells`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchResult {
    pub dry_run: bool,
    pub applied: bool,
    pub changes: Vec<PatchCellChange>,
    pub recalculated_dependents: Vec<DependentDelta>,
    pub new_risks: Vec<RiskFinding>,
    pub risk_score_before: u8,
    pub risk_score_after: u8,
}

impl PatchResult {
    pub fn to_json(&self) -> String {
        let changes = self
            .changes
            .iter()
            .map(|c| {
                format!(
                    "{{\"r\":\"{}\",\"from\":{},\"to\":{},\"eval_from\":\"{}\",\"eval_to\":\"{}\"}}",
                    json_escape(&c.cell_ref),
                    opt_json_str(c.before.as_deref()),
                    opt_json_str(c.after.as_deref()),
                    json_escape(&c.before_eval),
                    json_escape(&c.after_eval)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let deps = self
            .recalculated_dependents
            .iter()
            .map(|d| {
                format!(
                    "{{\"r\":\"{}\",\"from\":\"{}\",\"to\":\"{}\"}}",
                    json_escape(&d.cell_ref),
                    json_escape(&d.before),
                    json_escape(&d.after)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let risks = self
            .new_risks
            .iter()
            .map(|f| {
                format!(
                    "{{\"sev\":\"{}\",\"cat\":\"{}\",\"loc\":\"{}\",\"msg\":\"{}\"}}",
                    f.severity.as_str(),
                    json_escape(&f.category),
                    json_escape(&f.location),
                    json_escape(&f.message)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"dry_run\":{},\"applied\":{},\"chg\":[{changes}],\"deps\":[{deps}],\"new_risks\":[{risks}],\"risk\":[{},{}]}}",
            self.dry_run, self.applied, self.risk_score_before, self.risk_score_after
        )
    }
}

impl BridgeSession {
    /// Registers structured table metadata for `get_outline` and structured-reference recalc.
    pub fn register_table(&mut self, table: TableMeta) -> Result<(), BridgeError> {
        if table.name.trim().is_empty()
            || table.sheet.trim().is_empty()
            || parse_a1_range_strict(&table.range).is_none()
        {
            return Err(BridgeError::InvalidParams);
        }
        if let Some(existing) = self
            .tables
            .iter_mut()
            .find(|t| t.name.eq_ignore_ascii_case(&table.name))
        {
            *existing = table;
        } else {
            self.tables.push(table);
        }
        Ok(())
    }

    /// Registers workbook- or sheet-scoped named range metadata for `get_outline` and recalc.
    pub fn define_name(&mut self, def: NamedRangeMeta) -> Result<(), BridgeError> {
        if def.name.trim().is_empty() || def.refers_to.trim().is_empty() {
            return Err(BridgeError::InvalidParams);
        }
        if let Some(existing) = self.named_ranges.iter_mut().find(|n| {
            n.name.eq_ignore_ascii_case(&def.name) && n.scope_sheet == def.scope_sheet
        }) {
            *existing = def;
        } else {
            self.named_ranges.push(def);
        }
        Ok(())
    }

    /// Marks a worksheet as hidden or visible (surfaced in `get_outline` and Risk X-Ray).
    pub fn set_sheet_hidden(&mut self, sheet: &str, hidden: bool) -> Result<(), BridgeError> {
        if sheet.trim().is_empty() {
            return Err(BridgeError::InvalidParams);
        }
        if hidden {
            self.hidden_sheets.insert(sheet.to_owned());
        } else {
            self.hidden_sheets.remove(sheet);
        }
        Ok(())
    }

    fn default_sheet_name(&self, grouped: &BTreeMap<String, Vec<(String, String)>>) -> String {
        if let Some(active) = self.active_sheet.as_deref().filter(|s| !s.trim().is_empty()) {
            return active.to_owned();
        }
        if let Some(first) = self.sheet_order.first() {
            return first.clone();
        }
        if grouped.contains_key(DEFAULT_SHEET_NAME) {
            return DEFAULT_SHEET_NAME.to_owned();
        }
        if let Some(first_key) = grouped.keys().next() {
            return first_key.clone();
        }
        DEFAULT_SHEET_NAME.to_owned()
    }

    fn known_sheets(&self, grouped: &BTreeMap<String, Vec<(String, String)>>) -> Vec<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut out: Vec<String> = Vec::new();
        let mut push = |name: &str| {
            let lower = name.to_ascii_lowercase();
            if seen.insert(lower) {
                out.push(name.to_owned());
            }
        };
        for s in &self.sheet_order {
            push(s);
        }
        for s in grouped.keys() {
            push(s);
        }
        for s in &self.hidden_sheets {
            push(s);
        }
        for t in &self.tables {
            push(&t.sheet);
        }
        out
    }

    fn resolve_existing_sheet(
        &self,
        requested: &str,
        known: &[String],
    ) -> Result<String, BridgeError> {
        let trimmed = requested.trim();
        if trimmed.is_empty() {
            return Err(BridgeError::InvalidParams);
        }
        if let Some(found) = known.iter().find(|s| s.eq_ignore_ascii_case(trimmed)) {
            return Ok(found.clone());
        }
        Err(BridgeError::SheetNotFound)
    }

    fn group_session_cells(
        &self,
        cells: &BTreeMap<String, String>,
    ) -> BTreeMap<String, Vec<(String, String)>> {
        let fallback = self
            .active_sheet
            .as_deref()
            .or_else(|| self.sheet_order.first().map(String::as_str))
            .unwrap_or(DEFAULT_SHEET_NAME);
        group_cells_by_sheet_with_default(cells, fallback)
    }

    /// Schema-first workbook overview without dumping all cell values.
    pub fn get_outline(&self) -> WorkbookOutline {
        let grouped = self.group_session_cells(&self.cells);
        let eval_snapshot = self.evaluate_cells(&self.cells);

        let mut sheet_names: BTreeSet<String> = grouped.keys().cloned().collect();
        for s in &self.sheet_order {
            sheet_names.insert(s.clone());
        }
        for s in &self.hidden_sheets {
            sheet_names.insert(s.clone());
        }
        for t in &self.tables {
            sheet_names.insert(t.sheet.clone());
        }

        let risk_report = audit_cells(&grouped, &self.hidden_sheets, &eval_snapshot.eval_errors);

        let mut sheets = Vec::with_capacity(sheet_names.len());
        let mut total_cells = 0usize;
        let mut total_formulas = 0usize;
        let mut total_errors = 0usize;

        for name in sheet_names {
            let entries = grouped.get(&name).map(Vec::as_slice).unwrap_or(&[]);
            let mut min_r = u32::MAX;
            let mut max_r = 0u32;
            let mut min_c = u32::MAX;
            let mut max_c = 0u32;
            let mut non_empty = 0usize;
            let mut formula_count = 0usize;
            let mut error_locs: BTreeSet<String> = BTreeSet::new();

            for (a1, raw) in entries {
                if raw.is_empty() {
                    continue;
                }
                non_empty += 1;
                if raw.trim_start().starts_with('=') {
                    formula_count += 1;
                }
                let upper_a1 = a1.to_ascii_uppercase();
                if parse_error_code(raw.trim()).is_some() {
                    error_locs.insert(upper_a1.clone());
                }
                if let Ok(parsed) = parse_a1_ref(a1) {
                    let r = parsed.coord.row.get();
                    let c = parsed.coord.col.get();
                    min_r = min_r.min(r);
                    max_r = max_r.max(r);
                    min_c = min_c.min(c);
                    max_c = max_c.max(c);
                }
            }
            for (sh, cell, _) in &eval_snapshot.eval_errors {
                if sh == &name {
                    error_locs.insert(cell.to_ascii_uppercase());
                }
            }

            let (bounds, rows, cols, header_preview) = if non_empty > 0 && min_r <= max_r && min_c <= max_c {
                let start = CellCoord::new(min_r, min_c).ok().map(CellCoord::format_a1);
                let end = CellCoord::new(max_r, max_c).ok().map(CellCoord::format_a1);
                let b = match (start, end) {
                    (Some(s), Some(e)) => Some(format!("{s}:{e}")),
                    _ => None,
                };
                // Header preview: values on the first populated row (capped at 12 columns).
                let mut hdr_map: BTreeMap<u32, &str> = BTreeMap::new();
                for (a1, raw) in entries {
                    if let Ok(parsed) = parse_a1_ref(a1) {
                        if parsed.coord.row.get() == min_r {
                            hdr_map.insert(parsed.coord.col.get(), raw.as_str());
                        }
                    }
                }
                let col_end = max_c.min(min_c.saturating_add(11));
                let mut hdr = Vec::new();
                for c in min_c..=col_end {
                    hdr.push(hdr_map.get(&c).copied().unwrap_or("").to_owned());
                }
                (b, max_r - min_r + 1, max_c - min_c + 1, hdr)
            } else {
                (None, 0, 0, Vec::new())
            };

            total_cells += non_empty;
            total_formulas += formula_count;
            total_errors += error_locs.len();

            sheets.push(SheetOutline {
                hidden: self.hidden_sheets.contains(&name),
                name,
                bounds,
                rows,
                cols,
                non_empty_cells: non_empty,
                formula_count,
                error_count: error_locs.len(),
                header_preview,
            });
        }

        WorkbookOutline {
            sheets,
            tables: self.tables.clone(),
            named_ranges: self.named_ranges.clone(),
            total_cells,
            total_formulas,
            total_errors,
            risk_score: risk_report.risk_score,
        }
    }

    /// Reads a range as compact TSV, optionally collapsing repeated dragged formulas into
    /// lossless R1C1 blocks when `compress_r1c1` is `true`.
    pub fn read_range_compact(
        &self,
        sheet: Option<&str>,
        range: Option<&str>,
        compress_r1c1: bool,
    ) -> Result<CompactRange, BridgeError> {
        let grouped = self.group_session_cells(&self.cells);
        let known = self.known_sheets(&grouped);

        let (explicit_sheet, range_part) = match range {
            Some(raw) if !raw.trim().is_empty() => {
                let (opt_sh, rng) = split_optional_sheet(raw.trim());
                let sh = opt_sh.or_else(|| sheet.filter(|s| !s.trim().is_empty()).map(str::to_owned));
                (sh, Some(rng))
            }
            _ => (
                sheet.filter(|s| !s.trim().is_empty()).map(str::to_owned),
                None,
            ),
        };

        let resolved_sheet = match explicit_sheet {
            Some(req) => {
                if !known.is_empty() {
                    self.resolve_existing_sheet(&req, &known)?
                } else {
                    req
                }
            }
            None => self.default_sheet_name(&grouped),
        };

        let entries = grouped
            .get(&resolved_sheet)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let mut grid: BTreeMap<(u32, u32), &str> = BTreeMap::new();
        let mut min_r = u32::MAX;
        let mut max_r = 0u32;
        let mut min_c = u32::MAX;
        let mut max_c = 0u32;

        for (a1, val) in entries {
            if val.is_empty() {
                continue;
            }
            if let Ok(parsed) = parse_a1_ref(a1) {
                let r = parsed.coord.row.get();
                let c = parsed.coord.col.get();
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_c = min_c.min(c);
                max_c = max_c.max(c);
                grid.insert((r, c), val.as_str());
            }
        }

        let norm = match range_part {
            Some(rs) => parse_a1_range_strict(&rs)
                .ok_or(BridgeError::InvalidParams)?
                .normalized(),
            None => {
                if grid.is_empty() {
                    return Ok(CompactRange {
                        sheet: resolved_sheet,
                        range: String::new(),
                        rows: 0,
                        cols: 0,
                        compressed: compress_r1c1,
                        r1c1_blocks: Vec::new(),
                        tsv: String::new(),
                    });
                }
                let start = CellCoord::new(min_r, min_c).map_err(|_| BridgeError::InvalidParams)?;
                let end = CellCoord::new(max_r, max_c).map_err(|_| BridgeError::InvalidParams)?;
                CellRange1::new(start.row, start.col, end.row, end.col)
            }
        };

        let r1 = norm.start_row.get();
        let r2 = norm.end_row.get();
        let c1 = norm.start_col.get();
        let c2 = norm.end_col.get();

        let start_a1 = CellCoord::new(r1, c1)
            .map_err(|_| BridgeError::InvalidParams)?
            .format_a1();
        let end_a1 = CellCoord::new(r2, c2)
            .map_err(|_| BridgeError::InvalidParams)?
            .format_a1();
        let range_str = format!("{start_a1}:{end_a1}");

        // Guard against accidental unbounded range dumps.
        let n_rows = u64::from(r2 - r1 + 1);
        let n_cols = u64::from(c2 - c1 + 1);
        if n_rows.saturating_mul(n_cols) > 250_000 {
            return Err(BridgeError::InvalidParams);
        }

        let mut r1c1_blocks = Vec::new();
        let mut covered: BTreeSet<(u32, u32)> = BTreeSet::new();

        if compress_r1c1 {
            // Convert every formula cell inside the requested range to canonical R1C1.
            let mut pat_map: BTreeMap<(u32, u32), String> = BTreeMap::new();
            for (&(r, c), &val) in &grid {
                if r >= r1 && r <= r2 && c >= c1 && c <= c2 && val.trim_start().starts_with('=') {
                    if let Ok(coord) = CellCoord::new(r, c) {
                        let r1c1 = formula_a1_to_r1c1(val, coord);
                        pat_map.insert((r, c), r1c1);
                    }
                }
            }

            // Greedy 2D maximal rectangle tiling for identical R1C1 strings.
            let coords: Vec<(u32, u32)> = pat_map.keys().copied().collect();
            for (sr, sc) in coords {
                if covered.contains(&(sr, sc)) {
                    continue;
                }
                let Some(pat) = pat_map.get(&(sr, sc)) else {
                    continue;
                };
                // Prefer extending vertically first if a column strip is taller than a row strip
                // — yields cleaner per-column blocks on typical tabular/P&L sheets.
                let mut h_c2 = sc;
                while h_c2 < c2 {
                    let next = (sr, h_c2 + 1);
                    if !covered.contains(&next) && pat_map.get(&next) == Some(pat) {
                        h_c2 += 1;
                    } else {
                        break;
                    }
                }
                let mut h_r2 = sr;
                'outer_h: while h_r2 < r2 {
                    let nr = h_r2 + 1;
                    for cc in sc..=h_c2 {
                        if covered.contains(&(nr, cc)) || pat_map.get(&(nr, cc)) != Some(pat) {
                            break 'outer_h;
                        }
                    }
                    h_r2 = nr;
                }
                let h_area = u64::from(h_r2 - sr + 1) * u64::from(h_c2 - sc + 1);

                let mut v_r2 = sr;
                while v_r2 < r2 {
                    let next = (v_r2 + 1, sc);
                    if !covered.contains(&next) && pat_map.get(&next) == Some(pat) {
                        v_r2 += 1;
                    } else {
                        break;
                    }
                }
                let mut v_c2 = sc;
                'outer_v: while v_c2 < c2 {
                    let nc = v_c2 + 1;
                    for rr in sr..=v_r2 {
                        if covered.contains(&(rr, nc)) || pat_map.get(&(rr, nc)) != Some(pat) {
                            break 'outer_v;
                        }
                    }
                    v_c2 = nc;
                }
                let v_area = u64::from(v_r2 - sr + 1) * u64::from(v_c2 - sc + 1);

                let (er, ec, area) = if v_area > h_area {
                    (v_r2, v_c2, v_area)
                } else {
                    (h_r2, h_c2, h_area)
                };

                if area >= 2 {
                    let b_start = CellCoord::new(sr, sc)
                        .map_err(|_| BridgeError::InvalidParams)?
                        .format_a1();
                    let b_end = CellCoord::new(er, ec)
                        .map_err(|_| BridgeError::InvalidParams)?
                        .format_a1();
                    r1c1_blocks.push(R1C1Block {
                        range: format!("{b_start}:{b_end}"),
                        r1c1: pat.clone(),
                    });
                    for rr in sr..=er {
                        for cc in sc..=ec {
                            covered.insert((rr, cc));
                        }
                    }
                }
            }
        }

        // Check whether there is any non-empty cell NOT covered by an R1C1 block.
        let has_uncovered = grid.iter().any(|(&(r, c), &val)| {
            r >= r1 && r <= r2 && c >= c1 && c <= c2 && !val.is_empty() && !covered.contains(&(r, c))
        });

        let tsv = if compress_r1c1 && !has_uncovered {
            String::new()
        } else {
            let mut lines = Vec::with_capacity((r2 - r1 + 1) as usize);
            for r in r1..=r2 {
                let mut fields = Vec::with_capacity((c2 - c1 + 1) as usize);
                for c in c1..=c2 {
                    if compress_r1c1 && covered.contains(&(r, c)) {
                        fields.push("^".to_owned());
                    } else if let Some(&val) = grid.get(&(r, c)) {
                        fields.push(tsv_escape(val, compress_r1c1));
                    } else {
                        fields.push(String::new());
                    }
                }
                // Trim trailing empty cells (covered `^` cells remain explicit only if needed,
                // actually trimming trailing empty `""` is always lossless).
                while fields.last().is_some_and(String::is_empty) {
                    fields.pop();
                }
                lines.push(fields.join("\t"));
            }
            while lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
            lines.join("\n")
        };

        Ok(CompactRange {
            sheet: resolved_sheet,
            range: range_str,
            rows: r2 - r1 + 1,
            cols: c2 - c1 + 1,
            compressed: compress_r1c1,
            r1c1_blocks,
            tsv,
        })
    }

    /// Delta-only batch edit with optional `dry_run` preview.
    /// - When `dry_run` is `true`, allowed even in `ReadOnly` mode and never mutates session state.
    /// - When `dry_run` is `false`, requires `ReadWrite` mode and commits atomically as one undo entry.
    pub fn patch_cells(
        &mut self,
        default_sheet: Option<&str>,
        edits: &[PatchEdit],
        dry_run: bool,
    ) -> Result<PatchResult, BridgeError> {
        if !dry_run && self.mode == crate::PermissionMode::ReadOnly {
            return Err(BridgeError::ReadOnlyMode);
        }

        // Evaluate and audit BEFORE state.
        let before_grouped = self.group_session_cells(&self.cells);
        let known = self.known_sheets(&before_grouped);
        let resolved_default_sheet = match default_sheet.filter(|s| !s.trim().is_empty()) {
            Some(req) => {
                if !known.is_empty() {
                    self.resolve_existing_sheet(req, &known)?
                } else {
                    req.to_owned()
                }
            }
            None => self.default_sheet_name(&before_grouped),
        };

        // Normalize and validate every edit before doing any simulation or mutation.
        let mut normalized_edits: Vec<(String, String, Option<String>)> =
            Vec::with_capacity(edits.len());
        let mut formula_probe = CalcEngine::new(CalcConfig::default());
        let probe_sheet = formula_probe
            .add_sheet("_")
            .map_err(|_| BridgeError::InvalidParams)?;
        let probe_key = CellKey::new(
            probe_sheet,
            CellCoord::new(1, 1).map_err(|_| BridgeError::InvalidParams)?,
        );
        for edit in edits {
            Self::validate_ref(&edit.cell_ref)?;
            if let Some(val) = edit.value.as_deref() {
                if val.trim_start().starts_with('=') {
                    formula_probe
                        .set_formula(probe_key, val)
                        .map_err(|_| BridgeError::InvalidParams)?;
                }
            }
            let (opt_sh, a1_part) = split_optional_sheet(edit.cell_ref.trim());
            let parsed = parse_a1_ref(&a1_part).map_err(|_| BridgeError::InvalidParams)?;
            let upper_a1 = parsed.coord.format_a1();
            let sheet_name = match opt_sh {
                Some(req) => {
                    if !known.is_empty() {
                        self.resolve_existing_sheet(&req, &known)?
                    } else {
                        req
                    }
                }
                None => resolved_default_sheet.clone(),
            };
            let key = resolve_storage_key(&self.cells, &sheet_name, &upper_a1);
            let canonical_loc = format_canonical_loc(&sheet_name, &upper_a1);
            normalized_edits.push((key, canonical_loc, edit.value.clone()));
        }

        let before_eval = self.evaluate_cells(&self.cells);
        let before_risk = audit_cells(&before_grouped, &self.hidden_sheets, &before_eval.eval_errors);
        let baseline = RiskBaseline::from_report(&before_risk);

        // Apply edits to a cloned map (never mutating self during dry_run or error).
        let mut after_cells = self.cells.clone();
        let mut edited_locs: BTreeSet<String> = BTreeSet::new();
        let mut ordered_edit_keys: Vec<(String, String)> = Vec::new();
        let mut seen_keys: BTreeSet<String> = BTreeSet::new();

        for (key, canonical_loc, val) in &normalized_edits {
            match val {
                Some(v) => {
                    after_cells.insert(key.clone(), v.clone());
                }
                None => {
                    after_cells.remove(key);
                }
            }
            edited_locs.insert(canonical_loc.clone());
            if seen_keys.insert(key.clone()) {
                ordered_edit_keys.push((key.clone(), canonical_loc.clone()));
            }
        }

        // Evaluate and audit AFTER state.
        let after_grouped = self.group_session_cells(&after_cells);
        let after_eval = self.evaluate_cells(&after_cells);
        let after_risk = audit_cells(&after_grouped, &self.hidden_sheets, &after_eval.eval_errors);
        let (new_findings, _) = baseline.partition(&after_risk);
        let new_risks: Vec<RiskFinding> = new_findings.into_iter().cloned().collect();

        // Collect edited cell deltas (only where raw content changed or eval changed).
        let mut changes = Vec::new();
        let mut undo_batch = Vec::new();
        for (key, canonical_loc) in &ordered_edit_keys {
            let before = self.cells.get(key).cloned();
            let after = after_cells.get(key).cloned();
            if before == after {
                continue;
            }
            let b_val = before_eval
                .values
                .get(canonical_loc)
                .cloned()
                .unwrap_or_default();
            let a_val = after_eval
                .values
                .get(canonical_loc)
                .cloned()
                .unwrap_or_default();
            changes.push(PatchCellChange {
                cell_ref: canonical_loc.clone(),
                before: before.clone(),
                after: after.clone(),
                before_eval: b_val,
                after_eval: a_val,
            });
            undo_batch.push(EditDelta {
                cell_ref: key.clone(),
                before,
                after,
            });
        }

        // Collect non-edited formula cells whose evaluated value changed.
        let mut recalculated_dependents = Vec::new();
        for (loc, after_v) in &after_eval.values {
            if edited_locs.contains(loc) || !after_eval.formula_locs.contains(loc) {
                continue;
            }
            let before_v = before_eval.values.get(loc).map(String::as_str).unwrap_or("");
            if before_v != after_v {
                recalculated_dependents.push(DependentDelta {
                    cell_ref: loc.clone(),
                    before: before_v.to_owned(),
                    after: after_v.clone(),
                });
            }
        }

        let applied = if dry_run {
            false
        } else {
            self.cells = after_cells;
            if !undo_batch.is_empty() {
                self.undo_stack.push(undo_batch);
                self.redo_stack.clear();
            }
            true
        };

        Ok(PatchResult {
            dry_run,
            applied,
            changes,
            recalculated_dependents,
            new_risks,
            risk_score_before: before_risk.risk_score,
            risk_score_after: after_risk.risk_score,
        })
    }

    pub(crate) fn evaluate_cells(&self, cells: &BTreeMap<String, String>) -> EvalSnapshot {
        let grouped = self.group_session_cells(cells);
        let mut engine = CalcEngine::new(CalcConfig::default());
        let mut sheet_indices: BTreeMap<String, usize> = BTreeMap::new();

        let mut all_sheets: BTreeSet<String> = grouped.keys().cloned().collect();
        for s in &self.sheet_order {
            all_sheets.insert(s.clone());
        }
        for t in &self.tables {
            all_sheets.insert(t.sheet.clone());
        }
        for n in &self.named_ranges {
            if let Some(s) = &n.scope_sheet {
                all_sheets.insert(s.clone());
            }
        }

        for name in all_sheets {
            if let Ok(idx) = engine.add_sheet(&name) {
                sheet_indices.insert(name, idx);
            }
        }

        for n in &self.named_ranges {
            let scope = n
                .scope_sheet
                .as_ref()
                .and_then(|s| sheet_indices.get(s).copied());
            let nr = NamedRange {
                name: n.name.clone(),
                scope_sheet: scope,
                refers_to: n.refers_to.clone(),
            };
            let _ = engine.define_name(nr);
        }

        for t in &self.tables {
            if let (Some(&sh_idx), Some(range)) =
                (sheet_indices.get(&t.sheet), parse_a1_range_strict(&t.range))
            {
                engine.register_table(TableDef {
                    name: t.name.clone(),
                    sheet: sh_idx,
                    range: range.normalized(),
                    columns: t.columns.clone(),
                    header_row_count: t.header_row_count,
                    totals_row_count: t.totals_row_count,
                });
            }
        }

        let mut tracked_keys: Vec<(String, String, CellKey, bool)> = Vec::new();
        let mut formula_parse_errors: BTreeMap<String, String> = BTreeMap::new();
        for (sh_name, entries) in &grouped {
            let Some(&sh_idx) = sheet_indices.get(sh_name) else {
                continue;
            };
            for (a1, raw) in entries {
                let Ok(parsed) = parse_a1_ref(a1) else {
                    continue;
                };
                let key = CellKey::new(sh_idx, parsed.coord);
                let upper_a1 = parsed.coord.format_a1();
                let is_formula = raw.trim_start().starts_with('=');
                if is_formula {
                    if engine.set_formula(key, raw).is_err() {
                        engine.set_value(key, CellValue::Error(CellError::Value));
                        formula_parse_errors.insert(
                            format_canonical_loc(sh_name, &upper_a1),
                            CellError::Value.as_str().to_owned(),
                        );
                    }
                } else {
                    engine.set_value(key, parse_literal_value(raw));
                }
                tracked_keys.push((sh_name.clone(), upper_a1, key, is_formula));
            }
        }

        engine.recalculate_with_handler(&CoreFunctions);

        let mut values = BTreeMap::new();
        let mut formula_locs = BTreeSet::new();
        let mut eval_errors = Vec::new();

        for (sh_name, upper_a1, key, is_formula) in tracked_keys {
            let loc = format_canonical_loc(&sh_name, &upper_a1);
            if let Some(err_str) = formula_parse_errors.get(&loc) {
                formula_locs.insert(loc.clone());
                eval_errors.push((sh_name, upper_a1, err_str.clone()));
                values.insert(loc, err_str.clone());
                continue;
            }
            let v = engine.get_value(key);
            if is_formula {
                formula_locs.insert(loc.clone());
                if let CellValue::Error(e) = &v {
                    eval_errors.push((sh_name, upper_a1, e.as_str().to_owned()));
                }
            }
            values.insert(loc, format_eval_value(&v));
        }

        EvalSnapshot {
            values,
            formula_locs,
            eval_errors,
        }
    }
}

pub(crate) struct EvalSnapshot {
    pub(crate) values: BTreeMap<String, String>,
    pub(crate) formula_locs: BTreeSet<String>,
    pub(crate) eval_errors: Vec<(String, String, String)>,
}

fn parse_literal_value(raw: &str) -> CellValue {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        CellValue::Empty
    } else if let Some(err) = parse_error_code(trimmed) {
        CellValue::Error(err)
    } else if let Ok(n) = trimmed.parse::<f64>() {
        CellValue::number(n)
    } else if raw.eq_ignore_ascii_case("TRUE") {
        CellValue::Bool(true)
    } else if raw.eq_ignore_ascii_case("FALSE") {
        CellValue::Bool(false)
    } else {
        CellValue::Text(raw.to_owned())
    }
}

fn format_eval_value(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            let val = round_to_15_sig_digits(*n).unwrap_or(0.0);
            if val.fract() == 0.0 && val.abs() < 1e15 {
                format!("{}", val as i64)
            } else {
                format!("{val}")
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { rows, cols, values } => {
            let mut row_s = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut col_s = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    col_s.push(format_eval_value(&values[r * cols + c]));
                }
                row_s.push(col_s.join(","));
            }
            format!("{{{}}}", row_s.join(";"))
        }
        CellValue::Image(img) => img.alt_text.clone(),
    }
}

fn group_cells_by_sheet_with_default(
    cells: &BTreeMap<String, String>,
    default_sheet: &str,
) -> BTreeMap<String, Vec<(String, String)>> {
    let mut grouped: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (raw_key, val) in cells {
        let (opt_sh, a1) = split_optional_sheet(raw_key);
        let sheet = opt_sh.unwrap_or_else(|| default_sheet.to_owned());
        grouped
            .entry(sheet)
            .or_default()
            .push((a1, val.clone()));
    }
    grouped
}

fn audit_cells(
    grouped: &BTreeMap<String, Vec<(String, String)>>,
    hidden_sheets: &BTreeSet<String>,
    eval_errors: &[(String, String, String)],
) -> auditing_views::RiskReport {
    let mut names: BTreeSet<String> = grouped.keys().cloned().collect();
    for s in hidden_sheets {
        names.insert(s.clone());
    }
    let inputs: Vec<RiskSheetInput> = names
        .into_iter()
        .map(|name| {
            let cells = grouped.get(&name).cloned().unwrap_or_default();
            RiskSheetInput {
                hidden: hidden_sheets.contains(&name),
                name,
                cells,
            }
        })
        .collect();
    audit_workbook_risk_with_errors(&inputs, eval_errors)
}

fn split_optional_sheet(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('\'') {
        // Quoted sheet prefix: `'My ''Sheet'''!A1`
        let bytes = rest.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                if bytes.get(i + 1) == Some(&b'!') {
                    let quoted = &trimmed[..i + 2];
                    let cell = &rest[i + 2..];
                    return (Some(unescape_sheet_name(quoted)), cell.to_owned());
                }
                break;
            }
            i += 1;
        }
    } else if let Some((sh, cell)) = trimmed.split_once('!') {
        if !sh.is_empty() && !sh.starts_with('#') && !cell.is_empty() {
            return (Some(sh.to_owned()), cell.to_owned());
        }
    }
    (None, trimmed.to_owned())
}

fn resolve_storage_key(
    cells: &BTreeMap<String, String>,
    sheet: &str,
    upper_a1: &str,
) -> String {
    if sheet == DEFAULT_SHEET_NAME {
        if cells.contains_key(upper_a1) {
            return upper_a1.to_owned();
        }
        let qualified = format!("{DEFAULT_SHEET_NAME}!{upper_a1}");
        if cells.contains_key(&qualified) {
            return qualified;
        }
        upper_a1.to_owned()
    } else {
        let formatted = format!("{}!{upper_a1}", format_sheet_name(sheet));
        if cells.contains_key(&formatted) {
            return formatted;
        }
        let raw_q = format!("{sheet}!{upper_a1}");
        if cells.contains_key(&raw_q) {
            return raw_q;
        }
        formatted
    }
}

fn format_canonical_loc(sheet: &str, upper_a1: &str) -> String {
    if sheet == DEFAULT_SHEET_NAME {
        upper_a1.to_owned()
    } else {
        format!("{}!{upper_a1}", format_sheet_name(sheet))
    }
}

fn parse_a1_range_strict(raw: &str) -> Option<CellRange1> {
    let trimmed = raw.trim();
    if let Some((a, b)) = trimmed.split_once(':') {
        let c1 = parse_a1_ref(a.trim()).ok()?.coord;
        let c2 = parse_a1_ref(b.trim()).ok()?.coord;
        Some(CellRange1::new(c1.row, c1.col, c2.row, c2.col))
    } else {
        let c = parse_a1_ref(trimmed).ok()?.coord;
        Some(CellRange1::new(c.row, c.col, c.row, c.col))
    }
}

/// Converts an A1-style formula (relative to 1-based `origin`) to canonical R1C1 notation.
/// Preserves string literals, sheet prefixes (including quoted names), error literals, and
/// absolute/mixed/relative reference flags unambiguously.
pub fn formula_a1_to_r1c1(formula: &str, origin: CellCoord) -> String {
    let mut out = String::with_capacity(formula.len() + 8);
    let bytes = formula.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Preserve string literals verbatim (handling escaped doubled quotes `""`).
        if bytes[i] == b'"' {
            out.push('"');
            i += 1;
            while i < bytes.len() {
                let ch = formula[i..].chars().next().unwrap_or('"');
                out.push(ch);
                i += ch.len_utf8();
                if ch == '"' {
                    if bytes.get(i) == Some(&b'"') {
                        out.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        // Preserve quoted sheet names verbatim (`'My ''Sheet'''!`).
        if bytes[i] == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    i += 1;
                    if bytes.get(i) == Some(&b'\'') {
                        i += 1;
                        continue;
                    }
                    break;
                }
                let ch = formula[i..].chars().next().unwrap_or('\'');
                i += ch.len_utf8();
            }
            out.push_str(&formula[start..i]);
            continue;
        }

        // Skip error literals like `#DIV/0!`, `#REF!`, `#N/A`.
        if bytes[i] == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'/' | b'?' | b'!'))
            {
                i += 1;
                if bytes[i - 1] == b'!' {
                    break;
                }
            }
            out.push_str(&formula[start..i]);
            continue;
        }

        // Attempt to match an A1 cell reference at `i`.
        let prev_ok = i == 0
            || !(bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'.');
        if prev_ok && (bytes[i] == b'$' || bytes[i].is_ascii_alphabetic()) {
            let mut j = i;
            if bytes[j] == b'$' {
                j += 1;
            }
            let col_start = j;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            let col_len = j - col_start;
            if col_len > 0 && col_len <= 3 && j < bytes.len() {
                if bytes[j] == b'$' {
                    j += 1;
                }
                let row_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let row_len = j - row_start;
                let next_ok = j >= bytes.len()
                    || !(bytes[j].is_ascii_alphanumeric()
                        || bytes[j] == b'_'
                        || bytes[j] == b'('
                        || bytes[j] == b'!');
                if row_len > 0 && next_ok {
                    if let Ok(a1) = parse_a1_ref(&formula[i..j]) {
                        let r_part = if a1.abs_row {
                            format!("R{}", a1.coord.row.get())
                        } else {
                            let dr = i64::from(a1.coord.row.get()) - i64::from(origin.row.get());
                            if dr == 0 {
                                "R".to_owned()
                            } else {
                                format!("R[{dr}]")
                            }
                        };
                        let c_part = if a1.abs_col {
                            format!("C{}", a1.coord.col.get())
                        } else {
                            let dc = i64::from(a1.coord.col.get()) - i64::from(origin.col.get());
                            if dc == 0 {
                                "C".to_owned()
                            } else {
                                format!("C[{dc}]")
                            }
                        };
                        out.push_str(&r_part);
                        out.push_str(&c_part);
                        i = j;
                        continue;
                    }
                }
            }
        }

        let ch = formula[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Converts a canonical R1C1 formula (relative to 1-based `origin`) back to canonical A1 notation.
pub fn formula_r1c1_to_a1(r1c1: &str, origin: CellCoord) -> String {
    let mut out = String::with_capacity(r1c1.len() + 8);
    let bytes = r1c1.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Preserve string literals verbatim.
        if bytes[i] == b'"' {
            out.push('"');
            i += 1;
            while i < bytes.len() {
                let ch = r1c1[i..].chars().next().unwrap_or('"');
                out.push(ch);
                i += ch.len_utf8();
                if ch == '"' {
                    if bytes.get(i) == Some(&b'"') {
                        out.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        // Preserve quoted sheet names verbatim.
        if bytes[i] == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    i += 1;
                    if bytes.get(i) == Some(&b'\'') {
                        i += 1;
                        continue;
                    }
                    break;
                }
                let ch = r1c1[i..].chars().next().unwrap_or('\'');
                i += ch.len_utf8();
            }
            out.push_str(&r1c1[start..i]);
            continue;
        }

        // Preserve error literals.
        if bytes[i] == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'/' | b'?' | b'!'))
            {
                i += 1;
                if bytes[i - 1] == b'!' {
                    break;
                }
            }
            out.push_str(&r1c1[start..i]);
            continue;
        }

        let prev_ok = i == 0
            || !(bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'.');
        if prev_ok && bytes[i].eq_ignore_ascii_case(&b'R') {
            if let Some((a1_str, end)) = try_parse_r1c1_token(r1c1, i, origin) {
                out.push_str(&a1_str);
                i = end;
                continue;
            }
        }

        let ch = r1c1[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn try_parse_r1c1_token(s: &str, start: usize, origin: CellCoord) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    let mut i = start;
    if !bytes.get(i)?.eq_ignore_ascii_case(&b'R') {
        return None;
    }
    i += 1;
    let abs_row = parse_r1c1_abs_flag(bytes, &mut i)?;
    if !bytes.get(i)?.eq_ignore_ascii_case(&b'C') {
        return None;
    }
    i += 1;
    let abs_col = parse_r1c1_abs_flag(bytes, &mut i)?;

    let next_ok = i >= bytes.len()
        || !(bytes[i].is_ascii_alphanumeric()
            || bytes[i] == b'_'
            || bytes[i] == b'('
            || bytes[i] == b'!');
    if !next_ok {
        return None;
    }

    let resolved = resolve_r1c1_ref(&s[start..i], origin).ok()?;
    let col_label = col_index_to_label(resolved.col.get()).ok()?;
    let col_prefix = if abs_col { "$" } else { "" };
    let row_prefix = if abs_row { "$" } else { "" };
    Some((format!("{col_prefix}{col_label}{row_prefix}{}", resolved.row.get()), i))
}

fn parse_r1c1_abs_flag(bytes: &[u8], idx: &mut usize) -> Option<bool> {
    if bytes.get(*idx) == Some(&b'[') {
        *idx += 1;
        if matches!(bytes.get(*idx), Some(b'-' | b'+')) {
            *idx += 1;
        }
        let d_start = *idx;
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            *idx += 1;
        }
        if *idx == d_start || bytes.get(*idx) != Some(&b']') {
            return None;
        }
        *idx += 1;
        Some(false)
    } else if bytes.get(*idx).is_some_and(u8::is_ascii_digit) {
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            *idx += 1;
        }
        Some(true)
    } else {
        Some(false)
    }
}

fn tsv_escape(val: &str, compress_mode: bool) -> String {
    if compress_mode && val == "^" {
        return "\\^".to_owned();
    }
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn tsv_unescape(val: &str, compress_mode: bool) -> String {
    if compress_mode && val == "\\^" {
        return "^".to_owned();
    }
    let mut out = String::with_capacity(val.len());
    let mut chars = val.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn opt_json_str(v: Option<&str>) -> String {
    match v {
        Some(s) => format!("\"{}\"", json_escape(s)),
        None => "null".to_owned(),
    }
}

fn json_escape(val: &str) -> String {
    let mut esc = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\r' => esc.push_str("\\r"),
            '\t' => esc.push_str("\\t"),
            c => esc.push(c),
        }
    }
    esc
}

/// Extracts a boolean field from JSON text (`"key":true` / `"key":false`).
pub(crate) fn extract_bool(json: &str, key: &str) -> Option<bool> {
    let start = crate::find_val(json, key)?;
    let rest = &json[start..];
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// Parses the `edits` array inside a `patch_cells` JSON-RPC request:
/// `"edits": [{"ref":"B2","value":"100"},{"ref":"C2","value":null}]`.
pub(crate) fn parse_patch_edits(json: &str) -> Result<Vec<PatchEdit>, BridgeError> {
    let start = crate::find_val(json, "edits").ok_or(BridgeError::InvalidParams)?;
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'[') {
        return Err(BridgeError::InvalidParams);
    }
    let mut i = start + 1;
    let mut edits = Vec::new();
    skip_ws(bytes, &mut i);
    if bytes.get(i) == Some(&b']') {
        return Ok(edits);
    }
    loop {
        skip_ws(bytes, &mut i);
        if bytes.get(i) != Some(&b'{') {
            return Err(BridgeError::InvalidParams);
        }
        i += 1;
        let mut cell_ref: Option<String> = None;
        let mut value: Option<String> = None;
        let mut saw_value = false;
        skip_ws(bytes, &mut i);
        if bytes.get(i) != Some(&b'}') {
            loop {
                skip_ws(bytes, &mut i);
                let k = parse_json_string(json, &mut i)?;
                skip_ws(bytes, &mut i);
                if bytes.get(i) != Some(&b':') {
                    return Err(BridgeError::InvalidParams);
                }
                i += 1;
                skip_ws(bytes, &mut i);
                match k.as_str() {
                    "ref" => cell_ref = Some(parse_json_string(json, &mut i)?),
                    "value" => {
                        saw_value = true;
                        if json[i..].starts_with("null") {
                            i += 4;
                            value = None;
                        } else if bytes.get(i) == Some(&b'"') {
                            value = Some(parse_json_string(json, &mut i)?);
                        } else {
                            // Allow bare JSON numbers / booleans for agent ergonomics.
                            let val_start = i;
                            while i < bytes.len()
                                && !matches!(bytes[i], b',' | b'}' | b' ' | b'\n' | b'\r' | b'\t')
                            {
                                i += 1;
                            }
                            let tok = json[val_start..i].trim();
                            if tok.is_empty() {
                                return Err(BridgeError::InvalidParams);
                            }
                            value = Some(tok.to_owned());
                        }
                    }
                    "clear" => {
                        if json[i..].starts_with("true") {
                            i += 4;
                            saw_value = true;
                            value = None;
                        } else if json[i..].starts_with("false") {
                            i += 5;
                        } else {
                            return Err(BridgeError::InvalidParams);
                        }
                    }
                    _ => return Err(BridgeError::InvalidParams),
                }
                skip_ws(bytes, &mut i);
                match bytes.get(i) {
                    Some(b',') => i += 1,
                    Some(b'}') => break,
                    _ => return Err(BridgeError::InvalidParams),
                }
            }
        }
        i += 1; // consume '}'
        let r = cell_ref.ok_or(BridgeError::InvalidParams)?;
        if !saw_value {
            return Err(BridgeError::InvalidParams);
        }
        edits.push(PatchEdit {
            cell_ref: r,
            value,
        });
        skip_ws(bytes, &mut i);
        match bytes.get(i) {
            Some(b',') => i += 1,
            Some(b']') => break,
            _ => return Err(BridgeError::InvalidParams),
        }
    }
    Ok(edits)
}

fn skip_ws(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn parse_json_string(json: &str, i: &mut usize) -> Result<String, BridgeError> {
    let bytes = json.as_bytes();
    if bytes.get(*i) != Some(&b'"') {
        return Err(BridgeError::InvalidParams);
    }
    *i += 1;
    let mut out = String::new();
    while *i < bytes.len() {
        match bytes[*i] {
            b'\\' => {
                *i += 1;
                let esc = *bytes.get(*i).ok_or(BridgeError::InvalidParams)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => out.push(esc as char),
                }
                *i += 1;
            }
            b'"' => {
                *i += 1;
                return Ok(out);
            }
            _ => {
                let ch = json[*i..].chars().next().ok_or(BridgeError::InvalidParams)?;
                out.push(ch);
                *i += ch.len_utf8();
            }
        }
    }
    Err(BridgeError::InvalidParams)
}
