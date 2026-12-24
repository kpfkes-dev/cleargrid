#![forbid(unsafe_code)]

//! Columnar-named row table used as the source and sink of lazy ETL plans.

use engine_core::CellValue;

#[derive(Debug, Clone, PartialEq)]
pub struct DataTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CellValue>>,
}

impl DataTable {
    pub fn new(columns: Vec<String>, rows: Vec<Vec<CellValue>>) -> Self {
        Self { columns, rows }
    }

    /// Parses a simple RFC-4180 CSV string with header row into a typed [`DataTable`].
    pub fn from_csv(csv: &str) -> Self {
        let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
        let Some(header) = lines.next() else {
            return Self::new(Vec::new(), Vec::new());
        };
        let columns = split_csv_line(header);
        let width = columns.len();
        let mut rows = Vec::new();
        for line in lines {
            let fields = split_csv_line(line);
            let mut row = Vec::with_capacity(width);
            for i in 0..width {
                let raw = fields.get(i).map(String::as_str).unwrap_or("");
                row.push(infer_value(raw));
            }
            rows.push(row);
        }
        Self::new(columns, rows)
    }

    pub fn col_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.eq_ignore_ascii_case(name))
    }

    /// Converts the table (including header row) into a 2D spreadsheet `CellValue::Array`.
    pub fn to_cell_array(&self) -> CellValue {
        let cols = self.columns.len();
        let total_rows = 1 + self.rows.len();
        if cols == 0 {
            return CellValue::Empty;
        }
        let mut values = Vec::with_capacity(total_rows * cols);
        for h in &self.columns {
            values.push(CellValue::Text(h.clone()));
        }
        for r in &self.rows {
            for c in 0..cols {
                values.push(r.get(c).cloned().unwrap_or(CellValue::Empty));
            }
        }
        CellValue::Array {
            rows: total_rows,
            cols,
            values,
        }
    }
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = false;
                }
            }
            '"' if !in_quotes => in_quotes = true,
            ',' if !in_quotes => {
                out.push(cur.trim().to_owned());
                cur.clear();
            }
            other => cur.push(other),
        }
    }
    out.push(cur.trim().to_owned());
    out
}

fn infer_value(raw: &str) -> CellValue {
    let t = raw.trim();
    if t.is_empty() {
        return CellValue::Empty;
    }
    if t.eq_ignore_ascii_case("true") {
        return CellValue::Bool(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return CellValue::Bool(false);
    }
    if let Ok(n) = t.parse::<f64>() {
        return CellValue::number(n);
    }
    CellValue::Text(t.to_owned())
}
