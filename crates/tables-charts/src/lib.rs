#![forbid(unsafe_code)]

//! ClearGrid `tables-charts`: structured tables, AutoFilter, Data Validation, CondFmt, Pivot Tables, Slicers, Sparklines, Chart Axes.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDef {
    pub name: String,
    pub start_row: u32,
    pub end_row: u32,
    pub headers: Vec<String>,
}

impl TableDef {
    pub fn new(name: impl Into<String>, start_row: u32, end_row: u32, headers: Vec<&str>) -> Self {
        Self {
            name: name.into(),
            start_row,
            end_row,
            headers: headers.into_iter().map(str::to_owned).collect(),
        }
    }

    pub fn column_index(&self, header: &str) -> Option<usize> {
        self.headers.iter().position(|h| h.eq_ignore_ascii_case(header))
    }

    pub fn data_row_count(&self) -> u32 {
        self.end_row.saturating_sub(self.start_row)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilterPredicate {
    NumGt(f64),
    NumGe(f64),
    NumLt(f64),
    NumLe(f64),
    NumEq(f64),
    TextEquals(String),
    TextContains(String),
    InList(Vec<String>),
}

pub fn filter_rows(values: &[&str], pred: &FilterPredicate) -> Vec<usize> {
    let mut hits = Vec::new();
    for (idx, &raw) in values.iter().enumerate() {
        let ok = match pred {
            FilterPredicate::NumGt(t) => raw.trim().parse::<f64>().is_ok_and(|n| n > *t),
            FilterPredicate::NumGe(t) => raw.trim().parse::<f64>().is_ok_and(|n| n >= *t),
            FilterPredicate::NumLt(t) => raw.trim().parse::<f64>().is_ok_and(|n| n < *t),
            FilterPredicate::NumLe(t) => raw.trim().parse::<f64>().is_ok_and(|n| n <= *t),
            FilterPredicate::NumEq(t) => raw.trim().parse::<f64>().is_ok_and(|n| n == *t),
            FilterPredicate::TextEquals(s) => raw.eq_ignore_ascii_case(s),
            FilterPredicate::TextContains(s) => {
                raw.to_ascii_lowercase().contains(&s.to_ascii_lowercase())
            }
            FilterPredicate::InList(list) => list.iter().any(|x| x == raw),
        };
        if ok {
            hits.push(idx);
        }
    }
    hits
}

#[derive(Debug, Clone, PartialEq)]
pub enum ValidationRule {
    WholeNumber { min: i64, max: i64 },
    Decimal { min: f64, max: f64 },
    List(Vec<String>),
    TextLength { min: usize, max: usize },
}

pub fn validate_cell(rule: &ValidationRule, value: &str) -> bool {
    match rule {
        ValidationRule::WholeNumber { min, max } => {
            value.trim().parse::<i64>().is_ok_and(|n| n >= *min && n <= *max)
        }
        ValidationRule::Decimal { min, max } => value
            .trim()
            .parse::<f64>()
            .is_ok_and(|n| n.is_finite() && n >= *min && n <= *max),
        ValidationRule::List(items) => items.iter().any(|x| x == value),
        ValidationRule::TextLength { min, max } => {
            let len = value.chars().count();
            len >= *min && len <= *max
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CondPredicate {
    GreaterThan(f64),
    LessThan(f64),
    Between(f64, f64),
    EqualText(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CondRule {
    pub priority: u32,
    pub stop_if_true: bool,
    pub dxf_id: u32,
    pub pred: CondPredicate,
}

/// Evaluates conditional formatting rules in ascending `priority` order, honoring `stop_if_true`.
pub fn eval_cond_rules(rules: &[CondRule], cell_value: &str) -> Vec<u32> {
    let mut ordered: Vec<&CondRule> = rules.iter().collect();
    ordered.sort_by_key(|r| r.priority);
    let mut matched = Vec::new();
    for rule in ordered {
        let hit = match &rule.pred {
            CondPredicate::GreaterThan(t) => cell_value.trim().parse::<f64>().is_ok_and(|n| n > *t),
            CondPredicate::LessThan(t) => cell_value.trim().parse::<f64>().is_ok_and(|n| n < *t),
            CondPredicate::Between(lo, hi) => {
                cell_value.trim().parse::<f64>().is_ok_and(|n| n >= *lo && n <= *hi)
            }
            CondPredicate::EqualText(s) => cell_value.eq_ignore_ascii_case(s),
        };
        if hit {
            matched.push(rule.dxf_id);
            if rule.stop_if_true {
                break;
            }
        }
    }
    matched
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PivotAgg {
    Sum,
    Count,
    Average,
    Min,
    Max,
}

pub fn pivot_aggregate(rows: &[(&str, f64)], agg: PivotAgg) -> Vec<(String, f64)> {
    let mut groups: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for &(key, val) in rows {
        groups.entry(key.to_owned()).or_default().push(val);
    }
    groups
        .into_iter()
        .map(|(k, vals)| {
            let v = match agg {
                PivotAgg::Sum => vals.iter().sum(),
                PivotAgg::Count => vals.len() as f64,
                PivotAgg::Average => vals.iter().sum::<f64>() / vals.len() as f64,
                PivotAgg::Min => vals.iter().copied().fold(f64::INFINITY, f64::min),
                PivotAgg::Max => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            };
            (k, v)
        })
        .collect()
}

#[derive(Debug, Default, Clone)]
pub struct Slicer {
    selected: BTreeSet<String>,
}

impl Slicer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn select(&mut self, value: &str) {
        self.selected.insert(value.to_owned());
    }

    pub fn matches(&self, value: &str) -> bool {
        self.selected.is_empty() || self.selected.contains(value)
    }
}

/// Normalizes a numeric series into `[0.0, 1.0]` for sparkline bars/lines.
pub fn sparkline_normalize(values: &[f64]) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = max - min;
    if span == 0.0 || !span.is_finite() {
        return vec![0.5; values.len()];
    }
    values.iter().map(|v| (v - min) / span).collect()
}

/// Returns `(axis_min, axis_max)` with non-zero span guard for flat series.
pub fn chart_axis_bounds(values: &[f64]) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut seen = false;
    for &v in values {
        if v.is_finite() {
            seen = true;
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
        }
    }
    if !seen {
        return None;
    }
    if min == max {
        Some((min - 1.0, max + 1.0))
    } else {
        Some((min, max))
    }
}
