#![forbid(unsafe_code)]

//! Arrow-style columnar storage with explicit validity bitmaps and vectorized scans.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OlapError {
    TableNotFound(String),
    ColumnNotFound(String),
    InvalidDax(String),
    TypeMismatch(String),
}

impl std::fmt::Display for OlapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TableNotFound(t) => write!(f, "table not found: '{t}'"),
            Self::ColumnNotFound(c) => write!(f, "column not found: '{c}'"),
            Self::InvalidDax(m) => write!(f, "invalid DAX expression: {m}"),
            Self::TypeMismatch(m) => write!(f, "type mismatch: {m}"),
        }
    }
}

impl std::error::Error for OlapError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Float64,
    Utf8,
    Bool,
}

impl DataType {
    pub fn as_arrow_name(self) -> &'static str {
        match self {
            Self::Float64 => "float64",
            Self::Utf8 => "utf8",
            Self::Bool => "bool",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    Float64 { values: Vec<f64>, valid: Vec<bool> },
    Utf8 { values: Vec<String>, valid: Vec<bool> },
    Bool { values: Vec<bool>, valid: Vec<bool> },
}

impl ColumnData {
    pub fn len(&self) -> usize {
        match self {
            Self::Float64 { values, .. } => values.len(),
            Self::Utf8 { values, .. } => values.len(),
            Self::Bool { values, .. } => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn data_type(&self) -> DataType {
        match self {
            Self::Float64 { .. } => DataType::Float64,
            Self::Utf8 { .. } => DataType::Utf8,
            Self::Bool { .. } => DataType::Bool,
        }
    }

    pub fn is_valid(&self, row: usize) -> bool {
        match self {
            Self::Float64 { valid, .. } | Self::Utf8 { valid, .. } | Self::Bool { valid, .. } => {
                valid.get(row).copied().unwrap_or(false)
            }
        }
    }

    pub fn get_f64(&self, row: usize) -> Option<f64> {
        match self {
            Self::Float64 { values, valid } if valid.get(row).copied().unwrap_or(false) => {
                values.get(row).copied()
            }
            Self::Bool { values, valid } if valid.get(row).copied().unwrap_or(false) => {
                values.get(row).map(|&b| if b { 1.0 } else { 0.0 })
            }
            _ => None,
        }
    }

    pub fn get_key(&self, row: usize) -> Option<String> {
        if !self.is_valid(row) {
            return None;
        }
        match self {
            Self::Float64 { values, .. } => values.get(row).map(|n| {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }),
            Self::Utf8 { values, .. } => values.get(row).cloned(),
            Self::Bool { values, .. } => {
                values.get(row).map(|&b| if b { "true".into() } else { "false".into() })
            }
        }
    }

    pub fn sum_mask(&self, mask: &[bool]) -> f64 {
        let mut s = 0.0;
        for (i, &keep) in mask.iter().enumerate() {
            if keep {
                if let Some(v) = self.get_f64(i) {
                    s += v;
                }
            }
        }
        s
    }

    pub fn count_valid_mask(&self, mask: &[bool]) -> usize {
        mask.iter()
            .enumerate()
            .filter(|&(i, &keep)| keep && self.is_valid(i))
            .count()
    }

    pub fn count_num_mask(&self, mask: &[bool]) -> usize {
        mask.iter()
            .enumerate()
            .filter(|&(i, &keep)| keep && self.get_f64(i).is_some())
            .count()
    }

    pub fn avg_mask(&self, mask: &[bool]) -> Option<f64> {
        let mut s = 0.0;
        let mut c = 0usize;
        for (i, &keep) in mask.iter().enumerate() {
            if keep {
                if let Some(v) = self.get_f64(i) {
                    s += v;
                    c += 1;
                }
            }
        }
        if c == 0 { None } else { Some(s / c as f64) }
    }

    pub fn min_mask(&self, mask: &[bool]) -> Option<f64> {
        let mut m: Option<f64> = None;
        for (i, &keep) in mask.iter().enumerate() {
            if keep {
                if let Some(v) = self.get_f64(i) {
                    m = Some(m.map_or(v, |cur| cur.min(v)));
                }
            }
        }
        m
    }

    pub fn max_mask(&self, mask: &[bool]) -> Option<f64> {
        let mut m: Option<f64> = None;
        for (i, &keep) in mask.iter().enumerate() {
            if keep {
                if let Some(v) = self.get_f64(i) {
                    m = Some(m.map_or(v, |cur| cur.max(v)));
                }
            }
        }
        m
    }

    pub fn distinct_count_mask(&self, mask: &[bool]) -> usize {
        let mut seen = HashSet::new();
        for (i, &keep) in mask.iter().enumerate() {
            if keep {
                if let Some(k) = self.get_key(i) {
                    seen.insert(k);
                }
            }
        }
        seen.len()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnarTable {
    pub name: String,
    pub columns: Vec<(String, ColumnData)>,
    pub row_count: usize,
}

impl ColumnarTable {
    pub fn new(name: impl Into<String>, columns: Vec<(String, ColumnData)>) -> Self {
        let row_count = columns.first().map(|(_, c)| c.len()).unwrap_or(0);
        Self { name: name.into(), columns, row_count }
    }

    pub fn col(&self, name: &str) -> Option<&ColumnData> {
        self.columns
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, c)| c)
    }

    /// Loads a CSV string into an Arrow-style columnar table with inferred column types.
    pub fn from_csv(name: impl Into<String>, csv: &str) -> Self {
        let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
        let Some(header) = lines.next() else {
            return Self::new(name, Vec::new());
        };
        let col_names: Vec<String> = header.split(',').map(|s| s.trim().to_owned()).collect();
        let ncols = col_names.len();
        let raw_rows: Vec<Vec<String>> = lines
            .map(|l| l.split(',').map(|s| s.trim().to_owned()).collect())
            .collect();
        let row_count = raw_rows.len();

        let mut cols = Vec::with_capacity(ncols);
        for (ci, col_name) in col_names.iter().enumerate().take(ncols) {
            let non_empty: Vec<&str> = raw_rows
                .iter()
                .filter_map(|r| r.get(ci).map(String::as_str))
                .filter(|s| !s.is_empty())
                .collect();
            let all_bool = !non_empty.is_empty()
                && non_empty
                    .iter()
                    .all(|s| s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false"));
            let all_num = !non_empty.is_empty() && non_empty.iter().all(|s| s.parse::<f64>().is_ok());

            let data = if all_num {
                let mut values = Vec::with_capacity(row_count);
                let mut valid = Vec::with_capacity(row_count);
                for r in &raw_rows {
                    let s = r.get(ci).map(String::as_str).unwrap_or("");
                    if let Ok(n) = s.parse::<f64>() {
                        values.push(n);
                        valid.push(true);
                    } else {
                        values.push(0.0);
                        valid.push(false);
                    }
                }
                ColumnData::Float64 { values, valid }
            } else if all_bool {
                let mut values = Vec::with_capacity(row_count);
                let mut valid = Vec::with_capacity(row_count);
                for r in &raw_rows {
                    let s = r.get(ci).map(String::as_str).unwrap_or("");
                    if s.eq_ignore_ascii_case("true") {
                        values.push(true);
                        valid.push(true);
                    } else if s.eq_ignore_ascii_case("false") {
                        values.push(false);
                        valid.push(true);
                    } else {
                        values.push(false);
                        valid.push(false);
                    }
                }
                ColumnData::Bool { values, valid }
            } else {
                let mut values = Vec::with_capacity(row_count);
                let mut valid = Vec::with_capacity(row_count);
                for r in &raw_rows {
                    let s = r.get(ci).map(String::as_str).unwrap_or("");
                    if s.is_empty() {
                        values.push(String::new());
                        valid.push(false);
                    } else {
                        values.push(s.to_owned());
                        valid.push(true);
                    }
                }
                ColumnData::Utf8 { values, valid }
            };
            cols.push((col_name.clone(), data));
        }

        Self::new(name, cols)
    }

    /// Exports an Arrow-compatible JSON schema descriptor.
    pub fn schema_json(&self) -> String {
        let fields: Vec<String> = self
            .columns
            .iter()
            .map(|(n, c)| format!("{{\"name\":\"{n}\",\"type\":\"{}\"}}", c.data_type().as_arrow_name()))
            .collect();
        format!(
            "{{\"table\":\"{}\",\"rows\":{},\"fields\":[{}]}}",
            self.name,
            self.row_count,
            fields.join(",")
        )
    }
}
