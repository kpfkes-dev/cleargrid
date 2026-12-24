#![forbid(unsafe_code)]

//! Clean-room DAX evaluator over a star-schema [`OlapModel`].

use std::collections::{BTreeMap, HashSet};

use engine_core::{CellError, CellValue};

use crate::columnar::{ColumnarTable, OlapError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub from_table: String,
    pub from_col: String,
    pub to_table: String,
    pub to_col: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilterCond {
    pub table: String,
    pub col: String,
    pub op: String,
    pub val: String,
}

#[derive(Debug, Clone, Default)]
pub struct OlapModel {
    tables: BTreeMap<String, ColumnarTable>,
    relationships: Vec<Relationship>,
    measures: BTreeMap<String, String>,
}

impl OlapModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_table(&mut self, table: ColumnarTable) {
        self.tables.insert(table.name.to_ascii_uppercase(), table);
    }

    pub fn table(&self, name: &str) -> Option<&ColumnarTable> {
        self.tables.get(&name.to_ascii_uppercase())
    }

    pub fn add_relationship(&mut self, rel: Relationship) {
        self.relationships.push(rel);
    }

    pub fn add_measure(&mut self, name: impl Into<String>, dax_expr: impl Into<String>) {
        self.measures.insert(name.into().to_ascii_uppercase(), dax_expr.into());
    }

    pub fn measure(&self, name: &str) -> Option<&str> {
        self.measures.get(&name.to_ascii_uppercase()).map(String::as_str)
    }

    /// Computes a boolean row mask for `target_table` applying direct filters AND
    /// propagated filters from related dimension tables.
    pub fn row_mask(&self, target_table: &str, filters: &[FilterCond]) -> Result<Vec<bool>, OlapError> {
        let tbl = self
            .table(target_table)
            .ok_or_else(|| OlapError::TableNotFound(target_table.to_owned()))?;
        let mut mask = vec![true; tbl.row_count];

        // 1. Direct filters on target_table
        for f in filters {
            if f.table.eq_ignore_ascii_case(target_table) {
                let col = tbl
                    .col(&f.col)
                    .ok_or_else(|| OlapError::ColumnNotFound(format!("{}[{}]", f.table, f.col)))?;
                for (i, slot) in mask.iter_mut().enumerate() {
                    if *slot && !row_matches(col, i, &f.op, &f.val) {
                        *slot = false;
                    }
                }
            }
        }

        // 2. One-hop star-schema filter propagation from dimension -> fact
        for rel in &self.relationships {
            if !rel.from_table.eq_ignore_ascii_case(target_table) {
                continue;
            }
            let dim_filters: Vec<&FilterCond> = filters
                .iter()
                .filter(|f| f.table.eq_ignore_ascii_case(&rel.to_table))
                .collect();
            if dim_filters.is_empty() {
                continue;
            }
            let dim = self
                .table(&rel.to_table)
                .ok_or_else(|| OlapError::TableNotFound(rel.to_table.clone()))?;
            let dim_key = dim
                .col(&rel.to_col)
                .ok_or_else(|| OlapError::ColumnNotFound(format!("{}[{}]", rel.to_table, rel.to_col)))?;
            let mut allowed_keys = HashSet::new();
            for row in 0..dim.row_count {
                let mut ok = true;
                for df in &dim_filters {
                    let dc = dim.col(&df.col).ok_or_else(|| {
                        OlapError::ColumnNotFound(format!("{}[{}]", df.table, df.col))
                    })?;
                    if !row_matches(dc, row, &df.op, &df.val) {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    if let Some(k) = dim_key.get_key(row) {
                        allowed_keys.insert(k);
                    }
                }
            }
            let fk = tbl
                .col(&rel.from_col)
                .ok_or_else(|| OlapError::ColumnNotFound(format!("{}[{}]", rel.from_table, rel.from_col)))?;
            for (i, slot) in mask.iter_mut().enumerate() {
                if *slot {
                    let matched = fk.get_key(i).is_some_and(|k| allowed_keys.contains(&k));
                    if !matched {
                        *slot = false;
                    }
                }
            }
        }

        Ok(mask)
    }
}

fn row_matches(col: &crate::columnar::ColumnData, row: usize, op: &str, val: &str) -> bool {
    if let (Some(lv), Ok(rv)) = (col.get_f64(row), val.trim().parse::<f64>()) {
        return match op {
            "=" => (lv - rv).abs() < 1e-12,
            "<>" => (lv - rv).abs() >= 1e-12,
            ">" => lv > rv,
            ">=" => lv >= rv,
            "<" => lv < rv,
            "<=" => lv <= rv,
            _ => false,
        };
    }
    let Some(lk) = col.get_key(row) else { return false; };
    let rk = val.trim().trim_matches('"');
    match op {
        "=" => lk.eq_ignore_ascii_case(rk),
        "<>" => !lk.eq_ignore_ascii_case(rk),
        _ => false,
    }
}

/// Evaluates a DAX expression against `model` with optional filter context.
pub fn eval_dax(model: &OlapModel, expr: &str, filters: &[FilterCond]) -> Result<CellValue, OlapError> {
    let e = expr.trim();
    // Measure reference: `[MeasureName]`
    if e.starts_with('[') && e.ends_with(']') {
        let mname = &e[1..e.len() - 1];
        let body = model
            .measure(mname)
            .ok_or_else(|| OlapError::InvalidDax(format!("unknown measure '[{mname}]'")))?;
        return eval_dax(model, body, filters);
    }

    let Some(open) = e.find('(') else {
        return Err(OlapError::InvalidDax(format!("expected function call in '{e}'")));
    };
    if !e.ends_with(')') {
        return Err(OlapError::InvalidDax(format!("unclosed '(' in '{e}'")));
    }
    let fn_name = e[..open].trim().to_ascii_uppercase();
    let args_src = &e[open + 1..e.len() - 1];
    let args = split_top_level(args_src);

    if fn_name == "CALCULATE" {
        if args.is_empty() {
            return Err(OlapError::InvalidDax("CALCULATE requires an expression".into()));
        }
        let mut combined = filters.to_vec();
        for fsrc in &args[1..] {
            combined.push(parse_filter_cond(fsrc)?);
        }
        return eval_dax(model, args[0], &combined);
    }

    let Some(arg0) = args.first() else {
        return Err(OlapError::InvalidDax(format!("{fn_name} requires a column ref")));
    };
    let (tbl_name, col_name) = parse_table_col(arg0)?;
    let tbl = model
        .table(&tbl_name)
        .ok_or_else(|| OlapError::TableNotFound(tbl_name.clone()))?;
    let col = tbl
        .col(&col_name)
        .ok_or_else(|| OlapError::ColumnNotFound(format!("{tbl_name}[{col_name}]")))?;
    let mask = model.row_mask(&tbl_name, filters)?;

    Ok(match fn_name.as_str() {
        "SUM" => CellValue::number(col.sum_mask(&mask)),
        "COUNT" => CellValue::number(col.count_num_mask(&mask) as f64),
        "COUNTA" => CellValue::number(col.count_valid_mask(&mask) as f64),
        "DISTINCTCOUNT" => CellValue::number(col.distinct_count_mask(&mask) as f64),
        "AVERAGE" => col
            .avg_mask(&mask)
            .map(CellValue::number)
            .unwrap_or(CellValue::Error(CellError::Div0)),
        "MIN" => col.min_mask(&mask).map(CellValue::number).unwrap_or(CellValue::Empty),
        "MAX" => col.max_mask(&mask).map(CellValue::number).unwrap_or(CellValue::Empty),
        other => return Err(OlapError::InvalidDax(format!("unsupported DAX function '{other}'"))),
    })
}

fn parse_table_col(raw: &str) -> Result<(String, String), OlapError> {
    let t = raw.trim();
    let Some(open) = t.find('[') else {
        return Err(OlapError::InvalidDax(format!("expected Table[Column], got '{t}'")));
    };
    let Some(close) = t.rfind(']') else {
        return Err(OlapError::InvalidDax(format!("unclosed '[' in '{t}'")));
    };
    let table = t[..open].trim().trim_matches('\'').to_owned();
    let col = t[open + 1..close].trim().to_owned();
    if table.is_empty() || col.is_empty() {
        return Err(OlapError::InvalidDax(format!("empty table or column in '{t}'")));
    }
    Ok((table, col))
}

fn parse_filter_cond(raw: &str) -> Result<FilterCond, OlapError> {
    let s = raw.trim();
    for op in [">=", "<=", "<>", "=", ">", "<"] {
        if let Some(idx) = s.find(op) {
            let lhs = s[..idx].trim();
            let rhs = s[idx + op.len()..].trim().trim_matches('"').to_owned();
            let (table, col) = parse_table_col(lhs)?;
            return Ok(FilterCond { table, col, op: op.to_owned(), val: rhs });
        }
    }
    Err(OlapError::InvalidDax(format!("expected filter predicate, got '{s}'")))
}

fn split_top_level(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut in_str = false;
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' {
            in_str = !in_str;
            continue;
        }
        if in_str {
            continue;
        }
        match b {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}
