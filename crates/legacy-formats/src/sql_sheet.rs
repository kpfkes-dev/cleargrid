#![forbid(unsafe_code)]

//! Native `SQL` sheet engine over columnar CSV tables (zero-bloat, `#![forbid(unsafe_code)]`).
//!
//! Supports `SELECT ... FROM ... [WHERE ...] [GROUP BY ...] [ORDER BY ...] [LIMIT ...] [OFFSET ...]`,
//! aggregates (`COUNT`, `SUM`, `AVG`, `MIN`, `MAX`), `AND`/`OR`, `LIKE`, and `PAR1` Parquet magic detection.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use engine_core::CellValue;

use crate::csv::{detect_delimiter, infer_csv_value, parse_csv_line};

/// Errors produced by the native SQL sheet engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlError {
    Syntax(String),
    UnknownColumn(String),
    UnknownTable(String),
    Io(String),
    ParquetRequiresPlugin,
}

/// Checks whether bytes begin with the Apache Parquet magic header `PAR1`.
pub fn is_parquet_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..4] == b"PAR1"
}

/// Columnar in-memory table populated from CSV (supports streaming from file).
#[derive(Debug, Clone, PartialEq)]
pub struct SqlTable {
    pub name: String,
    pub columns: Vec<String>,
    rows: Vec<Vec<CellValue>>,
}

/// Result set returned by `execute_sql`.
#[derive(Debug, Clone, PartialEq)]
pub struct SqlResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CellValue>>,
}

impl SqlResult {
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Converts result (with header row) to a `CellValue::Array` suitable for worksheet spill.
    pub fn to_cell_array(&self) -> CellValue {
        let cols = self.columns.len();
        let total_rows = 1 + self.rows.len();
        let mut values = Vec::with_capacity(total_rows * cols);
        for c in &self.columns {
            values.push(CellValue::Text(c.clone()));
        }
        for row in &self.rows {
            for c in 0..cols {
                values.push(row.get(c).cloned().unwrap_or(CellValue::Empty));
            }
        }
        CellValue::Array {
            rows: total_rows,
            cols,
            values,
        }
    }
}

impl SqlTable {
    pub fn from_csv(name: impl Into<String>, csv: &str) -> Result<Self, SqlError> {
        if is_parquet_magic(csv.as_bytes()) {
            return Err(SqlError::ParquetRequiresPlugin);
        }
        let delim = detect_delimiter(csv);
        let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
        let Some(header_line) = lines.next() else {
            return Err(SqlError::Syntax("empty CSV input".to_owned()));
        };
        let columns = parse_csv_line(header_line, delim);
        let col_count = columns.len();
        let mut rows = Vec::new();
        for line in lines {
            let fields = parse_csv_line(line, delim);
            let mut row = Vec::with_capacity(col_count);
            for i in 0..col_count {
                row.push(fields.get(i).map_or(CellValue::Empty, |f| infer_csv_value(f)));
            }
            rows.push(row);
        }
        Ok(Self {
            name: name.into(),
            columns,
            rows,
        })
    }

    /// Streams a CSV file from disk via `BufReader` without loading raw text into memory twice.
    pub fn from_csv_file(name: impl Into<String>, path: impl AsRef<Path>) -> Result<Self, SqlError> {
        let file = File::open(path.as_ref()).map_err(|e| SqlError::Io(e.to_string()))?;
        let mut reader = BufReader::new(file);
        let mut first_line = String::new();
        let n = reader
            .read_line(&mut first_line)
            .map_err(|e| SqlError::Io(e.to_string()))?;
        if n == 0 {
            return Err(SqlError::Syntax("empty CSV file".to_owned()));
        }
        if is_parquet_magic(first_line.as_bytes()) {
            return Err(SqlError::ParquetRequiresPlugin);
        }
        let delim = detect_delimiter(&first_line);
        let columns = parse_csv_line(first_line.trim_end_matches(['\r', '\n']), delim);
        let col_count = columns.len();
        let mut rows = Vec::new();
        let mut buf = String::new();
        while reader
            .read_line(&mut buf)
            .map_err(|e| SqlError::Io(e.to_string()))?
            > 0
        {
            let trimmed = buf.trim_end_matches(['\r', '\n']);
            if !trimmed.trim().is_empty() {
                let fields = parse_csv_line(trimmed, delim);
                let mut row = Vec::with_capacity(col_count);
                for i in 0..col_count {
                    row.push(fields.get(i).map_or(CellValue::Empty, |f| infer_csv_value(f)));
                }
                rows.push(row);
            }
            buf.clear();
        }
        Ok(Self {
            name: name.into(),
            columns,
            rows,
        })
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn col_index(&self, name: &str) -> Result<usize, SqlError> {
        let clean = name.trim().trim_matches('"').trim_matches('`');
        self.columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(clean))
            .ok_or_else(|| SqlError::UnknownColumn(clean.to_owned()))
    }
}

