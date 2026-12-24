#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use engine_core::{CellCoord, CellError, CellValue, DateSystem, Workbook, MAX_COLS, MAX_ROWS};
use formula_parser::{parse_formula, Expr, ParseError, SheetPrefix};

use crate::eval::{eval_expr, EvalContext};

/// Built-in volatile functions (ASCII case-insensitive).
pub const VOLATILE_FUNCTIONS: &[&str] = &[
    "NOW",
    "TODAY",
    "RAND",
    "RANDBETWEEN",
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
}

#[derive(Debug, Clone)]
struct FormulaEntry {
    ast: Expr,
    is_volatile: bool,
}

pub struct CalcEngine {
    pub config: CalcConfig,
    workbook: Workbook,
    formulas: BTreeMap<CellKey, FormulaEntry>,
    precedents: BTreeMap<CellKey, BTreeSet<CellKey>>,
    dependents: BTreeMap<CellKey, BTreeSet<CellKey>>,
    dirty: BTreeSet<CellKey>,
    volatile_cells: BTreeSet<CellKey>,
    eval_counts: BTreeMap<CellKey, usize>,
    spill_owned: BTreeMap<CellKey, Vec<CellKey>>,
    spill_owner: BTreeMap<CellKey, CellKey>,
    spill_blocked: BTreeSet<CellKey>,
}

struct GraphEvalCtx<'a> {
    workbook: &'a Workbook,
    active_sheet: usize,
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
}

impl CalcEngine {
    pub fn new(config: CalcConfig) -> Self {
        Self {
            config,
            workbook: Workbook::new(DateSystem::Date1900),
            formulas: BTreeMap::new(),
            precedents: BTreeMap::new(),
            dependents: BTreeMap::new(),
            dirty: BTreeSet::new(),
            volatile_cells: BTreeSet::new(),
            eval_counts: BTreeMap::new(),
            spill_owned: BTreeMap::new(),
            spill_owner: BTreeMap::new(),
            spill_blocked: BTreeSet::new(),
        }
    }

    pub fn add_sheet(&mut self, name: impl Into<String>) -> Result<usize, String> {
        self.workbook.add_sheet(name)
    }

    pub fn get_value(&self, key: CellKey) -> CellValue {
        self.workbook
            .sheet(key.sheet)
            .map_or(CellValue::Empty, |s| s.get(key.coord))
    }

    pub fn set_value(&mut self, key: CellKey, value: CellValue) {
        self.clear_formula_edges(key);
        self.clear_spill_for_anchor(key);
        if let Some(sheet) = self.workbook.sheet_mut(key.sheet) {
            sheet.set(key.coord, value);
        }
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
        let ast = parse_formula(formula.as_ref())?;
        self.clear_formula_edges(key);
        self.clear_spill_for_anchor(key);

        let is_volatile = ast_has_volatile(&ast);
        let mut refs = BTreeSet::new();
        collect_precedents(&ast, key.sheet, &self.workbook, &mut refs);

        for prec in &refs {
            self.dependents.entry(*prec).or_default().insert(key);
        }
        if !refs.is_empty() {
            self.precedents.insert(key, refs);
        }
        if is_volatile {
            self.volatile_cells.insert(key);
        }
        self.formulas.insert(key, FormulaEntry { ast, is_volatile });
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
    }

    pub fn recalculate_volatile(&mut self) -> CalcReport {
        let vols: Vec<CellKey> = self.volatile_cells.iter().copied().collect();
        for v in vols {
            self.dirty.insert(v);
            self.mark_dependents_dirty(v);
        }
        self.recalculate()
    }

    /// Iterative Kahn topological wave evaluation (no recursion over dependency chains).
    pub fn recalculate(&mut self) -> CalcReport {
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
            self.evaluate_single_cell(node);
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
                for iter in 0..self.config.max_iter {
                    report.iterations_run = iter + 1;
                    let mut max_delta = 0.0_f64;
                    for &node in &remaining {
                        let old = self.get_value(node);
                        self.evaluate_single_cell(node);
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
                report.cycles = remaining;
            }
        }

        report
    }

    fn evaluate_single_cell(&mut self, key: CellKey) {
        let ast = match self.formulas.get(&key) {
            Some(entry) => entry.ast.clone(),
            None => return,
        };
        *self.eval_counts.entry(key).or_insert(0) += 1;

        let val = {
            let ctx = GraphEvalCtx {
                workbook: &self.workbook,
                active_sheet: key.sheet,
            };
            eval_expr(&ast, &ctx)
        };

        self.clear_spill_for_anchor(key);
        self.spill_blocked.remove(&key);

        match val {
            CellValue::Array { rows, cols, values } if rows > 0 && cols > 0 => {
                self.apply_spill(key, rows, cols, values);
            }
            other => {
                if let Some(sheet) = self.workbook.sheet_mut(key.sheet) {
                    sheet.set(key.coord, other);
                }
            }
        }
    }

    fn apply_spill(&mut self, anchor: CellKey, rows: usize, cols: usize, values: Vec<CellValue>) {
        let end_row = anchor.coord.row as usize + rows - 1;
        let end_col = anchor.coord.col as usize + cols - 1;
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
                let coord = match CellCoord::new(anchor.coord.row + r as u32, anchor.coord.col + c as u32) {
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
                    let coord = CellCoord {
                        row: anchor.coord.row + r as u32,
                        col: anchor.coord.col + c as u32,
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
        if let Some(owned) = self.spill_owned.remove(&anchor) {
            if let Some(sheet) = self.workbook.sheet_mut(anchor.sheet) {
                for k in owned {
                    self.spill_owner.remove(&k);
                    sheet.set(k.coord, CellValue::Empty);
                }
            }
        }
    }

    fn clear_formula_edges(&mut self, key: CellKey) {
        self.formulas.remove(&key);
        self.volatile_cells.remove(&key);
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

fn collect_precedents(expr: &Expr, active_sheet: usize, wb: &Workbook, out: &mut BTreeSet<CellKey>) {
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
}
