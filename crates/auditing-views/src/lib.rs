#![forbid(unsafe_code)]

//! ClearGrid `auditing-views`: precedents/dependents, Show Formulas, Watch Window, error flags, freeze panes, status aggregates.

pub mod risk_xray;
pub mod stepper;
pub mod xray;
pub use risk_xray::{
    audit_workbook_risk, audit_workbook_risk_with_errors, RiskBaseline, RiskBaselineEntry,
    RiskFinding, RiskReport, RiskSeverity, RiskSheetInput, RISK_BASELINE_VERSION,
};
pub use stepper::{evaluate_formula_steps, EvalStep};
pub use xray::{xray_trace_formula, XRayNode, XRayTrace};

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Cycle-safe directed auditing graph for precedents and dependents.
#[derive(Debug, Default, Clone)]
pub struct DependencyAudit {
    precedents: BTreeMap<String, BTreeSet<String>>,
    dependents: BTreeMap<String, BTreeSet<String>>,
}

impl DependencyAudit {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers that `dependent` references `precedent`.
    pub fn add_edge(&mut self, dependent: &str, precedent: &str) {
        self.precedents
            .entry(dependent.to_owned())
            .or_default()
            .insert(precedent.to_owned());
        self.dependents
            .entry(precedent.to_owned())
            .or_default()
            .insert(dependent.to_owned());
    }