#[derive(Debug, Clone)]
enum AggKind {
    CountAll,
    CountCol(usize),
    Sum(usize),
    Avg(usize),
    Min(usize),
    Max(usize),
}

#[derive(Debug, Clone)]
enum SelectItem {
    All,
    Column { idx: usize, alias: String },
    Agg { kind: AggKind, alias: String },
}

#[derive(Debug, Clone, Copy)]
enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Like,
}

#[derive(Debug, Clone)]
struct Predicate {
    col_idx: usize,
    op: CmpOp,
    rhs: String,
    rhs_num: Option<f64>,
}

/// Executes a SQL query against a `SqlTable`.
pub fn execute_sql(table: &SqlTable, query: &str) -> Result<SqlResult, SqlError> {
    let q = query.trim().trim_end_matches(';').trim();
    let up = q.to_ascii_uppercase();
    if !up.starts_with("SELECT ") {
        return Err(SqlError::Syntax("query must start with SELECT".to_owned()));
    }
    let rest = &q[7..];
    let from_pos = find_keyword(rest, "FROM")
        .ok_or_else(|| SqlError::Syntax("missing FROM clause".to_owned()))?;
    let select_part = rest[..from_pos].trim();
    let after_from = rest[from_pos + 4..].trim();

    // Locate optional clauses in canonical order.
    let where_pos = find_keyword(after_from, "WHERE");
    let group_pos = find_keyword(after_from, "GROUP BY");
    let order_pos = find_keyword(after_from, "ORDER BY");
    let limit_pos = find_keyword(after_from, "LIMIT");
    let offset_pos = find_keyword(after_from, "OFFSET");

    let end_table = [where_pos, group_pos, order_pos, limit_pos, offset_pos]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(after_from.len());
    let table_name = after_from[..end_table].trim().trim_matches('"');
    if !table_name.eq_ignore_ascii_case(&table.name) && table_name != "*" {
        return Err(SqlError::UnknownTable(table_name.to_owned()));
    }

    let slice_clause = |start: Option<usize>, kw_len: usize| -> Option<&str> {
        let s = start?;
        let after = s + kw_len;
        let end = [where_pos, group_pos, order_pos, limit_pos, offset_pos]
            .into_iter()
            .flatten()
            .filter(|&p| p > s)
            .min()
            .unwrap_or(after_from.len());
        Some(after_from[after..end].trim())
    };

    let select_items = parse_select_list(table, select_part)?;
    let has_agg = select_items
        .iter()
        .any(|it| matches!(it, SelectItem::Agg { .. }));

    // Filter rows via WHERE (supports OR of AND-groups).
    let mut filtered: Vec<&Vec<CellValue>> = if let Some(wp) = slice_clause(where_pos, 5) {
        let disj = parse_where_clause(table, wp)?;
        table
            .rows
            .iter()
            .filter(|row| {
                disj.iter()
                    .any(|and_group| and_group.iter().all(|p| eval_predicate(row, p)))
            })
            .collect()
    } else {
        table.rows.iter().collect()
    };

    let group_cols: Vec<usize> = if let Some(gp) = slice_clause(group_pos, 8) {
        gp.split(',')
            .map(|c| table.col_index(c))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    // Build output columns & rows.
    let (out_cols, mut out_rows) = if has_agg || !group_cols.is_empty() {
        eval_grouped(table, &filtered, &select_items, &group_cols)?
    } else {
        let mut cols = Vec::new();
        let mut proj_idxs = Vec::new();
        for it in &select_items {
            match it {
                SelectItem::All => {
                    for (i, c) in table.columns.iter().enumerate() {
                        cols.push(c.clone());
                        proj_idxs.push(i);
                    }
                }
                SelectItem::Column { idx, alias } => {
                    cols.push(alias.clone());
                    proj_idxs.push(*idx);
                }
                SelectItem::Agg { .. } => {}
            }
        }
        let rows = filtered
            .drain(..)
            .map(|r| {
                proj_idxs
                    .iter()
                    .map(|&i| r.get(i).cloned().unwrap_or(CellValue::Empty))
                    .collect()
            })
            .collect();
        (cols, rows)
    };

    // ORDER BY
    if let Some(op) = slice_clause(order_pos, 8) {
        let mut parts = op.split_whitespace();
        let col_name = parts
            .next()
            .ok_or_else(|| SqlError::Syntax("empty ORDER BY".to_owned()))?;
        let desc = parts
            .next()
            .is_some_and(|d| d.eq_ignore_ascii_case("DESC"));
        let ord_idx = out_cols
            .iter()
            .position(|c| c.eq_ignore_ascii_case(col_name))
            .ok_or_else(|| SqlError::UnknownColumn(col_name.to_owned()))?;
        out_rows.sort_by(|a, b| {
            let ord = cmp_cell(&a[ord_idx], &b[ord_idx]);
            if desc { ord.reverse() } else { ord }
        });
    }

    // OFFSET & LIMIT
    let offset = slice_clause(offset_pos, 6)
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| SqlError::Syntax("invalid OFFSET".to_owned()))
        })
        .transpose()?
        .unwrap_or(0);
    if offset >= out_rows.len() {
        out_rows.clear();
    } else if offset > 0 {
        out_rows.drain(0..offset);
    }
    if let Some(lim_s) = slice_clause(limit_pos, 5) {
        let lim = lim_s
            .parse::<usize>()
            .map_err(|_| SqlError::Syntax("invalid LIMIT".to_owned()))?;
        out_rows.truncate(lim);
    }

    Ok(SqlResult {
        columns: out_cols,
        rows: out_rows,
    })
}

