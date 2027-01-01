#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use engine_core::{
    CellCoord, CellError, CellRange1, CellValue, Col1, DateSystem, NamedRange, Row1, TableDef,
    Workbook, MAX_COLS, MAX_ROWS,
};
use formula_parser::{parse_formula, BinaryOp, Expr, ParseError, SheetPrefix};

use crate::eval::{
    eval_arg_expr, eval_expr, parse_whole_col_ref, parse_whole_row_ref, EvalContext,
    FunctionHandler,
};

/// Built-in volatile functions (ASCII case-insensitive).
pub const VOLATILE_FUNCTIONS: &[&str] = &[
    "NOW",
    "TODAY",
    "RAND",
    "RANDBETWEEN",
    "RANDARRAY",
    "OFFSET",
    "INDIRECT",
    "INFO",
    "CELL",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey {
    pub sheet: usize,
    pub coord: CellCoord,
}

impl CellKey {
    pub const fn new(sheet: usize, coord: CellCoord) -> Self {
        Self { sheet, coord }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalcConfig {
    pub iterative: bool,
    pub max_iter: usize,
    pub max_change: f64,
}

impl Default for CalcConfig {
    fn default() -> Self {
        Self {
            iterative: false,
            max_iter: 100,
            max_change: 0.001,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CalcReport {
    pub evaluated: usize,
    pub cycles: Vec<CellKey>,
    pub iterations_run: usize,
    /// Human-readable calculation diagnostics (e.g., circular references when `iterative == false`).
    pub diagnostics: Vec<String>,
}

/// Performance and dependency metrics for a single cell (Recalc Heatmap).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellMetrics {
    pub key: CellKey,
    pub cell_ref: String,
    pub duration_us: u64,
    pub eval_count: usize,
    pub dependent_count: usize,
    pub depth: usize,
    pub is_volatile: bool,
}

/// Serializes recalc heatmap metrics to compact JSON.
pub fn heatmap_to_json(entries: &[CellMetrics]) -> String {
    let items = entries
        .iter()
        .map(|m| {
            format!(
                "{{\"sheet\":{},\"ref\":\"{}\",\"duration_us\":{},\"eval_count\":{},\"dependent_count\":{},\"depth\":{},\"volatile\":{}}}",
                m.key.sheet,
                m.cell_ref,
                m.duration_us,
                m.eval_count,
                m.dependent_count,
                m.depth,
                m.is_volatile
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("[{items}]")
}

#[derive(Debug, Clone)]
struct FormulaEntry {
    raw: String,
    ast: Expr,
    is_volatile: bool,
}

pub struct CalcEngine {
    pub config: CalcConfig,
    workbook: Workbook,
    formulas: BTreeMap<CellKey, FormulaEntry>,
    precedents: BTreeMap<CellKey, BTreeSet<CellKey>>,
    dependents: BTreeMap<CellKey, BTreeSet<CellKey>>,
    range_watchers: BTreeMap<CellKey, Vec<(usize, CellRange1)>>,
    dirty: BTreeSet<CellKey>,
    volatile_cells: BTreeSet<CellKey>,
    eval_counts: BTreeMap<CellKey, usize>,
    eval_durations_us: BTreeMap<CellKey, u64>,
    hidden_rows: BTreeMap<usize, BTreeSet<u32>>,
    filter_hidden_rows: BTreeMap<usize, BTreeSet<u32>>,
    cse_array_ranges: BTreeMap<CellKey, CellRange1>,
    spill_owned: BTreeMap<CellKey, Vec<CellKey>>,
    spill_owner: BTreeMap<CellKey, CellKey>,
    spill_blocked: BTreeSet<CellKey>,
    last_cycles: Vec<CellKey>,
}

struct GraphEvalCtx<'a> {
    workbook: &'a Workbook,
    formulas: &'a BTreeMap<CellKey, FormulaEntry>,
    hidden_rows: &'a BTreeMap<usize, BTreeSet<u32>>,
    filter_hidden_rows: &'a BTreeMap<usize, BTreeSet<u32>>,
    spill_owned: &'a BTreeMap<CellKey, Vec<CellKey>>,
    active_sheet: usize,
    current: CellCoord,
    handler: Option<&'a dyn FunctionHandler>,
    name_stack: RefCell<Vec<String>>,
}

impl<'a> EvalContext for GraphEvalCtx<'a> {
    fn active_sheet(&self) -> usize {
        self.active_sheet
    }

    fn find_sheet(&self, name: &str) -> Option<usize> {
        self.workbook.find_sheet(name)
    }

    fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue {
        self.workbook
            .sheet(sheet)
            .map_or(CellValue::Empty, |s| s.get(coord))
    }

    fn current_cell(&self) -> Option<CellCoord> {
        Some(self.current)
    }

    fn get_cell_formula(&self, sheet: usize, coord: CellCoord) -> Option<String> {
        self.formulas
            .get(&CellKey::new(sheet, coord))
            .map(|f| f.raw.clone())
    }

    fn resolve_name(&self, name: &str, sheet: usize) -> Option<CellValue> {
        let wanted = name.trim().to_ascii_lowercase();
        if self.name_stack.borrow().iter().any(|n| n == &wanted) {
            return None;
        }
        let def = self.workbook.resolve_name(name, sheet)?;
        let raw = def.refers_to.trim().trim_start_matches('=');
        let ast = parse_formula(raw).ok()?;
        self.name_stack.borrow_mut().push(wanted);
        let val = eval_arg_expr(&ast, self);
        self.name_stack.borrow_mut().pop();
        Some(val)
    }

    fn get_name_formula(&self, name: &str, sheet: usize) -> Option<String> {
        self.workbook
            .resolve_name(name, sheet)
            .map(|def| def.refers_to.clone())
    }

    fn is_date_1904(&self) -> bool {
        self.workbook.date_system == DateSystem::Date1904
    }

    fn call_function(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.handler
            .and_then(|h| h.call_with_date_system(name, args, self.is_date_1904()))
    }

    fn resolve_structured_ref(
        &self,
        table: Option<&str>,
        specifier: &str,
    ) -> Option<(usize, CellRange1)> {
        self.workbook
            .resolve_structured_ref(self.active_sheet, table, specifier, Some(self.current))
    }

    fn is_row_hidden(&self, sheet: usize, row1: u32) -> bool {
        self.hidden_rows
            .get(&sheet)
            .is_some_and(|rows| rows.contains(&row1))
            || self
                .filter_hidden_rows
                .get(&sheet)
                .is_some_and(|rows| rows.contains(&row1))
    }

    fn is_row_filter_hidden(&self, sheet: usize, row1: u32) -> bool {
        self.filter_hidden_rows
            .get(&sheet)
            .is_some_and(|rows| rows.contains(&row1))
    }

    fn populated_cells_in_range(
        &self,
        sheet: usize,
        range: CellRange1,
    ) -> Option<Vec<(CellCoord, CellValue)>> {
        Some(self.workbook.sheet(sheet)?.cells_in_range(range))
    }

    fn get_spill_range(&self, sheet: usize, coord: CellCoord) -> Option<CellRange1> {
        let anchor = CellKey::new(sheet, coord);
        let owned = self.spill_owned.get(&anchor)?;
        let mut min_r = coord.row;
        let mut max_r = coord.row;
        let mut min_c = coord.col;
        let mut max_c = coord.col;
        for k in owned {
            min_r = min_r.min(k.coord.row);
            max_r = max_r.max(k.coord.row);
            min_c = min_c.min(k.coord.col);
            max_c = max_c.max(k.coord.col);
        }
        Some(CellRange1::new(min_r, min_c, max_r, max_c))
    }
}

impl CalcEngine {
    pub fn new(config: CalcConfig) -> Self {
        Self {
            config,
            workbook: Workbook::new(DateSystem::Date1900),
            formulas: BTreeMap::new(),
            precedents: BTreeMap::new(),
            dependents: BTreeMap::new(),
            range_watchers: BTreeMap::new(),
            dirty: BTreeSet::new(),
            volatile_cells: BTreeSet::new(),
            eval_counts: BTreeMap::new(),
            eval_durations_us: BTreeMap::new(),
            hidden_rows: BTreeMap::new(),
            filter_hidden_rows: BTreeMap::new(),
            cse_array_ranges: BTreeMap::new(),
            spill_owned: BTreeMap::new(),
            spill_owner: BTreeMap::new(),
            spill_blocked: BTreeSet::new(),
            last_cycles: Vec::new(),
        }
    }

    /// Returns the cells involved in (or blocked by) circular references from the last recalculate.
    pub fn last_cycles(&self) -> &[CellKey] {
        &self.last_cycles
    }

    pub fn define_name(&mut self, def: NamedRange) -> Result<Option<NamedRange>, String> {
        let prev = self.workbook.define_name(def)?;
        let keys: Vec<CellKey> = self
            .formulas
            .iter()
            .filter(|(_, entry)| ast_has_name(&entry.ast))
            .map(|(&k, _)| k)
            .collect();
        for key in keys {
            self.rebuild_formula_edges(key);
            self.dirty.insert(key);
            self.mark_dependents_dirty(key);
        }
        Ok(prev)
    }

    pub fn set_row_filter_hidden(&mut self, sheet: usize, row1: u32, hidden: bool) {
        if hidden {
            self.filter_hidden_rows.entry(sheet).or_default().insert(row1);
        } else if let Some(rows) = self.filter_hidden_rows.get_mut(&sheet) {
            rows.remove(&row1);
            if rows.is_empty() {
                self.filter_hidden_rows.remove(&sheet);
            }
        }
        let keys: Vec<CellKey> = self
            .formulas
            .iter()
            .filter(|(_, entry)| ast_has_subtotal(&entry.ast))
            .map(|(&k, _)| k)
            .collect();
        for key in keys {
            self.dirty.insert(key);
            self.mark_dependents_dirty(key);
        }
    }

    /// Registers a legacy CSE array formula (`<f t="array" ref="...">`) whose
    /// output populates `target` without self-blocking `#SPILL!` on occupied cells
    /// inside `target`.
    pub fn set_array_formula(
        &mut self,
        key: CellKey,
        formula: impl AsRef<str>,
        target: CellRange1,
    ) -> Result<(), ParseError> {
        self.set_formula(key, formula)?;
        self.cse_array_ranges.insert(key, target.normalized());
        Ok(())
    }

    pub fn set_row_hidden(&mut self, sheet: usize, row1: u32, hidden: bool) {
        if hidden {
            self.hidden_rows.entry(sheet).or_default().insert(row1);
        } else if let Some(rows) = self.hidden_rows.get_mut(&sheet) {
            rows.remove(&row1);
            if rows.is_empty() {
                self.hidden_rows.remove(&sheet);
            }
        }
        let keys: Vec<CellKey> = self
            .formulas
            .iter()
            .filter(|(_, entry)| ast_has_subtotal(&entry.ast))
            .map(|(&k, _)| k)
            .collect();
        for key in keys {
            self.dirty.insert(key);
            self.mark_dependents_dirty(key);
        }
    }

    fn rebuild_formula_edges(&mut self, key: CellKey) {
        if let Some(old_precs) = self.precedents.remove(&key) {
            for prec in old_precs {
                if let Some(deps) = self.dependents.get_mut(&prec) {
                    deps.remove(&key);
                    if deps.is_empty() {
                        self.dependents.remove(&prec);
                    }
                }
            }
        }
        if let Some(entry) = self.formulas.get(&key) {
            let mut refs = BTreeSet::new();
            collect_precedents(
                &entry.ast,
                key.sheet,
                Some(key.coord),
                &self.workbook,
                &mut refs,
            );
            for &prec in &refs {
                self.dependents.entry(prec).or_default().insert(key);
            }
            if !refs.is_empty() {
                self.precedents.insert(key, refs);
            }
        }
    }

    pub fn add_sheet(&mut self, name: impl Into<String>) -> Result<usize, String> {
        self.workbook.add_sheet(name)
    }

    pub fn register_table(&mut self, table: TableDef) {
        self.workbook.register_table(table);
        let keys: Vec<CellKey> = self
            .formulas
            .iter()
            .filter(|(_, entry)| ast_has_structured_ref(&entry.ast))
            .map(|(&k, _)| k)
            .collect();
        for key in keys {
            if let Some(old_precs) = self.precedents.remove(&key) {
                for prec in old_precs {
                    if let Some(deps) = self.dependents.get_mut(&prec) {
                        deps.remove(&key);
                        if deps.is_empty() {
                            self.dependents.remove(&prec);
                        }
                    }
                }
            }
            if let Some(entry) = self.formulas.get(&key) {
                let mut refs = BTreeSet::new();
                collect_precedents(&entry.ast, key.sheet, Some(key.coord), &self.workbook, &mut refs);
                for &prec in &refs {
                    self.dependents.entry(prec).or_default().insert(key);
                }
                if !refs.is_empty() {
                    self.precedents.insert(key, refs);
                }
            }
            self.dirty.insert(key);
            self.mark_dependents_dirty(key);
        }
    }

    pub fn tables(&self) -> &[TableDef] {
        self.workbook.tables()
    }

    pub fn get_value(&self, key: CellKey) -> CellValue {
        self.workbook
            .sheet(key.sheet)
            .map_or(CellValue::Empty, |s| s.get(key.coord))
    }

    fn attach_matching_range_watchers(&mut self, changed: CellKey) {
        if self.range_watchers.is_empty() {
            return;
        }
        let matching: Vec<CellKey> = self
            .range_watchers
            .iter()
            .filter_map(|(&watcher, ranges)| {
                if watcher == changed {
                    return None;
                }
                let hit = ranges.iter().any(|&(sh, range)| {
                    if sh != changed.sheet {
                        return false;
                    }
                    let n = range.normalized();
                    changed.coord.row >= n.start_row
                        && changed.coord.row <= n.end_row
                        && changed.coord.col >= n.start_col
                        && changed.coord.col <= n.end_col
                });
                if hit {
                    Some(watcher)
                } else {
                    None
                }
            })
            .collect();
        for watcher in matching {
            self.precedents.entry(watcher).or_default().insert(changed);
            self.dependents.entry(changed).or_default().insert(watcher);
            self.dirty.insert(watcher);
            self.mark_dependents_dirty(watcher);
        }
    }

    pub fn set_value(&mut self, key: CellKey, value: CellValue) {
        self.clear_formula_edges(key);
        self.clear_spill_for_anchor(key);
        if let Some(sheet) = self.workbook.sheet_mut(key.sheet) {
            sheet.set(key.coord, value);
        }
        self.attach_matching_range_watchers(key);
        self.mark_dependents_dirty(key);
        // Re-dirty any previously blocked spill anchors that might now fit.
        let blocked: Vec<CellKey> = self.spill_blocked.iter().copied().collect();
        for anchor in blocked {
            self.dirty.insert(anchor);
            self.mark_dependents_dirty(anchor);
        }
    }

    pub fn set_formula(
        &mut self,
        key: CellKey,
        formula: impl AsRef<str>,
    ) -> Result<(), ParseError> {
        let raw = formula.as_ref();
        let ast = match parse_formula(raw) {
            Ok(a) => a,
            Err(e) => {
                if has_special_higher_order_syntax(raw) {
                    Expr::Missing
                } else {
                    return Err(e);
                }
            }
        };
        self.clear_formula_edges(key);
        self.clear_spill_for_anchor(key);

        let is_volatile = ast_has_volatile(&ast);
        let mut refs = BTreeSet::new();
        let mut watched_ranges = Vec::new();
        collect_precedents(&ast, key.sheet, Some(key.coord), &self.workbook, &mut refs);
        collect_whole_col_ranges(&ast, key.sheet, &self.workbook, &mut watched_ranges);
        if !watched_ranges.is_empty() {
            // Register self-cycle when a whole-column formula lies inside its own watched range.
            if watched_ranges.iter().any(|&(sh, range)| {
                if sh != key.sheet {
                    return false;
                }
                let n = range.normalized();
                key.coord.row >= n.start_row
                    && key.coord.row <= n.end_row
                    && key.coord.col >= n.start_col
                    && key.coord.col <= n.end_col
            }) {
                refs.insert(key);
            }
            for &fk in self.formulas.keys() {
                if fk == key {
                    continue;
                }
                let hit = watched_ranges.iter().any(|&(sh, range)| {
                    if sh != fk.sheet {
                        return false;
                    }
                    let n = range.normalized();
                    fk.coord.row >= n.start_row
                        && fk.coord.row <= n.end_row
                        && fk.coord.col >= n.start_col
                        && fk.coord.col <= n.end_col
                });
                if hit {
                    refs.insert(fk);
                }
            }
            self.range_watchers.insert(key, watched_ranges);
        }

        for prec in &refs {
            self.dependents.entry(*prec).or_default().insert(key);
        }
        if !refs.is_empty() {
            self.precedents.insert(key, refs);
        }
        if is_volatile {
            self.volatile_cells.insert(key);
        }
        self.formulas.insert(
            key,
            FormulaEntry {
                raw: raw.to_owned(),
                ast,
                is_volatile,
            },
        );
        self.attach_matching_range_watchers(key);
        self.dirty.insert(key);
        self.mark_dependents_dirty(key);
        Ok(())
    }

    pub fn is_volatile(&self, key: CellKey) -> bool {
        self.formulas.get(&key).is_some_and(|e| e.is_volatile)
    }

    pub fn precedents(&self, key: CellKey) -> Vec<CellKey> {
        self.precedents
            .get(&key)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn dependents(&self, key: CellKey) -> Vec<CellKey> {
        self.dependents
            .get(&key)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn eval_count(&self, key: CellKey) -> usize {
        self.eval_counts.get(&key).copied().unwrap_or(0)
    }

    pub fn reset_eval_counts(&mut self) {
        self.eval_counts.clear();
        self.eval_durations_us.clear();
    }

    pub fn get_formula(&self, key: CellKey) -> Option<&str> {
        self.formulas.get(&key).map(|f| f.raw.as_str())
    }

    /// Computes performance & dependency metrics for a single cell.
    pub fn cell_metrics(&self, key: CellKey) -> CellMetrics {
        CellMetrics {
            key,
            cell_ref: key.coord.format_a1(),
            duration_us: self.eval_durations_us.get(&key).copied().unwrap_or(0),
            eval_count: self.eval_count(key),
            dependent_count: self.transitive_dependent_count(key),
            depth: self.precedent_depth(key),
            is_volatile: self.is_volatile(key),
        }
    }

    /// Returns the top-N recalc heatmap hotspots sorted by duration, dependent count, and depth.
    pub fn recalc_heatmap(&self, top_n: usize) -> Vec<CellMetrics> {
        let mut list: Vec<CellMetrics> = self
            .formulas
            .keys()
            .copied()
            .map(|k| self.cell_metrics(k))
            .collect();
        list.sort_by(|a, b| {
            b.duration_us
                .cmp(&a.duration_us)
                .then_with(|| b.dependent_count.cmp(&a.dependent_count))
                .then_with(|| b.depth.cmp(&a.depth))
                .then_with(|| a.key.cmp(&b.key))
        });
        list.truncate(top_n);
        list
    }

    fn transitive_dependent_count(&self, origin: CellKey) -> usize {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(origin);
        while let Some(cur) = queue.pop_front() {
            if let Some(deps) = self.dependents.get(&cur) {
                for &d in deps {
                    if d != origin && visited.insert(d) {
                        queue.push_back(d);
                    }
                }
            }
        }
        visited.len()
    }

    fn precedent_depth(&self, origin: CellKey) -> usize {
        let mut max_d = 0usize;
        let mut visited = BTreeSet::new();
        let mut stack = vec![(origin, 0usize)];
        while let Some((cur, d)) = stack.pop() {
            if d > max_d {
                max_d = d;
            }
            if !visited.insert(cur) {
                continue;
            }
            if let Some(precs) = self.precedents.get(&cur) {
                for &p in precs {
                    if !visited.contains(&p) {
                        stack.push((p, d + 1));
                    }
                }
            }
        }
        max_d
    }

    fn mark_volatile_dirty(&mut self) {
        let vols: Vec<CellKey> = self.volatile_cells.iter().copied().collect();
        for v in vols {
            self.dirty.insert(v);
            self.mark_dependents_dirty(v);
        }
    }

    pub fn recalculate_volatile(&mut self) -> CalcReport {
        self.mark_volatile_dirty();
        self.recalculate()
    }

    pub fn recalculate_volatile_with_handler(
        &mut self,
        handler: &dyn FunctionHandler,
    ) -> CalcReport {
        self.mark_volatile_dirty();
        self.recalculate_with_handler(handler)
    }

    pub fn set_date_system(&mut self, date_system: DateSystem) {
        self.workbook.date_system = date_system;
    }

    pub fn date_system(&self) -> DateSystem {
        self.workbook.date_system
    }

    pub fn recalculate(&mut self) -> CalcReport {
        self.recalculate_internal(None)
    }

    pub fn recalculate_with_handler(&mut self, handler: &dyn FunctionHandler) -> CalcReport {
        self.recalculate_internal(Some(handler))
    }

    /// Iterative Kahn topological wave evaluation (no recursion over dependency chains).
    fn recalculate_internal(&mut self, handler: Option<&dyn FunctionHandler>) -> CalcReport {
        let mut report = CalcReport::default();
        if self.dirty.is_empty() {
            return report;
        }

        let workset: BTreeSet<CellKey> = self
            .dirty
            .iter()
            .copied()
            .filter(|k| self.formulas.contains_key(k))
            .collect();
        self.dirty.clear();

        if workset.is_empty() {
            return report;
        }

        let mut indegree: BTreeMap<CellKey, usize> = BTreeMap::new();
        for &node in &workset {
            let deg = self
                .precedents
                .get(&node)
                .map_or(0, |ps| ps.iter().filter(|p| workset.contains(p)).count());
            indegree.insert(node, deg);
        }

        let mut wave: VecDeque<CellKey> = indegree
            .iter()
            .filter_map(|(&k, &d)| if d == 0 { Some(k) } else { None })
            .collect();
        let mut processed = BTreeSet::new();

        while let Some(node) = wave.pop_front() {
            self.evaluate_single_cell(node, handler);
            report.evaluated += 1;
            processed.insert(node);

            if let Some(deps) = self.dependents.get(&node) {
                for &dep in deps {
                    if !workset.contains(&dep) {
                        continue;
                    }
                    if let Some(d) = indegree.get_mut(&dep) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            wave.push_back(dep);
                        }
                    }
                }
            }
        }

        let remaining: Vec<CellKey> = workset
            .into_iter()
            .filter(|k| !processed.contains(k))
            .collect();

        if !remaining.is_empty() {
            if self.config.iterative {
                self.last_cycles.clear();
                for iter in 0..self.config.max_iter {
                    report.iterations_run = iter + 1;
                    let mut max_delta = 0.0_f64;
                    for &node in &remaining {
                        let old = self.get_value(node);
                        self.evaluate_single_cell(node, handler);
                        report.evaluated += 1;
                        let new = self.get_value(node);
                        match (&old, &new) {
                            (CellValue::Number(o), CellValue::Number(n)) => {
                                max_delta = max_delta.max((n - o).abs());
                            }
                            (_, CellValue::Number(n)) => {
                                max_delta = max_delta.max(n.abs());
                            }
                            _ => {}
                        }
                    }
                    if max_delta <= self.config.max_change {
                        break;
                    }
                }
            } else {
                let labels: Vec<String> = remaining
                    .iter()
                    .map(|k| {
                        let sheet_name = self
                            .workbook
                            .sheet(k.sheet)
                            .map_or("Sheet", |s| s.name.as_str());
                        format!("{sheet_name}!{}", k.coord.format_a1())
                    })
                    .collect();
                report.diagnostics.push(format!(
                    "circular reference detected while iterative calculation is disabled: {}",
                    labels.join(", ")
                ));
                self.last_cycles = remaining.clone();
                report.cycles = remaining;
            }
        } else {
            self.last_cycles.clear();
        }

        report
    }

    fn evaluate_single_cell(&mut self, key: CellKey, handler: Option<&dyn FunctionHandler>) {
        let (raw, ast) = match self.formulas.get(&key) {
            Some(entry) => (entry.raw.clone(), entry.ast.clone()),
            None => return,
        };
        *self.eval_counts.entry(key).or_insert(0) += 1;

        #[cfg(not(target_arch = "wasm32"))]
        let t0 = Instant::now();
        let val = {
            let ctx = GraphEvalCtx {
                workbook: &self.workbook,
                formulas: &self.formulas,
                hidden_rows: &self.hidden_rows,
                filter_hidden_rows: &self.filter_hidden_rows,
                spill_owned: &self.spill_owned,
                active_sheet: key.sheet,
                current: key.coord,
                handler,
                name_stack: RefCell::new(Vec::new()),
            };
            if has_special_higher_order_syntax(&raw) {
                if let Some(h) = handler {
                    let eval_sub = |sub: &str| match parse_formula(sub) {
                        Ok(sub_ast) => eval_arg_expr(&sub_ast, &ctx),
                        Err(_) => CellValue::Error(CellError::Value),
                    };
                    if let Some(v) = h.eval_special_formula(&raw, &eval_sub) {
                        v
                    } else {
                        eval_expr(&ast, &ctx)
                    }
                } else {
                    eval_expr(&ast, &ctx)
                }
            } else {
                eval_expr(&ast, &ctx)
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let elapsed_us = t0.elapsed().as_micros() as u64;
        #[cfg(target_arch = "wasm32")]
        let elapsed_us = 0u64;
        self.eval_durations_us.insert(key, elapsed_us);

        self.clear_spill_for_anchor(key);
        self.spill_blocked.remove(&key);

        if let Some(target) = self.cse_array_ranges.get(&key).copied() {
            self.apply_cse_array(key, target, val);
            return;
        }

        match val {
            CellValue::Array { rows, cols, values } if rows > 0 && cols > 0 => {
                self.apply_spill(key, rows, cols, values);
            }
            CellValue::Empty => {
                if let Some(sheet) = self.workbook.sheet_mut(key.sheet) {
                    sheet.set(key.coord, CellValue::Number(0.0));
                }
            }
            other => {
                if let Some(sheet) = self.workbook.sheet_mut(key.sheet) {
                    sheet.set(key.coord, other);
                }
            }
        }
    }

    fn apply_cse_array(&mut self, anchor: CellKey, target: CellRange1, val: CellValue) {
        let norm = target.normalized();
        let t_rows = norm.row_count() as usize;
        let t_cols = norm.col_count() as usize;
        let (v_rows, v_cols, vals): (usize, usize, Vec<CellValue>) = match val {
            CellValue::Array { rows, cols, values } if rows > 0 && cols > 0 => (rows, cols, values),
            scalar => (1, 1, vec![scalar]),
        };
        let mut owned = Vec::with_capacity(t_rows * t_cols);
        if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
            for r in 0..t_rows {
                for c in 0..t_cols {
                    let sr = if v_rows == 1 { 0 } else { r };
                    let sc = if v_cols == 1 { 0 } else { c };
                    let cell_val = if sr < v_rows && sc < v_cols {
                        vals.get(sr * v_cols + sc)
                            .cloned()
                            .unwrap_or(CellValue::Error(CellError::Na))
                    } else {
                        CellValue::Error(CellError::Na)
                    };
                    let Ok(coord) = CellCoord::new(
                        norm.start_row.get() + r as u32,
                        norm.start_col.get() + c as u32,
                    ) else {
                        continue;
                    };
                    sheet.set(coord, cell_val);
                    let k = CellKey::new(anchor.sheet, coord);
                    if k != anchor {
                        owned.push(k);
                        self.spill_owner.insert(k, anchor);
                    }
                }
            }
        }
        if !owned.is_empty() {
            self.spill_owned.insert(anchor, owned);
        }
    }

    fn apply_spill(&mut self, anchor: CellKey, rows: usize, cols: usize, values: Vec<CellValue>) {
        let end_row = anchor.coord.row.get() as usize + rows - 1;
        let end_col = anchor.coord.col.get() as usize + cols - 1;
        if end_row > MAX_ROWS as usize || end_col > MAX_COLS as usize {
            self.spill_blocked.insert(anchor);
            if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
                sheet.set(anchor.coord, CellValue::Error(CellError::Spill));
            }
            return;
        }

        // Check every target cell except the anchor for obstruction.
        for r in 0..rows {
            for c in 0..cols {
                if r == 0 && c == 0 {
                    continue;
                }
                let coord = match CellCoord::new(anchor.coord.row.get() + r as u32, anchor.coord.col.get() + c as u32) {
                    Ok(v) => v,
                    Err(_) => {
                        self.spill_blocked.insert(anchor);
                        if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
                            sheet.set(anchor.coord, CellValue::Error(CellError::Spill));
                        }
                        return;
                    }
                };
                if !self.get_value(CellKey::new(anchor.sheet, coord)).is_empty() {
                    self.spill_blocked.insert(anchor);
                    if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
                        sheet.set(anchor.coord, CellValue::Error(CellError::Spill));
                    }
                    return;
                }
            }
        }

        let mut owned = Vec::with_capacity(rows * cols);
        if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
            for r in 0..rows {
                for c in 0..cols {
                    let idx = r * cols + c;
                    let v = values.get(idx).cloned().unwrap_or(CellValue::Empty);
                    let Ok(coord) = CellCoord::new(
                        anchor.coord.row.get() + r as u32,
                        anchor.coord.col.get() + c as u32,
                    ) else {
                        continue;
                    };
                    sheet.set(coord, v);
                    if !(r == 0 && c == 0) {
                        let k = CellKey::new(anchor.sheet, coord);
                        owned.push(k);
                        self.spill_owner.insert(k, anchor);
                    }
                }
            }
        }
        if !owned.is_empty() {
            self.spill_owned.insert(anchor, owned);
        }
    }

    fn clear_spill_for_anchor(&mut self, anchor: CellKey) {
        if let Some(owned) = self.spill_owned.remove(&anchor)
            && let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
                for k in owned {
                    self.spill_owner.remove(&k);
                    sheet.set(k.coord, CellValue::Empty);
                }
            }
    }

    fn clear_formula_edges(&mut self, key: CellKey) {
        self.formulas.remove(&key);
        self.cse_array_ranges.remove(&key);
        self.volatile_cells.remove(&key);
        self.range_watchers.remove(&key);
        if let Some(old_precs) = self.precedents.remove(&key) {
            for prec in old_precs {
                if let Some(deps) = self.dependents.get_mut(&prec) {
                    deps.remove(&key);
                    if deps.is_empty() {
                        self.dependents.remove(&prec);
                    }
                }
            }
        }
    }

    fn mark_dependents_dirty(&mut self, root: CellKey) {
        let mut queue = VecDeque::new();
        let mut visited = BTreeSet::new();
        queue.push_back(root);
        while let Some(curr) = queue.pop_front() {
            if let Some(deps) = self.dependents.get(&curr) {
                for &dep in deps {
                    if visited.insert(dep) {
                        self.dirty.insert(dep);
                        queue.push_back(dep);
                    }
                }
            }
        }
    }
}

fn ast_has_name(expr: &Expr) -> bool {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::Name { .. } => return true,
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::Binary { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expr::FuncCall { args, .. } => stack.extend(args.iter()),
            Expr::Array(rows) => {
                for r in rows {
                    stack.extend(r.iter());
                }
            }
            _ => {}
        }
    }
    false
}

fn ast_has_subtotal(expr: &Expr) -> bool {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::FuncCall { name, args } => {
                if name.eq_ignore_ascii_case("SUBTOTAL")
                    || name.eq_ignore_ascii_case("AGGREGATE")
                    || name.eq_ignore_ascii_case("_XLFN.AGGREGATE")
                {
                    return true;
                }
                stack.extend(args.iter());
            }
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::Binary { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expr::Array(rows) => {
                for r in rows {
                    stack.extend(r.iter());
                }
            }
            _ => {}
        }
    }
    false
}

fn ast_has_structured_ref(expr: &Expr) -> bool {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::StructuredRef { .. } => return true,
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::Binary { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expr::FuncCall { args, .. } => {
                for a in args {
                    stack.push(a);
                }
            }
            Expr::Array(rows) => {
                for r in rows {
                    for e in r {
                        stack.push(e);
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn ast_has_volatile(expr: &Expr) -> bool {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::FuncCall { name, args } => {
                if VOLATILE_FUNCTIONS.iter().any(|v| name.eq_ignore_ascii_case(v)) {
                    return true;
                }
                for a in args {
                    stack.push(a);
                }
            }
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::Binary { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expr::Array(rows) => {
                for r in rows {
                    for e in r {
                        stack.push(e);
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn has_special_higher_order_syntax(raw: &str) -> bool {
    let upper = raw.to_ascii_uppercase();
    const MARKERS: [&str; 10] = [
        "LET(",
        "LAMBDA(",
        "MAP(",
        "REDUCE(",
        "SCAN(",
        "BYROW(",
        "BYCOL(",
        "MAKEARRAY(",
        "GROUPBY(",
        "PIVOTBY(",
    ];
    MARKERS.iter().any(|m| upper.contains(m))
}

fn parse_whole_row_range(
    left: &Expr,
    right: &Expr,
    active_sheet: usize,
    wb: &Workbook,
) -> Option<(usize, CellRange1)> {
    fn endpoint(e: &Expr) -> Option<(&Option<SheetPrefix>, Row1)> {
        match e {
            Expr::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= 1.0
                    && *n <= f64::from(MAX_ROWS) =>
            {
                Some((&None, Row1::new(*n as u32).ok()?))
            }
            Expr::Name { sheet, name } => Some((sheet, parse_whole_row_ref(name)?)),
            _ => None,
        }
    }
    let (ls, lr) = endpoint(left)?;
    let (_, rr) = endpoint(right)?;
    let target = match ls {
        None => Some(active_sheet),
        Some(SheetPrefix::Single(name)) => wb.find_sheet(name),
        Some(SheetPrefix::Range3D { .. }) => None,
    }?;
    Some((target, CellRange1::new(lr, Col1::MIN, rr, Col1::MAX)))
}

fn collect_whole_col_ranges(
    expr: &Expr,
    active_sheet: usize,
    wb: &Workbook,
    out: &mut Vec<(usize, CellRange1)>,
) {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::Binary { op, left, right } => {
                if matches!(op, BinaryOp::Range) {
                    if let (
                        Expr::Name {
                            sheet: ls,
                            name: ln,
                        },
                        Expr::Name { name: rn, .. },
                    ) = (left.as_ref(), right.as_ref())
                        && let (Some(lc), Some(rc)) =
                            (parse_whole_col_ref(ln), parse_whole_col_ref(rn))
                    {
                        let target = match ls {
                            None => Some(active_sheet),
                            Some(SheetPrefix::Single(name)) => wb.find_sheet(name),
                            Some(SheetPrefix::Range3D { .. }) => None,
                        };
                        if let Some(sh_idx) = target {
                            out.push((sh_idx, CellRange1::new(Row1::MIN, lc, Row1::MAX, rc)));
                        }
                        continue;
                    }
                    if let Some(pair) = parse_whole_row_range(left, right, active_sheet, wb) {
                        out.push(pair);
                        continue;
                    }
                }
                stack.push(left);
                stack.push(right);
            }
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::FuncCall { args, .. } => {
                for a in args {
                    stack.push(a);
                }
            }
            Expr::Array(rows) => {
                for r in rows {
                    for e in r {
                        stack.push(e);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_precedents(
    expr: &Expr,
    active_sheet: usize,
    current_cell: Option<CellCoord>,
    wb: &Workbook,
    out: &mut BTreeSet<CellKey>,
) {
    let mut visited_names = BTreeSet::new();
    collect_precedents_inner(expr, active_sheet, current_cell, wb, &mut visited_names, out);
}

fn collect_precedents_inner(
    expr: &Expr,
    active_sheet: usize,
    current_cell: Option<CellCoord>,
    wb: &Workbook,
    visited_names: &mut BTreeSet<String>,
    out: &mut BTreeSet<CellKey>,
) {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            Expr::CellRef { sheet, cell } => {
                let target = match sheet {
                    None => Some(active_sheet),
                    Some(SheetPrefix::Single(name)) => wb.find_sheet(name),
                    Some(SheetPrefix::Range3D { .. }) => None,
                };
                if let Some(s) = target {
                    out.insert(CellKey::new(s, cell.coord));
                }
            }
            Expr::Name { sheet, name } => {
                let target_sheet = match sheet {
                    None => Some(active_sheet),
                    Some(SheetPrefix::Single(s)) => wb.find_sheet(s),
                    Some(SheetPrefix::Range3D { .. }) => None,
                };
                let key = name.trim().to_ascii_lowercase();
                if let Some(s) = target_sheet
                    && visited_names.insert(key)
                        && let Some(def) = wb.resolve_name(name, s) {
                            let body = def.refers_to.trim().trim_start_matches('=');
                            if let Ok(ast) = parse_formula(body) {
                                collect_precedents_inner(
                                    &ast,
                                    s,
                                    current_cell,
                                    wb,
                                    visited_names,
                                    out,
                                );
                            }
                        }
            }
            Expr::StructuredRef { table, specifier } => {
                if let Some((sh, range)) =
                    wb.resolve_structured_ref(active_sheet, table.as_deref(), specifier, current_cell)
                {
                    let norm = range.normalized();
                    if u64::from(norm.row_count()) * u64::from(norm.col_count()) <= 50_000 {
                        for r in norm.start_row.get()..=norm.end_row.get() {
                            for c in norm.start_col.get()..=norm.end_col.get() {
                                if let Ok(coord) = CellCoord::new(r, c) {
                                    out.insert(CellKey::new(sh, coord));
                                }
                            }
                        }
                    }
                }
            }
            Expr::Unary { expr, .. } => stack.push(expr),
            Expr::Binary { op, left, right } => {
                if matches!(op, BinaryOp::Range) {
                    if let (
                        Expr::Name {
                            sheet: ls,
                            name: ln,
                        },
                        Expr::Name { name: rn, .. },
                    ) = (left.as_ref(), right.as_ref())
                        && let (Some(lc), Some(rc)) =
                            (parse_whole_col_ref(ln), parse_whole_col_ref(rn))
                    {
                        let target = match ls {
                            None => Some(active_sheet),
                            Some(SheetPrefix::Single(name)) => wb.find_sheet(name),
                            Some(SheetPrefix::Range3D { .. }) => None,
                        };
                        if let Some(sh_idx) = target {
                            let range = CellRange1::new(Row1::MIN, lc, Row1::MAX, rc);
                            if let Some(sh) = wb.sheet(sh_idx) {
                                for (coord, _) in sh.cells_in_range(range) {
                                    out.insert(CellKey::new(sh_idx, coord));
                                }
                            }
                        }
                        continue;
                    }
                    if let Some((sh_idx, range)) =
                        parse_whole_row_range(left, right, active_sheet, wb)
                    {
                        if let Some(sh) = wb.sheet(sh_idx) {
                            for (coord, _) in sh.cells_in_range(range) {
                                out.insert(CellKey::new(sh_idx, coord));
                            }
                        }
                        continue;
                    }
                }
                stack.push(left);
                stack.push(right);
            }
            Expr::FuncCall { args, .. } => {
                for a in args {
                    stack.push(a);
                }
            }
            Expr::Array(rows) => {
                for r in rows {
                    for e in r {
                        stack.push(e);
                    }
                }
            }
            _ => {}
        }
    }
}