    pub fn direct_precedents(&self, cell: &str) -> Vec<String> {
        self.precedents
            .get(cell)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn direct_dependents(&self, cell: &str) -> Vec<String> {
        self.dependents
            .get(cell)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn all_precedents(&self, cell: &str) -> Vec<String> {
        bfs_closure(&self.precedents, cell)
    }

    pub fn all_dependents(&self, cell: &str) -> Vec<String> {
        bfs_closure(&self.dependents, cell)
    }
}

fn bfs_closure(adj: &BTreeMap<String, BTreeSet<String>>, origin: &str) -> Vec<String> {
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    if let Some(neighbors) = adj.get(origin) {
        for n in neighbors {
            if n != origin && visited.insert(n.clone()) {
                queue.push_back(n.clone());
            }
        }
    }
    while let Some(cur) = queue.pop_front() {
        if let Some(neighbors) = adj.get(&cur) {
            for n in neighbors {
                if n != origin && visited.insert(n.clone()) {
                    queue.push_back(n.clone());
                }
            }
        }
    }
    visited.into_iter().collect()
}

/// Returns raw formula text when `show_formulas` is active and a formula exists; else `display_value`.
pub fn display_cell_content<'a>(
    show_formulas: bool,
    formula: &'a str,
    display_value: &'a str,
) -> &'a str {
    if show_formulas && !formula.is_empty() {
        formula
    } else {
        display_value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEntry {
    pub cell: String,
    pub formula: String,
    pub value: String,
}

#[derive(Debug, Default, Clone)]
pub struct WatchWindow {
    entries: BTreeMap<String, WatchEntry>,
}

impl WatchWindow {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, cell: &str, formula: &str, value: &str) {
        self.entries.insert(
            cell.to_owned(),
            WatchEntry {
                cell: cell.to_owned(),
                formula: formula.to_owned(),
                value: value.to_owned(),
            },
        );
    }

    pub fn update(&mut self, cell: &str, formula: &str, value: &str) {
        if let Some(entry) = self.entries.get_mut(cell) {
            entry.formula = formula.to_owned();
            entry.value = value.to_owned();
        }
    }

    pub fn remove(&mut self, cell: &str) {
        self.entries.remove(cell);
    }

    pub fn get(&self, cell: &str) -> Option<&WatchEntry> {
        self.entries.get(cell)
    }

    pub fn list(&self) -> Vec<&WatchEntry> {
        self.entries.values().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditCellKind {
    Empty,
    Number,
    Text,
    Bool,
    Error,
}

impl AuditCellKind {
    pub fn parse(s: &str) -> Self {
        match s {
            "number" => Self::Number,
            "text" => Self::Text,
            "bool" => Self::Bool,
            "error" => Self::Error,
            _ => Self::Empty,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditFlag {
    FormulaError,
    NumberStoredAsText,
    UnlockedFormula,
}

impl AuditFlag {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FormulaError => "FormulaError",
            Self::NumberStoredAsText => "NumberStoredAsText",
            Self::UnlockedFormula => "UnlockedFormula",
        }
    }
}

pub fn check_cell_flags(
    kind: AuditCellKind,
    value: &str,
    has_formula: bool,
    cell_locked: bool,
    sheet_protected: bool,
) -> Vec<AuditFlag> {
    let mut flags = Vec::new();
    if kind == AuditCellKind::Error {
        flags.push(AuditFlag::FormulaError);
    }
    if kind == AuditCellKind::Text {
        let trimmed = value.trim();
        if !trimmed.is_empty() && trimmed.parse::<f64>().is_ok_and(|n| n.is_finite()) {
            flags.push(AuditFlag::NumberStoredAsText);
        }
    }
    if has_formula && sheet_protected && !cell_locked {
        flags.push(AuditFlag::UnlockedFormula);
    }
    flags
}

/// Clamps zoom percentage to `[10, 400]`.
pub fn clamp_zoom(percent: u32) -> u32 {
    percent.clamp(10, 400)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneQuadrant {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PaneQuadrant {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopLeft => "TopLeft",
            Self::TopRight => "TopRight",
            Self::BottomLeft => "BottomLeft",
            Self::BottomRight => "BottomRight",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FreezePane {
    pub rows: u32,
    pub cols: u32,
}

impl FreezePane {
    /// Classifies a 1-indexed `(row, col)` cell relative to frozen row/col split.
    pub fn quadrant(self, row: u32, col: u32) -> PaneQuadrant {
        let top = row <= self.rows;
        let left = col <= self.cols;
        match (top, left) {
            (true, true) => PaneQuadrant::TopLeft,
            (true, false) => PaneQuadrant::TopRight,
            (false, true) => PaneQuadrant::BottomLeft,
            (false, false) => PaneQuadrant::BottomRight,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomView {
    pub name: String,
    pub zoom: u32,
    pub show_formulas: bool,
    pub freeze: FreezePane,
    pub show_gridlines: bool,
}

impl CustomView {
    pub fn new(
        name: impl Into<String>,
        zoom: u32,
        show_formulas: bool,
        freeze: FreezePane,
        show_gridlines: bool,
    ) -> Self {
        Self {
            name: name.into(),
            zoom: clamp_zoom(zoom),
            show_formulas,
            freeze,
            show_gridlines,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatusItem {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatusAggregates {
    pub count: usize,
    pub numerical_count: usize,
    pub sum: Option<f64>,
    pub average: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

pub fn compute_status_aggregates(items: &[StatusItem]) -> StatusAggregates {
    let mut count = 0usize;
    let mut numerical_count = 0usize;
    let mut sum = 0.0_f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;

    for item in items {
        match item {
            StatusItem::Empty => {}
            StatusItem::Number(n) => {
                count += 1;
                if n.is_finite() {
                    numerical_count += 1;
                    sum += *n;
                    if *n < min {
                        min = *n;
                    }
                    if *n > max {
                        max = *n;
                    }
                }
            }
            StatusItem::Text(_) | StatusItem::Bool(_) | StatusItem::Error(_) => {
                count += 1;
            }
        }
    }

    if numerical_count == 0 {
        StatusAggregates {
            count,
            numerical_count: 0,
            sum: None,
            average: None,
            min: None,
            max: None,
        }
    } else {
        StatusAggregates {
            count,
            numerical_count,
            sum: Some(sum),
            average: Some(sum / numerical_count as f64),
            min: Some(min),
            max: Some(max),
        }
    }
}