fn eval_grouped(
    table: &SqlTable,
    rows: &[&Vec<CellValue>],
    select_items: &[SelectItem],
    group_cols: &[usize],
) -> Result<(Vec<String>, Vec<Vec<CellValue>>), SqlError> {
    let mut groups: BTreeMap<Vec<String>, Vec<&Vec<CellValue>>> = BTreeMap::new();
    if group_cols.is_empty() {
        groups.insert(Vec::new(), rows.to_vec());
    } else {
        for &r in rows {
            let key: Vec<String> = group_cols
                .iter()
                .map(|&ci| cell_to_string(r.get(ci).unwrap_or(&CellValue::Empty)))
                .collect();
            groups.entry(key).or_default().push(r);
        }
    }

    let mut out_cols = Vec::new();
    for it in select_items {
        match it {
            SelectItem::All => out_cols.extend(table.columns.clone()),
            SelectItem::Column { alias, .. } | SelectItem::Agg { alias, .. } => {
                out_cols.push(alias.clone())
            }
        }
    }

    let mut out_rows = Vec::with_capacity(groups.len());
    for g_rows in groups.into_values() {
        let mut out_row = Vec::with_capacity(out_cols.len());
        for it in select_items {
            match it {
                SelectItem::All => {
                    if let Some(first) = g_rows.first() {
                        out_row.extend((*first).clone());
                    }
                }
                SelectItem::Column { idx, .. } => {
                    let v = g_rows
                        .first()
                        .and_then(|r| r.get(*idx))
                        .cloned()
                        .unwrap_or(CellValue::Empty);
                    out_row.push(v);
                }
                SelectItem::Agg { kind, .. } => out_row.push(eval_agg(kind, &g_rows)),
            }
        }
        out_rows.push(out_row);
    }
    Ok((out_cols, out_rows))
}

