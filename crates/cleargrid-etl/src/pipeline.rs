#![forbid(unsafe_code)]

//! Lazy relational ETL pipeline (`QueryPlan`) inspired by Power Query M.

use std::collections::{BTreeMap, HashSet};

use engine_core::CellValue;

use crate::table::DataTable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtlError {
    ColumnNotFound(String),
    TypeMismatch(String),
}

impl std::fmt::Display for EtlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ColumnNotFound(c) => write!(f, "column not found: '{c}'"),
            Self::TypeMismatch(m) => write!(f, "type mismatch: {m}"),
        }
    }
}

impl std::error::Error for EtlError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggFn {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Predicate {
    Eq { col: String, val: CellValue },
    Neq { col: String, val: CellValue },
    Gt { col: String, val: f64 },
    Gte { col: String, val: f64 },
    Lt { col: String, val: f64 },
    Lte { col: String, val: f64 },
    Contains { col: String, substr: String },
    StartsWith { col: String, prefix: String },
    IsNull { col: String },
    Not(Box<Predicate>),
    And(Box<Predicate>, Box<Predicate>),
    Or(Box<Predicate>, Box<Predicate>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowExpr {
    Const(CellValue),
    Col(String),
    Add(Box<RowExpr>, Box<RowExpr>),
    Sub(Box<RowExpr>, Box<RowExpr>),
    Mul(Box<RowExpr>, Box<RowExpr>),
    Div(Box<RowExpr>, Box<RowExpr>),
    Concat(Box<RowExpr>, Box<RowExpr>),
    Upper(Box<RowExpr>),
    Lower(Box<RowExpr>),
    Trim(Box<RowExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    SelectColumns(Vec<String>),
    RenameColumn { from: String, to: String },
    FilterRows(Predicate),
    AddColumn { name: String, expr: RowExpr },
    SortBy { column: String, descending: bool },
    GroupBy { key_col: String, value_col: String, agg: AggFn, out_col: String },
    Join { right: DataTable, left_key: String, right_key: String, kind: JoinKind },
    Distinct,
    Skip(usize),
    Take(usize),
}

/// Lazy query builder: steps are only evaluated when [`QueryPlan::collect`] is called.
#[derive(Debug, Clone)]
pub struct QueryPlan {
    source: DataTable,
    steps: Vec<Step>,
}

impl QueryPlan {
    pub fn from_table(source: DataTable) -> Self {
        Self { source, steps: Vec::new() }
    }

    pub fn from_csv(csv: &str) -> Self {
        Self::from_table(DataTable::from_csv(csv))
    }

    pub fn push(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    pub fn select_columns(self, cols: Vec<String>) -> Self {
        self.push(Step::SelectColumns(cols))
    }

    pub fn rename_column(self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.push(Step::RenameColumn { from: from.into(), to: to.into() })
    }

    pub fn filter(self, pred: Predicate) -> Self {
        self.push(Step::FilterRows(pred))
    }

    pub fn add_column(self, name: impl Into<String>, expr: RowExpr) -> Self {
        self.push(Step::AddColumn { name: name.into(), expr })
    }

    pub fn sort_by(self, column: impl Into<String>, descending: bool) -> Self {
        self.push(Step::SortBy { column: column.into(), descending })
    }

    pub fn group_by(
        self,
        key_col: impl Into<String>,
        value_col: impl Into<String>,
        agg: AggFn,
        out_col: impl Into<String>,
    ) -> Self {
        self.push(Step::GroupBy {
            key_col: key_col.into(),
            value_col: value_col.into(),
            agg,
            out_col: out_col.into(),
        })
    }

    pub fn join(
        self,
        right: DataTable,
        left_key: impl Into<String>,
        right_key: impl Into<String>,
        kind: JoinKind,
    ) -> Self {
        self.push(Step::Join {
            right,
            left_key: left_key.into(),
            right_key: right_key.into(),
            kind,
        })
    }

    pub fn distinct(self) -> Self {
        self.push(Step::Distinct)
    }

    pub fn skip(self, n: usize) -> Self {
        self.push(Step::Skip(n))
    }

    pub fn take(self, n: usize) -> Self {
        self.push(Step::Take(n))
    }

    /// Returns a human-readable list of deferred steps in this lazy plan.
    pub fn plan_explain(&self) -> Vec<String> {
        let mut out = vec![format!("Source({} cols, {} rows)", self.source.columns.len(), self.source.rows.len())];
        for s in &self.steps {
            let label = match s {
                Step::SelectColumns(c) => format!("SelectColumns({})", c.join(", ")),
                Step::RenameColumn { from, to } => format!("RenameColumn({from} -> {to})"),
                Step::FilterRows(_) => "FilterRows(...)".into(),
                Step::AddColumn { name, .. } => format!("AddColumn({name})"),
                Step::SortBy { column, descending } => {
                    format!("SortBy({column}, {})", if *descending { "DESC" } else { "ASC" })
                }
                Step::GroupBy { key_col, value_col, agg, out_col } => {
                    format!("GroupBy({key_col}, {agg:?}({value_col}) AS {out_col})")
                }
                Step::Join { left_key, right_key, kind, .. } => {
                    format!("Join({kind:?}, {left_key}={right_key})")
                }
                Step::Distinct => "Distinct".into(),
                Step::Skip(n) => format!("Skip({n})"),
                Step::Take(n) => format!("Take({n})"),
            };
            out.push(label);
        }
        out
    }

    /// Materializes the lazy plan into a [`DataTable`].
    pub fn collect(self) -> Result<DataTable, EtlError> {
        let mut table = self.source;
        for step in self.steps {
            table = apply_step(table, step)?;
        }
        Ok(table)
    }
}

fn apply_step(mut table: DataTable, step: Step) -> Result<DataTable, EtlError> {
    match step {
        Step::SelectColumns(cols) => {
            let mut idxs = Vec::with_capacity(cols.len());
            for c in &cols {
                let idx = table.col_index(c).ok_or_else(|| EtlError::ColumnNotFound(c.clone()))?;
                idxs.push(idx);
            }
            let new_rows = table
                .rows
                .into_iter()
                .map(|r| idxs.iter().map(|&i| r.get(i).cloned().unwrap_or(CellValue::Empty)).collect())
                .collect();
            Ok(DataTable::new(cols, new_rows))
        }
        Step::RenameColumn { from, to } => {
            let idx = table.col_index(&from).ok_or(EtlError::ColumnNotFound(from))?;
            table.columns[idx] = to;
            Ok(table)
        }
        Step::FilterRows(pred) => {
            let rows = std::mem::take(&mut table.rows);
            let mut kept = Vec::new();
            for row in rows {
                if eval_pred(&pred, &table, &row)? {
                    kept.push(row);
                }
            }
            table.rows = kept;
            Ok(table)
        }
        Step::AddColumn { name, expr } => {
            let mut new_vals = Vec::with_capacity(table.rows.len());
            for row in &table.rows {
                new_vals.push(eval_row_expr(&expr, &table, row)?);
            }
            table.columns.push(name);
            for (row, v) in table.rows.iter_mut().zip(new_vals) {
                row.push(v);
            }
            Ok(table)
        }
        Step::SortBy { column, descending } => {
            let idx = table.col_index(&column).ok_or(EtlError::ColumnNotFound(column))?;
            table.rows.sort_by(|a, b| {
                let ord = cmp_values(
                    a.get(idx).unwrap_or(&CellValue::Empty),
                    b.get(idx).unwrap_or(&CellValue::Empty),
                );
                if descending { ord.reverse() } else { ord }
            });
            Ok(table)
        }
        Step::GroupBy { key_col, value_col, agg, out_col } => {
            let ki = table.col_index(&key_col).ok_or(EtlError::ColumnNotFound(key_col.clone()))?;
            let vi = table.col_index(&value_col).ok_or(EtlError::ColumnNotFound(value_col))?;
            let mut groups: BTreeMap<String, Vec<&CellValue>> = BTreeMap::new();
            for row in &table.rows {
                let key = val_to_key(row.get(ki).unwrap_or(&CellValue::Empty));
                groups.entry(key).or_default().push(row.get(vi).unwrap_or(&CellValue::Empty));
            }
            let mut out_rows = Vec::with_capacity(groups.len());
            for (k, vals) in groups {
                let num_vals: Vec<f64> = vals.iter().filter_map(|v| val_to_num(v)).collect();
                let res = match agg {
                    AggFn::Count => CellValue::number(vals.len() as f64),
                    AggFn::Sum => CellValue::number(num_vals.iter().sum()),
                    AggFn::Avg => {
                        if num_vals.is_empty() {
                            CellValue::Empty
                        } else {
                            CellValue::number(num_vals.iter().sum::<f64>() / num_vals.len() as f64)
                        }
                    }
                    AggFn::Min => num_vals
                        .into_iter()
                        .reduce(f64::min)
                        .map(CellValue::number)
                        .unwrap_or(CellValue::Empty),
                    AggFn::Max => num_vals
                        .into_iter()
                        .reduce(f64::max)
                        .map(CellValue::number)
                        .unwrap_or(CellValue::Empty),
                };
                out_rows.push(vec![CellValue::Text(k), res]);
            }
            Ok(DataTable::new(vec![key_col, out_col], out_rows))
        }
        Step::Join { right, left_key, right_key, kind } => {
            let lki = table.col_index(&left_key).ok_or(EtlError::ColumnNotFound(left_key))?;
            let rki = right.col_index(&right_key).ok_or(EtlError::ColumnNotFound(right_key))?;
            let mut r_cols: Vec<usize> = Vec::new();
            let mut out_cols = table.columns.clone();
            for (i, c) in right.columns.iter().enumerate() {
                if i != rki {
                    r_cols.push(i);
                    out_cols.push(c.clone());
                }
            }
            let mut out_rows = Vec::new();
            for lrow in &table.rows {
                let lk = val_to_key(lrow.get(lki).unwrap_or(&CellValue::Empty));
                let mut matched = false;
                for rrow in &right.rows {
                    let rk = val_to_key(rrow.get(rki).unwrap_or(&CellValue::Empty));
                    if lk == rk {
                        matched = true;
                        let mut merged = lrow.clone();
                        for &ri in &r_cols {
                            merged.push(rrow.get(ri).cloned().unwrap_or(CellValue::Empty));
                        }
                        out_rows.push(merged);
                    }
                }
                if !matched && kind == JoinKind::Left {
                    let mut merged = lrow.clone();
                    for _ in &r_cols {
                        merged.push(CellValue::Empty);
                    }
                    out_rows.push(merged);
                }
            }
            Ok(DataTable::new(out_cols, out_rows))
        }
        Step::Distinct => {
            let mut seen = HashSet::new();
            let mut kept = Vec::new();
            for row in table.rows {
                let sig = row.iter().map(val_to_key).collect::<Vec<_>>().join("\x1F");
                if seen.insert(sig) {
                    kept.push(row);
                }
            }
            table.rows = kept;
            Ok(table)
        }
        Step::Skip(n) => {
            if n >= table.rows.len() {
                table.rows.clear();
            } else {
                table.rows.drain(0..n);
            }
            Ok(table)
        }
        Step::Take(n) => {
            table.rows.truncate(n);
            Ok(table)
        }
    }
}

fn val_to_num(v: &CellValue) -> Option<f64> {
    match v {
        CellValue::Number(n) => Some(*n),
        CellValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        CellValue::Text(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn val_to_key(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(b) => if *b { "true".into() } else { "false".into() },
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { .. } => "[array]".into(),
        CellValue::Image(i) => i.alt_text.clone(),
    }
}

fn cmp_values(a: &CellValue, b: &CellValue) -> std::cmp::Ordering {
    match (val_to_num(a), val_to_num(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => val_to_key(a).to_lowercase().cmp(&val_to_key(b).to_lowercase()),
    }
}

fn eval_pred(pred: &Predicate, table: &DataTable, row: &[CellValue]) -> Result<bool, EtlError> {
    let get = |col: &str| -> Result<&CellValue, EtlError> {
        let i = table.col_index(col).ok_or_else(|| EtlError::ColumnNotFound(col.to_owned()))?;
        Ok(row.get(i).unwrap_or(&CellValue::Empty))
    };
    Ok(match pred {
        Predicate::Eq { col, val } => get(col)? == val,
        Predicate::Neq { col, val } => get(col)? != val,
        Predicate::Gt { col, val } => val_to_num(get(col)?).is_some_and(|n| n > *val),
        Predicate::Gte { col, val } => val_to_num(get(col)?).is_some_and(|n| n >= *val),
        Predicate::Lt { col, val } => val_to_num(get(col)?).is_some_and(|n| n < *val),
        Predicate::Lte { col, val } => val_to_num(get(col)?).is_some_and(|n| n <= *val),
        Predicate::Contains { col, substr } => {
            val_to_key(get(col)?).to_lowercase().contains(&substr.to_lowercase())
        }
        Predicate::StartsWith { col, prefix } => {
            val_to_key(get(col)?).to_lowercase().starts_with(&prefix.to_lowercase())
        }
        Predicate::IsNull { col } => matches!(get(col)?, CellValue::Empty),
        Predicate::Not(p) => !eval_pred(p, table, row)?,
        Predicate::And(a, b) => eval_pred(a, table, row)? && eval_pred(b, table, row)?,
        Predicate::Or(a, b) => eval_pred(a, table, row)? || eval_pred(b, table, row)?,
    })
}

fn eval_row_expr(expr: &RowExpr, table: &DataTable, row: &[CellValue]) -> Result<CellValue, EtlError> {
    Ok(match expr {
        RowExpr::Const(v) => v.clone(),
        RowExpr::Col(c) => {
            let i = table.col_index(c).ok_or_else(|| EtlError::ColumnNotFound(c.clone()))?;
            row.get(i).cloned().unwrap_or(CellValue::Empty)
        }
        RowExpr::Add(a, b) => num_bin(a, b, table, row, |x, y| x + y)?,
        RowExpr::Sub(a, b) => num_bin(a, b, table, row, |x, y| x - y)?,
        RowExpr::Mul(a, b) => num_bin(a, b, table, row, |x, y| x * y)?,
        RowExpr::Div(a, b) => {
            let lv = val_to_num(&eval_row_expr(a, table, row)?).unwrap_or(0.0);
            let rv = val_to_num(&eval_row_expr(b, table, row)?).unwrap_or(0.0);
            if rv == 0.0 {
                CellValue::Error(engine_core::CellError::Div0)
            } else {
                CellValue::number(lv / rv)
            }
        }
        RowExpr::Concat(a, b) => {
            let ls = val_to_key(&eval_row_expr(a, table, row)?);
            let rs = val_to_key(&eval_row_expr(b, table, row)?);
            CellValue::Text(format!("{ls}{rs}"))
        }
        RowExpr::Upper(a) => CellValue::Text(val_to_key(&eval_row_expr(a, table, row)?).to_uppercase()),
        RowExpr::Lower(a) => CellValue::Text(val_to_key(&eval_row_expr(a, table, row)?).to_lowercase()),
        RowExpr::Trim(a) => CellValue::Text(val_to_key(&eval_row_expr(a, table, row)?).trim().to_owned()),
    })
}

fn num_bin<F: Fn(f64, f64) -> f64>(
    a: &RowExpr,
    b: &RowExpr,
    table: &DataTable,
    row: &[CellValue],
    f: F,
) -> Result<CellValue, EtlError> {
    let lv = val_to_num(&eval_row_expr(a, table, row)?)
        .ok_or_else(|| EtlError::TypeMismatch("expected numeric LHS".into()))?;
    let rv = val_to_num(&eval_row_expr(b, table, row)?)
        .ok_or_else(|| EtlError::TypeMismatch("expected numeric RHS".into()))?;
    Ok(CellValue::number(f(lv, rv)))
}