fn eval_agg(kind: &AggKind, rows: &[&Vec<CellValue>]) -> CellValue {
    match kind {
        AggKind::CountAll => CellValue::number(rows.len() as f64),
        AggKind::CountCol(ci) => {
            let c = rows
                .iter()
                .filter(|r| !r.get(*ci).unwrap_or(&CellValue::Empty).is_empty())
                .count();
            CellValue::number(c as f64)
        }
        AggKind::Sum(ci) => {
            let sum: f64 = rows
                .iter()
                .filter_map(|r| match r.get(*ci) {
                    Some(CellValue::Number(n)) => Some(*n),
                    _ => None,
                })
                .sum();
            CellValue::number(sum)
        }
        AggKind::Avg(ci) => {
            let nums: Vec<f64> = rows
                .iter()
                .filter_map(|r| match r.get(*ci) {
                    Some(CellValue::Number(n)) => Some(*n),
                    _ => None,
                })
                .collect();
            if nums.is_empty() {
                CellValue::Empty
            } else {
                CellValue::number(nums.iter().sum::<f64>() / nums.len() as f64)
            }
        }
        AggKind::Min(ci) => rows
            .iter()
            .filter_map(|r| r.get(*ci))
            .filter(|v| !v.is_empty())
            .min_by(|a, b| cmp_cell(a, b))
            .cloned()
            .unwrap_or(CellValue::Empty),
        AggKind::Max(ci) => rows
            .iter()
            .filter_map(|r| r.get(*ci))
            .filter(|v| !v.is_empty())
            .max_by(|a, b| cmp_cell(a, b))
            .cloned()
            .unwrap_or(CellValue::Empty),
    }
}

fn parse_select_list(table: &SqlTable, part: &str) -> Result<Vec<SelectItem>, SqlError> {
    let mut items = Vec::new();
    for raw in part.split(',') {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if t == "*" {
            items.push(SelectItem::All);
            continue;
        }
        // Optional `AS alias`
        let (expr, alias_opt) = if let Some(pos) = find_keyword(t, "AS") {
            (t[..pos].trim(), Some(t[pos + 2..].trim().to_owned()))
        } else {
            (t, None)
        };
        let eu = expr.to_ascii_uppercase();
        if let Some(lp) = expr.find('(') {
            if let Some(rp) = expr.rfind(')') {
                let fn_name = eu[..lp].trim();
                let arg = expr[lp + 1..rp].trim();
                let kind = match fn_name {
                    "COUNT" if arg == "*" => AggKind::CountAll,
                    "COUNT" => AggKind::CountCol(table.col_index(arg)?),
                    "SUM" => AggKind::Sum(table.col_index(arg)?),
                    "AVG" => AggKind::Avg(table.col_index(arg)?),
                    "MIN" => AggKind::Min(table.col_index(arg)?),
                    "MAX" => AggKind::Max(table.col_index(arg)?),
                    _ => return Err(SqlError::Syntax(format!("unsupported aggregate: {fn_name}"))),
                };
                items.push(SelectItem::Agg {
                    kind,
                    alias: alias_opt.unwrap_or_else(|| expr.to_owned()),
                });
                continue;
            }
        }
        let idx = table.col_index(expr)?;
        items.push(SelectItem::Column {
            idx,
            alias: alias_opt.unwrap_or_else(|| table.columns[idx].clone()),
        });
    }
    if items.is_empty() {
        return Err(SqlError::Syntax("empty SELECT list".to_owned()));
    }
    Ok(items)
}

fn parse_where_clause(table: &SqlTable, clause: &str) -> Result<Vec<Vec<Predicate>>, SqlError> {
    let mut disj = Vec::new();
    for or_part in split_keyword(clause, "OR") {
        let mut conj = Vec::new();
        for and_part in split_keyword(&or_part, "AND") {
            conj.push(parse_predicate(table, and_part.trim())?);
        }
        if !conj.is_empty() {
            disj.push(conj);
        }
    }
    Ok(disj)
}

fn parse_predicate(table: &SqlTable, s: &str) -> Result<Predicate, SqlError> {
    if let Some(pos) = find_keyword(s, "LIKE") {
        let col = table.col_index(&s[..pos])?;
        let rhs = s[pos + 4..].trim().trim_matches('\'').trim_matches('"').to_owned();
        return Ok(Predicate {
            col_idx: col,
            op: CmpOp::Like,
            rhs,
            rhs_num: None,
        });
    }
    for (sym, op) in [
        (">=", CmpOp::Ge),
        ("<=", CmpOp::Le),
        ("<>", CmpOp::Ne),
        ("!=", CmpOp::Ne),
        ("=", CmpOp::Eq),
        (">", CmpOp::Gt),
        ("<", CmpOp::Lt),
    ] {
        if let Some((lhs, rhs_raw)) = s.split_once(sym) {
            let col = table.col_index(lhs)?;
            let rhs_clean = rhs_raw.trim().trim_matches('\'').trim_matches('"').to_owned();
            let rhs_num = rhs_clean.parse::<f64>().ok();
            return Ok(Predicate {
                col_idx: col,
                op,
                rhs: rhs_clean,
                rhs_num,
            });
        }
    }
    Err(SqlError::Syntax(format!("invalid WHERE predicate: {s}")))
}

fn eval_predicate(row: &[CellValue], p: &Predicate) -> bool {
    let cell = row.get(p.col_idx).unwrap_or(&CellValue::Empty);
    if matches!(p.op, CmpOp::Like) {
        return sql_like(&p.rhs, &cell_to_string(cell));
    }
    if let (CellValue::Number(ln), Some(rn)) = (cell, p.rhs_num) {
        return match p.op {
            CmpOp::Eq => *ln == rn,
            CmpOp::Ne => *ln != rn,
            CmpOp::Lt => *ln < rn,
            CmpOp::Le => *ln <= rn,
            CmpOp::Gt => *ln > rn,
            CmpOp::Ge => *ln >= rn,
            CmpOp::Like => false,
        };
    }
    let ls = cell_to_string(cell).to_ascii_lowercase();
    let rs = p.rhs.to_ascii_lowercase();
    match p.op {
        CmpOp::Eq => ls == rs,
        CmpOp::Ne => ls != rs,
        CmpOp::Lt => ls < rs,
        CmpOp::Le => ls <= rs,
        CmpOp::Gt => ls > rs,
        CmpOp::Ge => ls >= rs,
        CmpOp::Like => false,
    }
}

fn sql_like(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().map(|c| c.to_ascii_lowercase()).collect();
    let t: Vec<char> = text.chars().map(|c| c.to_ascii_lowercase()).collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == t[ti] || p[pi] == '_') {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '%' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '%' {
        pi += 1;
    }
    pi == p.len()
}

fn cmp_cell(a: &CellValue, b: &CellValue) -> Ordering {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => x.total_cmp(y),
        _ => cell_to_string(a)
            .to_ascii_lowercase()
            .cmp(&cell_to_string(b).to_ascii_lowercase()),
    }
}

fn cell_to_string(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Error(e) => e.as_str().to_owned(),
        _ => String::new(),
    }
}

fn find_keyword(haystack: &str, kw: &str) -> Option<usize> {
    let up = haystack.to_ascii_uppercase();
    let ku = kw.to_ascii_uppercase();
    let mut from = 0;
    let mut in_str = false;
    let bytes = up.as_bytes();
    while from < bytes.len() {
        if bytes[from] == b'\'' || bytes[from] == b'"' {
            in_str = !in_str;
            from += 1;
            continue;
        }
        if !in_str && up[from..].starts_with(&ku) {
            let prev_ok = from == 0
                || !(bytes[from - 1].is_ascii_alphanumeric() || bytes[from - 1] == b'_');
            let end = from + ku.len();
            let next_ok =
                end >= bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
            if prev_ok && next_ok {
                return Some(from);
            }
        }
        from += 1;
    }
    None
}

fn split_keyword(haystack: &str, kw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = haystack;
    while let Some(pos) = find_keyword(rest, kw) {
        out.push(rest[..pos].to_owned());
        rest = &rest[pos + kw.len()..];
    }
    out.push(rest.to_owned());
    out
}
