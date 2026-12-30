#![forbid(unsafe_code)]

//! Native `SQL` sheet engine over workbook sheets and CSV/TSV files (zero-bloat, `#![forbid(unsafe_code)]`).
//!
//! Supports:
//! - `SELECT` (columns, `AS` aliases, `*`, `table.*`, `COUNT`, `SUM`, `AVG`, `MIN`, `MAX`)
//! - `FROM` (workbook sheets, registered tables, or CSV/TSV file paths) with optional alias
//! - `INNER JOIN` / `LEFT [OUTER] JOIN ... ON <left_col> = <right_col>` (including chained joins)
//! - `WHERE` (`=`, `!=`, `<>`, `<`, `<=`, `>`, `>=`, `AND`, `OR`, `LIKE`)
//! - `GROUP BY`, `ORDER BY` (`ASC`/`DESC`), `LIMIT`, `OFFSET`
//! - Apache Parquet `PAR1` reading behind optional Cargo feature `parquet` (otherwise returns `SqlError::ParquetRequiresPlugin`).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use engine_core::{CellValue};
use xlsx_io::{SheetModel, WorkbookPackage};

use crate::csv::{detect_delimiter, infer_csv_value, parse_csv_strict};

/// Errors produced by the native SQL sheet engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlError {
    Syntax(String),
    UnknownColumn(String),
    AmbiguousColumn(String),
    UnknownTable(String),
    Io(String),
    ParquetRequiresPlugin,
}

impl std::fmt::Display for SqlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(m) => write!(f, "SQL syntax error: {m}"),
            Self::UnknownColumn(c) => write!(f, "unknown column: '{c}'"),
            Self::AmbiguousColumn(c) => write!(f, "ambiguous column: '{c}' (qualify with table name or alias)"),
            Self::UnknownTable(t) => write!(f, "unknown table: '{t}'"),
            Self::Io(m) => write!(f, "I/O error: {m}"),
            Self::ParquetRequiresPlugin => {
                write!(f, "Parquet (PAR1) binary reading is not enabled in this build")
            }
        }
    }
}

impl std::error::Error for SqlError {}

/// Checks whether a path is a UNC or network path (including `\\server\share`,
/// `\\?\UNC\server\share`, and `//server/share`).
pub fn is_unc_or_network_path(path: &str) -> bool {
    let p = path.trim();
    p.starts_with("\\\\")
        && (!p.starts_with("\\\\?\\")
            || p.starts_with("\\\\?\\UNC\\")
            || p.starts_with("\\\\?\\unc\\"))
        || p.starts_with("//")
}

/// Maximum allowed size in bytes for external CSV/TSV files loaded by SQL.
pub const MAX_SQL_CSV_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum allowed row count for external CSV/TSV files loaded by SQL.
pub const MAX_SQL_CSV_ROWS: usize = 250_000;
/// Maximum allowed output row count produced by a single SQL `JOIN`.
pub const MAX_SQL_JOIN_ROWS: usize = 250_000;

fn check_symlink_not_unc(path: &Path, label: &str) -> Result<(), SqlError> {
    if std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        if let Ok(target) = std::fs::read_link(path) {
            if let Some(s) = target.to_str() {
                if is_unc_or_network_path(s) {
                    return Err(SqlError::Io(format!(
                        "blocked symlink pointing to UNC/network path in SQL query: '{label}'"
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Checks whether a SQL `FROM`/`JOIN` external file reference is allowed and resolves it
/// strictly within `base_dir`. Rejects UNC/network paths, absolute/drive-prefixed paths,
/// parent traversal (`..`), alternate data streams (`:` in file components), symlinks
/// escaping `base_dir`, and non-tabular extensions.
fn resolve_safe_external_path(name: &str, base_dir: Option<&Path>) -> Result<std::path::PathBuf, SqlError> {
    if name.contains('\0') {
        return Err(SqlError::Io("invalid path: contains NUL byte".to_owned()));
    }
    if is_unc_or_network_path(name) {
        return Err(SqlError::Io(format!(
            "blocked UNC/network path in SQL query: '{name}'"
        )));
    }
    let rel = Path::new(name);
    if rel.is_absolute() {
        return Err(SqlError::Io(format!(
            "absolute file paths are not allowed in SQL queries: '{name}'"
        )));
    }
    for comp in rel.components() {
        match comp {
            std::path::Component::ParentDir => {
                return Err(SqlError::Io(format!(
                    "path traversal ('..') is not allowed in SQL queries: '{name}'"
                )));
            }
            std::path::Component::Prefix(_) | std::path::Component::RootDir => {
                return Err(SqlError::Io(format!(
                    "absolute or prefixed paths are not allowed in SQL queries: '{name}'"
                )));
            }
            std::path::Component::Normal(seg) => {
                if seg.to_string_lossy().contains(':') {
                    return Err(SqlError::Io(format!(
                        "invalid path component in SQL query: '{name}'"
                    )));
                }
            }
            std::path::Component::CurDir => {}
        }
    }
    let ext = rel
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "csv" | "tsv" | "parquet") {
        return Err(SqlError::Io(format!(
            "unsupported external file extension in SQL query: '{name}' (allowed: .csv, .tsv, .parquet)"
        )));
    }
    let Some(dir) = base_dir else {
        return Err(SqlError::Io(format!(
            "external file access in SQL query requires an explicit safe base directory: '{name}'"
        )));
    };
    let dir_str = dir.to_string_lossy();
    if is_unc_or_network_path(&dir_str) {
        return Err(SqlError::Io(
            "blocked UNC/network base directory for SQL query".to_owned(),
        ));
    }
    check_symlink_not_unc(dir, &dir_str)?;
    let canon_base = std::fs::canonicalize(dir)
        .map_err(|e| SqlError::Io(format!("invalid SQL base directory: {e}")))?;
    let joined = dir.join(rel);
    check_symlink_not_unc(&joined, name)?;
    let canon_target = std::fs::canonicalize(&joined)
        .map_err(|e| SqlError::Io(format!("cannot open '{name}': {e}")))?;
    if !canon_target.starts_with(&canon_base) {
        return Err(SqlError::Io(format!(
            "external file escapes SQL base directory: '{name}'"
        )));
    }
    Ok(canon_target)
}

/// Checks whether bytes begin with the Apache Parquet magic header `PAR1`.
pub fn is_parquet_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..4] == b"PAR1"
}

/// Columnar in-memory table populated from CSV/TSV or a workbook sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct SqlTable {
    pub name: String,
    pub columns: Vec<String>,
    rows: Vec<Vec<CellValue>>,
}

/// Result set returned by SQL execution functions.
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

    /// Formats result as TSV with header row.
    pub fn to_tsv(&self) -> String {
        let mut lines = Vec::with_capacity(1 + self.rows.len());
        lines.push(
            self.columns
                .iter()
                .map(|c| sanitize_tsv(c))
                .collect::<Vec<_>>()
                .join("\t"),
        );
        for row in &self.rows {
            let line = (0..self.columns.len())
                .map(|i| sanitize_tsv(&cell_to_string(row.get(i).unwrap_or(&CellValue::Empty))))
                .collect::<Vec<_>>()
                .join("\t");
            lines.push(line);
        }
        lines.join("\n")
    }

    /// Formats result as a JSON object with `columns` and `rows`.
    pub fn to_json(&self) -> String {
        let cols = self
            .columns
            .iter()
            .map(|c| format!("\"{}\"", json_escape(c)))
            .collect::<Vec<_>>()
            .join(",");
        let rows = self
            .rows
            .iter()
            .map(|r| {
                let vals = (0..self.columns.len())
                    .map(|i| cell_to_json(r.get(i).unwrap_or(&CellValue::Empty)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("[{vals}]")
            })
            .collect::<Vec<_>>()
            .join(",");
        format!("{{\"columns\":[{cols}],\"rows\":[{rows}]}}")
    }

    /// Formats result as a GitHub-flavored Markdown table.
    pub fn to_markdown(&self) -> String {
        if self.columns.is_empty() {
            return String::new();
        }
        let header = format!(
            "| {} |",
            self.columns
                .iter()
                .map(|c| escape_md(c))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let sep = format!(
            "| {} |",
            self.columns.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")
        );
        let mut lines = Vec::with_capacity(2 + self.rows.len());
        lines.push(header);
        lines.push(sep);
        for row in &self.rows {
            let line = (0..self.columns.len())
                .map(|i| escape_md(&cell_to_string(row.get(i).unwrap_or(&CellValue::Empty))))
                .collect::<Vec<_>>()
                .join(" | ");
            lines.push(format!("| {line} |"));
        }
        lines.join("\n")
    }
}

impl SqlTable {
    pub fn new(name: impl Into<String>, columns: Vec<String>, rows: Vec<Vec<CellValue>>) -> Self {
        Self {
            name: name.into(),
            columns,
            rows,
        }
    }

    pub fn from_csv(name: impl Into<String>, csv: &str) -> Result<Self, SqlError> {
        if is_parquet_magic(csv.as_bytes()) {
            return Err(SqlError::ParquetRequiresPlugin);
        }
        let clean = csv.strip_prefix('\u{feff}').unwrap_or(csv);
        let delim = detect_delimiter(clean);
        let mut parsed = parse_csv_strict(clean, delim)
            .map_err(|e| SqlError::Syntax(e.to_string()))?
            .into_iter()
            .filter(|r| r.iter().any(|f| !f.trim().is_empty()));
        let Some(columns) = parsed.next() else {
            return Err(SqlError::Syntax("empty CSV input".to_owned()));
        };
        let col_count = columns.len();
        let mut rows = Vec::new();
        for fields in parsed {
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

    /// Streams a CSV/TSV file from disk via `BufReader`. Checks raw `PAR1` magic bytes first
    /// so binary Parquet files either delegate to the Arrow Parquet reader (with feature `parquet`)
    /// or report `SqlError::ParquetRequiresPlugin` instead of a UTF-8 error.
    pub fn from_csv_file(name: impl Into<String>, path: impl AsRef<Path>) -> Result<Self, SqlError> {
        let name = name.into();
        let path = path.as_ref();
        let file = File::open(path).map_err(|e| SqlError::Io(e.to_string()))?;
        let file_len = file
            .metadata()
            .map_err(|e| SqlError::Io(e.to_string()))?
            .len();
        if file_len > MAX_SQL_CSV_BYTES {
            return Err(SqlError::Io(format!(
                "CSV file size {file_len} bytes exceeds limit ({MAX_SQL_CSV_BYTES} bytes)"
            )));
        }
        let mut probe = [0u8; 4];
        let mut file = file;
        let probe_len = file.read(&mut probe).map_err(|e| SqlError::Io(e.to_string()))?;
        if probe_len == 0 {
            return Err(SqlError::Syntax("empty CSV file".to_owned()));
        }
        if is_parquet_magic(&probe[..probe_len]) {
            return Self::from_parquet_file(name, path);
        }

        // Re-open so BufReader starts at byte 0 cleanly without needing Seek.
        let file = File::open(path).map_err(|e| SqlError::Io(e.to_string()))?;
        let mut reader = BufReader::new(file);
        let mut first_rec = String::new();
        if !read_csv_record(&mut reader, &mut first_rec)? {
            return Err(SqlError::Syntax("empty CSV file".to_owned()));
        }
        let header_clean = first_rec
            .strip_prefix('\u{feff}')
            .unwrap_or(&first_rec)
            .trim_end_matches(['\r', '\n']);
        let is_tsv = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tsv"));
        let delim = if is_tsv {
            '\t'
        } else {
            detect_delimiter(header_clean)
        };
        let columns = parse_csv_strict(header_clean, delim)
            .map_err(|e| SqlError::Syntax(e.to_string()))?
            .into_iter()
            .next()
            .unwrap_or_default();
        let col_count = columns.len();
        let mut rows = Vec::new();
        let mut buf = String::new();
        while read_csv_record(&mut reader, &mut buf)? {
            let trimmed = buf.trim_end_matches(['\r', '\n']);
            if !trimmed.trim().is_empty() {
                if let Some(fields) = parse_csv_strict(trimmed, delim)
                    .map_err(|e| SqlError::Syntax(e.to_string()))?
                    .into_iter()
                    .next()
                {
                    if fields.iter().any(|f| !f.trim().is_empty()) {
                        let mut row = Vec::with_capacity(col_count);
                        for i in 0..col_count {
                            row.push(
                                fields
                                    .get(i)
                                    .map_or(CellValue::Empty, |f| infer_csv_value(f)),
                            );
                        }
                        if rows.len() >= MAX_SQL_CSV_ROWS {
                            return Err(SqlError::Io(format!(
                                "CSV file exceeds maximum row limit ({MAX_SQL_CSV_ROWS})"
                            )));
                        }
                        rows.push(row);
                    }
                }
            }
            buf.clear();
        }
        Ok(Self {
            name,
            columns,
            rows,
        })
    }

    /// Reads an Apache Parquet file (`PAR1`) into a `SqlTable` when built with the optional
    /// `parquet` feature. Without that feature, returns `SqlError::ParquetRequiresPlugin`.
    #[cfg(feature = "parquet")]
    pub fn from_parquet_file(
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<Self, SqlError> {
        parquet_reader::read_parquet_table(name.into(), path.as_ref())
    }

    /// Reads an Apache Parquet file (`PAR1`) into a `SqlTable` when built with the optional
    /// `parquet` feature. Without that feature, returns `SqlError::ParquetRequiresPlugin`.
    #[cfg(not(feature = "parquet"))]
    pub fn from_parquet_file(
        _name: impl Into<String>,
        _path: impl AsRef<Path>,
    ) -> Result<Self, SqlError> {
        Err(SqlError::ParquetRequiresPlugin)
    }

    /// Builds a `SqlTable` from a workbook `SheetModel` (row 1 = headers, rows 2..N = data).
    /// Iterates only populated cells so sparse sheets with far coordinates cannot OOM.
    pub fn from_sheet(sheet: &SheetModel) -> Result<Self, SqlError> {
        if sheet.cells.is_empty() {
            return Ok(Self {
                name: sheet.name.clone(),
                columns: Vec::new(),
                rows: Vec::new(),
            });
        }
        let mut col_set = std::collections::BTreeSet::new();
        let mut headers: BTreeMap<u32, String> = BTreeMap::new();
        let mut data_rows: BTreeMap<u32, BTreeMap<u32, &CellValue>> = BTreeMap::new();
        for (coord, entry) in &sheet.cells {
            let r = coord.row0().get();
            let c = coord.col0().get();
            col_set.insert(c);
            if r == 0 {
                let txt = cell_to_string(&entry.value);
                let trimmed = txt.trim();
                if !trimmed.is_empty() {
                    headers.insert(c, trimmed.to_owned());
                }
            } else if !entry.value.is_empty() {
                data_rows.entry(r).or_default().insert(c, &entry.value);
            }
        }
        let col_indices: Vec<u32> = col_set.into_iter().collect();
        let width = col_indices.len();
        let columns: Vec<String> = col_indices
            .iter()
            .map(|&c| {
                headers
                    .remove(&c)
                    .unwrap_or_else(|| format!("col_{}", c + 1))
            })
            .collect();
        let mut rows = Vec::with_capacity(data_rows.len());
        for (_, row_map) in data_rows {
            let mut row = Vec::with_capacity(width);
            for &c in &col_indices {
                row.push(
                    row_map
                        .get(&c)
                        .map(|v| (*v).clone())
                        .unwrap_or(CellValue::Empty),
                );
            }
            rows.push(row);
        }
        Ok(Self {
            name: sheet.name.clone(),
            columns,
            rows,
        })
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn rows(&self) -> &[Vec<CellValue>] {
        &self.rows
    }
}

fn read_csv_record(reader: &mut impl BufRead, buf: &mut String) -> Result<bool, SqlError> {
    buf.clear();
    let mut raw: Vec<u8> = Vec::new();
    let mut in_quotes = false;
    let mut read_any = false;
    loop {
        let available = reader.fill_buf().map_err(|e| SqlError::Io(e.to_string()))?;
        if available.is_empty() {
            break;
        }
        let mut consumed = 0usize;
        let mut done = false;
        let mut saw_cr = false;
        while consumed < available.len() {
            let b = available[consumed];
            consumed += 1;
            read_any = true;
            if b == b'"' {
                in_quotes = !in_quotes;
                raw.push(b);
            } else if !in_quotes && b == b'\n' {
                raw.push(b);
                done = true;
                break;
            } else if !in_quotes && b == b'\r' {
                raw.push(b);
                saw_cr = true;
                done = true;
                break;
            } else {
                raw.push(b);
            }
        }
        reader.consume(consumed);
        if done {
            if saw_cr {
                let next = reader.fill_buf().map_err(|e| SqlError::Io(e.to_string()))?;
                if next.first() == Some(&b'\n') {
                    raw.push(b'\n');
                    reader.consume(1);
                }
            }
            break;
        }
    }
    if !read_any {
        return Ok(false);
    }
    let s = String::from_utf8(raw).map_err(|e| SqlError::Io(e.to_string()))?;
    buf.push_str(&s);
    Ok(true)
}

#[derive(Debug, Clone)]
struct BoundColumn {
    table_alias: String,
    table_name: String,
    col_name: String,
}

#[derive(Debug, Clone)]
struct WorkingTable {
    columns: Vec<BoundColumn>,
    rows: Vec<Vec<CellValue>>,
}

impl WorkingTable {
    fn from_sql_table(table: &SqlTable, alias: Option<&str>) -> Self {
        let al = alias.unwrap_or(&table.name).to_owned();
        let columns = table
            .columns
            .iter()
            .map(|c| BoundColumn {
                table_alias: al.clone(),
                table_name: table.name.clone(),
                col_name: c.clone(),
            })
            .collect();
        Self {
            columns,
            rows: table.rows.clone(),
        }
    }

    fn resolve_col(&self, expr: &str) -> Result<usize, SqlError> {
        let clean = strip_ident_quotes(expr);
        if let Some((qualifier, col)) = split_qualified(&clean) {
            let matches: Vec<usize> = self
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    eq_unicode_ci(&c.col_name, &col)
                        && (eq_unicode_ci(&c.table_alias, &qualifier)
                            || eq_unicode_ci(&c.table_name, &qualifier))
                })
                .map(|(i, _)| i)
                .collect();
            return match matches.as_slice() {
                [idx] => Ok(*idx),
                [] => Err(SqlError::UnknownColumn(clean)),
                _ => Err(SqlError::AmbiguousColumn(clean)),
            };
        }
        let matches: Vec<usize> = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| eq_unicode_ci(&c.col_name, &clean))
            .map(|(i, _)| i)
            .collect();
        match matches.as_slice() {
            [idx] => Ok(*idx),
            [] => Err(SqlError::UnknownColumn(clean)),
            _ => Err(SqlError::AmbiguousColumn(clean)),
        }
    }

    fn resolve_col_for_order(&self, expr: &str, out_cols: &[String]) -> Result<usize, SqlError> {
        let clean = strip_ident_quotes(expr);
        if let Some(idx) = out_cols.iter().position(|c| eq_unicode_ci(c, &clean)) {
            return Ok(idx);
        }
        if let Some((_, col)) = split_qualified(&clean) {
            if let Some(idx) = out_cols.iter().position(|c| eq_unicode_ci(c, &col)) {
                return Ok(idx);
            }
        }
        Err(SqlError::UnknownColumn(clean))
    }

    fn col_indices_for_star(&self, qualifier: Option<&str>) -> Result<Vec<usize>, SqlError> {
        let Some(q) = qualifier else {
            return Ok((0..self.columns.len()).collect());
        };
        let q_clean = strip_ident_quotes(q);
        let idxs: Vec<usize> = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                eq_unicode_ci(&c.table_alias, &q_clean)
                    || eq_unicode_ci(&c.table_name, &q_clean)
            })
            .map(|(i, _)| i)
            .collect();
        if idxs.is_empty() {
            return Err(SqlError::UnknownTable(q_clean));
        }
        Ok(idxs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JoinKind {
    Inner,
    Left,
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
    All(Vec<usize>),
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

/// Executes a SQL query against a single `SqlTable`.
pub fn execute_sql(table: &SqlTable, query: &str) -> Result<SqlResult, SqlError> {
    execute_sql_with_tables(std::slice::from_ref(table), query)
}

/// Executes a SQL query against multiple registered `SqlTable`s (supports `INNER`/`LEFT JOIN`).
pub fn execute_sql_with_tables(tables: &[SqlTable], query: &str) -> Result<SqlResult, SqlError> {
    execute_sql_internal(tables, query, None)
}

/// Executes a SQL query against multiple `SqlTable`s, resolving external CSV/TSV paths
/// relative to `base_dir`.
pub fn execute_sql_with_base_dir(
    tables: &[SqlTable],
    query: &str,
    base_dir: Option<&Path>,
) -> Result<SqlResult, SqlError> {
    execute_sql_internal(tables, query, base_dir)
}

/// Executes a SQL query against all sheets of a `WorkbookPackage`, optionally resolving
/// external CSV/TSV paths relative to `base_dir`.
pub fn execute_sql_workbook(
    pkg: &WorkbookPackage,
    query: &str,
    base_dir: Option<&Path>,
) -> Result<SqlResult, SqlError> {
    let mut tables = Vec::with_capacity(pkg.sheets.len());
    for sheet in &pkg.sheets {
        tables.push(SqlTable::from_sheet(sheet)?);
    }
    execute_sql_internal(&tables, query, base_dir)
}

fn execute_sql_internal(
    tables: &[SqlTable],
    query: &str,
    base_dir: Option<&Path>,
) -> Result<SqlResult, SqlError> {
    let q = query.trim().trim_end_matches(';').trim();
    let up = q.to_ascii_uppercase();
    if !up.starts_with("SELECT ")
        && !up.starts_with("SELECT\n")
        && !up.starts_with("SELECT\t")
        && !up.starts_with("SELECT\r")
    {
        return Err(SqlError::Syntax("query must start with SELECT".to_owned()));
    }
    let rest = &q[6..];
    let from_pos = find_keyword(rest, "FROM")
        .ok_or_else(|| SqlError::Syntax("missing FROM clause".to_owned()))?;
    let select_part = rest[..from_pos].trim();
    let after_from = rest[from_pos + 4..].trim();

    let where_pos = find_keyword(after_from, "WHERE");
    let group_pos = find_keyword(after_from, "GROUP BY");
    let order_pos = find_keyword(after_from, "ORDER BY");
    let limit_pos = find_keyword(after_from, "LIMIT");
    let offset_pos = find_keyword(after_from, "OFFSET");

    let end_from = [where_pos, group_pos, order_pos, limit_pos, offset_pos]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(after_from.len());
    let from_clause = after_from[..end_from].trim();

    let working = eval_from_and_joins(tables, from_clause, base_dir)?;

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

    let select_items = parse_select_list(&working, select_part)?;
    let has_agg = select_items
        .iter()
        .any(|it| matches!(it, SelectItem::Agg { .. }));

    // Filter rows via WHERE (OR of AND-groups).
    let mut filtered: Vec<&Vec<CellValue>> = if let Some(wp) = slice_clause(where_pos, 5) {
        let disj = parse_where_clause(&working, wp)?;
        working
            .rows
            .iter()
            .filter(|row| {
                disj.iter()
                    .any(|and_group| and_group.iter().all(|p| eval_predicate(row, p)))
            })
            .collect()
    } else {
        working.rows.iter().collect()
    };

    let group_cols: Vec<usize> = if let Some(gp) = slice_clause(group_pos, 8) {
        split_top_level_comma(gp)
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(|c| working.resolve_col(c))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    let (out_cols, mut out_rows) = if has_agg || !group_cols.is_empty() {
        eval_grouped(&working, &filtered, &select_items, &group_cols)?
    } else {
        let mut cols = Vec::new();
        let mut proj_idxs = Vec::new();
        for it in &select_items {
            match it {
                SelectItem::All(idxs) => {
                    for &i in idxs {
                        cols.push(working.columns[i].col_name.clone());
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

    // ORDER BY (supports multiple comma-separated sort keys)
    if let Some(op) = slice_clause(order_pos, 8) {
        let mut sort_keys: Vec<(usize, bool)> = Vec::new();
        for item in split_top_level_comma(op) {
            let trimmed = item.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (col_tok, dir_tok) = split_last_direction(trimmed);
            let ord_idx = working.resolve_col_for_order(col_tok, &out_cols)?;
            let desc = dir_tok.is_some_and(|d| d.eq_ignore_ascii_case("DESC"));
            sort_keys.push((ord_idx, desc));
        }
        if sort_keys.is_empty() {
            return Err(SqlError::Syntax("empty ORDER BY".to_owned()));
        }
        out_rows.sort_by(|a, b| {
            for &(idx, desc) in &sort_keys {
                let ord = cmp_cell(&a[idx], &b[idx]);
                if ord != Ordering::Equal {
                    return if desc { ord.reverse() } else { ord };
                }
            }
            Ordering::Equal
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

fn eval_from_and_joins(
    tables: &[SqlTable],
    from_clause: &str,
    base_dir: Option<&Path>,
) -> Result<WorkingTable, SqlError> {
    let (base_spec, mut rest) = split_next_join(from_clause);
    let (base_name, base_alias) = parse_table_ref(base_spec)?;
    let base_table = resolve_table_source(tables, &base_name, base_dir)?;
    let mut working = WorkingTable::from_sql_table(&base_table, base_alias.as_deref());

    while let Some((kind, after_join)) = rest {
        let (join_spec, next_rest) = split_next_join(after_join);
        let on_pos = find_keyword(join_spec, "ON")
            .ok_or_else(|| SqlError::Syntax("JOIN requires ON <left_col> = <right_col>".to_owned()))?;
        let right_ref = join_spec[..on_pos].trim();
        let on_expr = join_spec[on_pos + 2..].trim();
        let (lhs_raw, rhs_raw) = on_expr
            .split_once('=')
            .ok_or_else(|| SqlError::Syntax(format!("JOIN ON requires '=' condition: '{on_expr}'")))?;

        let (right_name, right_alias) = parse_table_ref(right_ref)?;
        let right_table = resolve_table_source(tables, &right_name, base_dir)?;
        let right_work = WorkingTable::from_sql_table(&right_table, right_alias.as_deref());

        let left_width = working.columns.len();
        let right_width = right_work.columns.len();
        let mut combined_cols = working.columns.clone();
        combined_cols.extend(right_work.columns.clone());
        let combined_meta = WorkingTable {
            columns: combined_cols.clone(),
            rows: Vec::new(),
        };

        // Resolve ON keys strictly across the combined schema so either side order works.
        let key_a = combined_meta.resolve_col(lhs_raw.trim())?;
        let key_b = combined_meta.resolve_col(rhs_raw.trim())?;
        let (left_key, right_key) = if key_a < left_width && key_b >= left_width {
            (key_a, key_b - left_width)
        } else if key_b < left_width && key_a >= left_width {
            (key_b, key_a - left_width)
        } else {
            return Err(SqlError::Syntax(format!(
                "JOIN ON must reference one column from each side: '{on_expr}'"
            )));
        };

        let mut right_index: std::collections::HashMap<GroupKey, Vec<usize>> =
            std::collections::HashMap::with_capacity(right_work.rows.len());
        for (ri, rrow) in right_work.rows.iter().enumerate() {
            let rval = rrow.get(right_key).unwrap_or(&CellValue::Empty);
            if let Some(k) = typed_join_key(rval) {
                right_index.entry(k).or_default().push(ri);
            }
        }

        let mut out_rows = Vec::new();
        for lrow in &working.rows {
            let lval = lrow.get(left_key).unwrap_or(&CellValue::Empty);
            let mut matched = false;
            if let Some(k) = typed_join_key(lval) {
                if let Some(ridxs) = right_index.get(&k) {
                    for &ri in ridxs {
                        if out_rows.len() >= MAX_SQL_JOIN_ROWS {
                            return Err(SqlError::Syntax(format!(
                                "JOIN result exceeds maximum row limit ({MAX_SQL_JOIN_ROWS})"
                            )));
                        }
                        matched = true;
                        let rrow = &right_work.rows[ri];
                        let mut merged = Vec::with_capacity(left_width + right_width);
                        merged.extend_from_slice(lrow);
                        merged.extend_from_slice(rrow);
                        out_rows.push(merged);
                    }
                }
            }
            if !matched && kind == JoinKind::Left {
                if out_rows.len() >= MAX_SQL_JOIN_ROWS {
                    return Err(SqlError::Syntax(format!(
                        "JOIN result exceeds maximum row limit ({MAX_SQL_JOIN_ROWS})"
                    )));
                }
                let mut merged = Vec::with_capacity(left_width + right_width);
                merged.extend_from_slice(lrow);
                merged.resize(left_width + right_width, CellValue::Empty);
                out_rows.push(merged);
            }
        }

        working = WorkingTable {
            columns: combined_cols,
            rows: out_rows,
        };
        rest = next_rest;
    }

    Ok(working)
}

fn split_next_join(s: &str) -> (&str, Option<(JoinKind, &str)>) {
    let candidates = [
        ("LEFT OUTER JOIN", JoinKind::Left, 15usize),
        ("LEFT JOIN", JoinKind::Left, 9usize),
        ("INNER JOIN", JoinKind::Inner, 10usize),
        ("JOIN", JoinKind::Inner, 4usize),
    ];
    let mut best: Option<(usize, JoinKind, usize)> = None;
    for (kw, kind, len) in candidates {
        if let Some(pos) = find_keyword(s, kw) {
            match best {
                Some((bpos, _, blen)) if pos > bpos || (pos == bpos && len <= blen) => {}
                _ => best = Some((pos, kind, len)),
            }
        }
    }
    if let Some((pos, kind, len)) = best {
        (s[..pos].trim(), Some((kind, s[pos + len..].trim())))
    } else {
        (s.trim(), None)
    }
}

fn parse_table_ref(raw: &str) -> Result<(String, Option<String>), SqlError> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(SqlError::Syntax("missing table name".to_owned()));
    }
    let tokens = split_tokens_preserve_quotes(t);
    if tokens.is_empty() {
        return Err(SqlError::Syntax("missing table name".to_owned()));
    }
    let name = strip_ident_quotes(tokens[0]);
    let alias = match tokens.len() {
        1 => None,
        2 => Some(strip_ident_quotes(tokens[1])),
        3 if tokens[1].eq_ignore_ascii_case("AS") => Some(strip_ident_quotes(tokens[2])),
        _ => {
            return Err(SqlError::Syntax(format!("invalid table reference: '{t}'")));
        }
    };
    Ok((name, alias))
}

fn resolve_table_source(
    tables: &[SqlTable],
    name: &str,
    base_dir: Option<&Path>,
) -> Result<SqlTable, SqlError> {
    if name == "*" {
        if let Some(first) = tables.first() {
            return Ok(first.clone());
        }
        return Err(SqlError::UnknownTable("*".to_owned()));
    }
    if let Some(found) = tables.iter().find(|t| eq_unicode_ci(&t.name, name)) {
        return Ok(found.clone());
    }
    // Check external CSV / TSV / Parquet file paths with strict containment checks.
    let lower = name.to_ascii_lowercase();
    let looks_like_file = lower.ends_with(".csv")
        || lower.ends_with(".tsv")
        || lower.ends_with(".parquet")
        || name.contains('/')
        || name.contains('\\')
        || is_unc_or_network_path(name)
        || name.contains("..");
    if looks_like_file {
        let candidate = resolve_safe_external_path(name, base_dir)?;
        let stem = Path::new(name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(name);
        if lower.ends_with(".parquet") {
            return SqlTable::from_parquet_file(stem, &candidate);
        }
        return SqlTable::from_csv_file(stem, &candidate);
    }
    Err(SqlError::UnknownTable(name.to_owned()))
}

fn eq_unicode_ci(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn norm_f64_bits(n: f64) -> u64 {
    if n == 0.0 {
        0.0_f64.to_bits()
    } else {
        n.to_bits()
    }
}

fn typed_join_key(v: &CellValue) -> Option<GroupKey> {
    match v {
        CellValue::Empty => None,
        CellValue::Number(x) if x.is_finite() => Some(GroupKey::Number(norm_f64_bits(*x))),
        CellValue::Number(_) => None,
        CellValue::Bool(b) => Some(GroupKey::Bool(*b)),
        CellValue::Text(s) => Some(GroupKey::Text(s.to_lowercase())),
        CellValue::Error(e) => Some(GroupKey::Error(e.as_str().to_owned())),
        CellValue::Array { .. } | CellValue::Image(_) => {
            Some(GroupKey::Text(cell_to_string(v).to_lowercase()))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum GroupKey {
    Null,
    Bool(bool),
    Number(u64),
    Text(String),
    Error(String),
}

fn eval_grouped(
    working: &WorkingTable,
    rows: &[&Vec<CellValue>],
    select_items: &[SelectItem],
    group_cols: &[usize],
) -> Result<(Vec<String>, Vec<Vec<CellValue>>), SqlError> {
    let mut groups: BTreeMap<Vec<GroupKey>, Vec<&Vec<CellValue>>> = BTreeMap::new();
    if group_cols.is_empty() {
        groups.insert(Vec::new(), rows.to_vec());
    } else {
        for &r in rows {
            let key: Vec<GroupKey> = group_cols
                .iter()
                .map(|&ci| match r.get(ci).unwrap_or(&CellValue::Empty) {
                    CellValue::Empty => GroupKey::Null,
                    CellValue::Bool(b) => GroupKey::Bool(*b),
                    CellValue::Number(n) if n.is_finite() => GroupKey::Number(norm_f64_bits(*n)),
                    CellValue::Error(e) => GroupKey::Error(e.as_str().to_owned()),
                    other => GroupKey::Text(cell_to_string(other)),
                })
                .collect();
            groups.entry(key).or_default().push(r);
        }
    }

    let mut out_cols = Vec::new();
    for it in select_items {
        match it {
            SelectItem::All(idxs) => {
                for &i in idxs {
                    out_cols.push(working.columns[i].col_name.clone());
                }
            }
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
                SelectItem::All(idxs) => {
                    if let Some(first) = g_rows.first() {
                        for &i in idxs {
                            out_row.push(first.get(i).cloned().unwrap_or(CellValue::Empty));
                        }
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

fn parse_select_list(working: &WorkingTable, part: &str) -> Result<Vec<SelectItem>, SqlError> {
    let mut items = Vec::new();
    for raw in split_top_level_comma(part) {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if t == "*" {
            items.push(SelectItem::All(working.col_indices_for_star(None)?));
            continue;
        }
        if let Some(prefix) = t.strip_suffix(".*") {
            items.push(SelectItem::All(working.col_indices_for_star(Some(prefix))?));
            continue;
        }
        let (expr, alias_opt) = if let Some(pos) = find_keyword(t, "AS") {
            (
                t[..pos].trim(),
                Some(strip_ident_quotes(t[pos + 2..].trim())),
            )
        } else {
            (t, None)
        };
        if let Some((lp, rp)) = find_unquoted_agg_parens(expr) {
            let fn_name = expr[..lp].trim().to_ascii_uppercase();
            let arg = expr[lp + 1..rp].trim();
            let kind = match fn_name.as_str() {
                "COUNT" if arg == "*" => AggKind::CountAll,
                "COUNT" => AggKind::CountCol(working.resolve_col(arg)?),
                "SUM" => AggKind::Sum(working.resolve_col(arg)?),
                "AVG" => AggKind::Avg(working.resolve_col(arg)?),
                "MIN" => AggKind::Min(working.resolve_col(arg)?),
                "MAX" => AggKind::Max(working.resolve_col(arg)?),
                _ => return Err(SqlError::Syntax(format!("unsupported aggregate: {fn_name}"))),
            };
            items.push(SelectItem::Agg {
                kind,
                alias: alias_opt.unwrap_or_else(|| expr.to_owned()),
            });
            continue;
        }
        let idx = working.resolve_col(expr)?;
        items.push(SelectItem::Column {
            idx,
            alias: alias_opt.unwrap_or_else(|| working.columns[idx].col_name.clone()),
        });
    }
    if items.is_empty() {
        return Err(SqlError::Syntax("empty SELECT list".to_owned()));
    }
    Ok(items)
}

fn parse_where_clause(working: &WorkingTable, clause: &str) -> Result<Vec<Vec<Predicate>>, SqlError> {
    let mut disj = Vec::new();
    for or_part in split_keyword(clause, "OR") {
        let mut conj = Vec::new();
        for and_part in split_keyword(&or_part, "AND") {
            let trimmed = and_part.trim();
            if !trimmed.is_empty() {
                conj.push(parse_predicate(working, trimmed)?);
            }
        }
        if !conj.is_empty() {
            disj.push(conj);
        }
    }
    Ok(disj)
}

fn parse_predicate(working: &WorkingTable, s: &str) -> Result<Predicate, SqlError> {
    if let Some(pos) = find_keyword(s, "LIKE") {
        let col = working.resolve_col(&s[..pos])?;
        let rhs = strip_string_quotes(s[pos + 4..].trim());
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
        if let Some((lhs, rhs_raw)) = split_top_level_op(s, sym) {
            let col = working.resolve_col(lhs)?;
            let rhs_clean = strip_string_quotes(rhs_raw.trim());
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
    if matches!(cell, CellValue::Empty) {
        return false;
    }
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
    let ls = cell_to_string(cell).to_lowercase();
    let rs = p.rhs.to_lowercase();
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
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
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
            .to_lowercase()
            .cmp(&cell_to_string(b).to_lowercase()),
    }
}

fn find_unquoted_agg_parens(expr: &str) -> Option<(usize, usize)> {
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut lp = None;
    let mut rp = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                if bytes.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' | b'`' => quote = Some(b),
            b'(' if lp.is_none() => lp = Some(i),
            b')' => rp = Some(i),
            _ => {}
        }
        i += 1;
    }
    let (l, r) = (lp?, rp?);
    if l < r && expr[r + 1..].trim().is_empty() {
        Some((l, r))
    } else {
        None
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

fn cell_to_json(v: &CellValue) -> String {
    match v {
        CellValue::Empty => "null".to_owned(),
        CellValue::Number(n) => {
            if !n.is_finite() {
                "null".to_owned()
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
        CellValue::Text(s) => format!("\"{}\"", json_escape(s)),
        CellValue::Error(e) => format!("\"{}\"", json_escape(e.as_str())),
        _ => "null".to_owned(),
    }
}

fn sanitize_tsv(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

fn escape_md(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn strip_ident_quotes(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 {
        let bytes = t.as_bytes();
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if first == b'"' && last == b'"' {
            return t[1..t.len() - 1].replace("\"\"", "\"");
        }
        if first == b'`' && last == b'`' {
            return t[1..t.len() - 1].replace("``", "`");
        }
        if first == b'\'' && last == b'\'' {
            return t[1..t.len() - 1].replace("''", "'");
        }
    }
    t.to_owned()
}

fn strip_string_quotes(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') {
        return t[1..t.len() - 1].replace("''", "'");
    }
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        return t[1..t.len() - 1].replace("\"\"", "\"");
    }
    t.to_owned()
}

fn split_qualified(s: &str) -> Option<(String, String)> {
    let (lhs, rhs) = s.rsplit_once('.')?;
    Some((strip_ident_quotes(lhs), strip_ident_quotes(rhs)))
}

fn split_last_direction(s: &str) -> (&str, Option<&str>) {
    let tokens = split_tokens_preserve_quotes(s);
    if tokens.len() >= 2 {
        let last = tokens[tokens.len() - 1];
        if last.eq_ignore_ascii_case("ASC") || last.eq_ignore_ascii_case("DESC") {
            let cut = s.len() - last.len();
            return (s[..cut].trim(), Some(last));
        }
    }
    (s.trim(), None)
}

fn split_tokens_preserve_quotes(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        let mut quote: Option<u8> = None;
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == q {
                    if bytes.get(i + 1) == Some(&q) {
                        i += 2;
                        continue;
                    }
                    quote = None;
                }
                i += 1;
            } else if b == b'\'' || b == b'"' || b == b'`' {
                quote = Some(b);
                i += 1;
            } else if b.is_ascii_whitespace() {
                break;
            } else {
                i += 1;
            }
        }
        out.push(&s[start..i]);
    }
    out
}

fn split_top_level_comma(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                if bytes.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                quote = None;
            }
        } else {
            match b {
                b'\'' | b'"' | b'`' => quote = Some(b),
                b'(' => paren += 1,
                b')' => paren -= 1,
                b',' if paren == 0 => {
                    out.push(&s[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

fn split_top_level_op<'a>(s: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let bytes = s.as_bytes();
    let ob = op.as_bytes();
    let mut quote: Option<u8> = None;
    let mut paren = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                if bytes.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' | b'`' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren -= 1,
            _ if paren == 0 && bytes[i..].starts_with(ob) => {
                return Some((s[..i].trim(), s[i + ob.len()..].trim()));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_keyword(haystack: &str, kw: &str) -> Option<usize> {
    let up = haystack.to_ascii_uppercase();
    let ku = kw.to_ascii_uppercase();
    let bytes = up.as_bytes();
    let kb = ku.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren = 0i32;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                if bytes.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'(' {
            paren += 1;
            i += 1;
            continue;
        }
        if b == b')' {
            paren -= 1;
            i += 1;
            continue;
        }
        if paren == 0 && bytes[i..].starts_with(kb) {
            let end = i + kb.len();
            if up.is_char_boundary(i) && up.is_char_boundary(end) {
                let prev_ok = up[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_');
                let next_ok = up[end..]
                    .chars()
                    .next()
                    .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_');
                if prev_ok && next_ok {
                    return Some(i);
                }
            }
        }
        i += 1;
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

#[cfg(feature = "parquet")]
mod parquet_reader {
    use std::fs::File;
    use std::path::Path;

    use arrow_array::array::{
        Array, BooleanArray, Date32Array, Date64Array, DictionaryArray, Float32Array, Float64Array,
        Int16Array, Int32Array, Int64Array, Int8Array, LargeStringArray, NullArray, StringArray,
        StringViewArray, TimestampMicrosecondArray, TimestampMillisecondArray,
        TimestampNanosecondArray, TimestampSecondArray, UInt16Array, UInt32Array, UInt64Array,
        UInt8Array,
    };
    use arrow_array::types::{
        Int16Type, Int32Type, Int64Type, Int8Type, UInt16Type, UInt32Type, UInt64Type, UInt8Type,
    };
    use engine_core::CellValue;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    use super::{SqlError, SqlTable};

    pub(super) fn read_parquet_table(name: String, path: &Path) -> Result<SqlTable, SqlError> {
        let file = File::open(path).map_err(|e| SqlError::Io(format!("parquet open error: {e}")))?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)
            .map_err(|e| SqlError::Io(format!("parquet read error: {e}")))?;
        let schema = builder.schema().clone();
        let columns: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
        let reader = builder
            .build()
            .map_err(|e| SqlError::Io(format!("parquet reader build error: {e}")))?;

        let mut rows: Vec<Vec<CellValue>> = Vec::new();
        for batch_res in reader {
            let batch =
                batch_res.map_err(|e| SqlError::Io(format!("parquet batch error: {e}")))?;
            let num_rows = batch.num_rows();
            let num_cols = batch.num_columns();
            rows.reserve(num_rows);
            for r in 0..num_rows {
                let mut row = Vec::with_capacity(num_cols);
                for c in 0..num_cols {
                    row.push(array_value_to_cell(batch.column(c).as_ref(), r));
                }
                rows.push(row);
            }
        }

        Ok(SqlTable::new(name, columns, rows))
    }

    fn array_value_to_cell(array: &dyn Array, row: usize) -> CellValue {
        if array.is_null(row) {
            return CellValue::Empty;
        }
        let any = array.as_any();

        if any.downcast_ref::<NullArray>().is_some() {
            return CellValue::Empty;
        }
        if let Some(a) = any.downcast_ref::<BooleanArray>() {
            return CellValue::Bool(a.value(row));
        }
        if let Some(a) = any.downcast_ref::<Int8Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<Int16Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<Int32Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<Int64Array>() {
            const MAX_SAFE_INT: u64 = 1_u64 << 53;
            let v = a.value(row);
            return if v.unsigned_abs() > MAX_SAFE_INT {
                CellValue::Text(v.to_string())
            } else {
                CellValue::number(v as f64)
            };
        }
        if let Some(a) = any.downcast_ref::<UInt8Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<UInt16Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<UInt32Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<UInt64Array>() {
            const MAX_SAFE_INT: u64 = 1_u64 << 53;
            let v = a.value(row);
            return if v > MAX_SAFE_INT {
                CellValue::Text(v.to_string())
            } else {
                CellValue::number(v as f64)
            };
        }
        if let Some(a) = any.downcast_ref::<Float32Array>() {
            return CellValue::number(a.value(row) as f64);
        }
        if let Some(a) = any.downcast_ref::<Float64Array>() {
            return CellValue::number(a.value(row));
        }
        if let Some(a) = any.downcast_ref::<StringArray>() {
            return CellValue::Text(a.value(row).to_owned());
        }
        if let Some(a) = any.downcast_ref::<LargeStringArray>() {
            return CellValue::Text(a.value(row).to_owned());
        }
        if let Some(a) = any.downcast_ref::<StringViewArray>() {
            return CellValue::Text(a.value(row).to_owned());
        }
        if let Some(a) = any.downcast_ref::<Date32Array>() {
            return CellValue::Text(format_date_days(a.value(row) as i64));
        }
        if let Some(a) = any.downcast_ref::<Date64Array>() {
            return CellValue::Text(format_timestamp_millis(a.value(row), None, true));
        }
        if let Some(a) = any.downcast_ref::<TimestampSecondArray>() {
            return CellValue::Text(format_timestamp_parts(a.value(row), 0, 0, a.timezone()));
        }
        if let Some(a) = any.downcast_ref::<TimestampMillisecondArray>() {
            return CellValue::Text(format_timestamp_millis(a.value(row), a.timezone(), false));
        }
        if let Some(a) = any.downcast_ref::<TimestampMicrosecondArray>() {
            let v = a.value(row);
            let secs = v.div_euclid(1_000_000);
            let micros = v.rem_euclid(1_000_000) as u32;
            return CellValue::Text(format_timestamp_parts(secs, micros, 6, a.timezone()));
        }
        if let Some(a) = any.downcast_ref::<TimestampNanosecondArray>() {
            let v = a.value(row);
            let secs = v.div_euclid(1_000_000_000);
            let nanos = v.rem_euclid(1_000_000_000) as u32;
            return CellValue::Text(format_timestamp_parts(secs, nanos, 9, a.timezone()));
        }

        macro_rules! try_dict {
            ($($kt:ty),+ $(,)?) => {
                $(
                    if let Some(d) = any.downcast_ref::<DictionaryArray<$kt>>() {
                        let raw_key = d.keys().value(row);
                        return match usize::try_from(raw_key) {
                            Ok(key_idx) if key_idx < d.values().len() => {
                                array_value_to_cell(d.values().as_ref(), key_idx)
                            }
                            _ => CellValue::Empty,
                        };
                    }
                )+
            };
        }
        try_dict!(
            Int8Type, Int16Type, Int32Type, Int64Type, UInt8Type, UInt16Type, UInt32Type,
            UInt64Type
        );

        CellValue::Text(format!("<unsupported:{:?}>", array.data_type()))
    }

    /// Howard Hinnant's proleptic Gregorian `civil_from_days` algorithm (zero deps).
    fn civil_from_days(days_since_unix_epoch: i64) -> (i64, u32, u32) {
        let z = days_since_unix_epoch + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        (year, m as u32, d as u32)
    }

    fn format_date_days(days: i64) -> String {
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn format_timestamp_millis(ms: i64, tz: Option<&str>, date_only_if_midnight: bool) -> String {
        let secs = ms.div_euclid(1_000);
        let rem_ms = ms.rem_euclid(1_000) as u32;
        if date_only_if_midnight && secs.rem_euclid(86_400) == 0 && rem_ms == 0 {
            return format_date_days(secs.div_euclid(86_400));
        }
        format_timestamp_parts(secs, rem_ms, 3, tz)
    }

    fn format_timestamp_parts(secs: i64, frac: u32, frac_width: usize, tz: Option<&str>) -> String {
        let days = secs.div_euclid(86_400);
        let sec_of_day = secs.rem_euclid(86_400) as u32;
        let hour = sec_of_day / 3600;
        let minute = (sec_of_day % 3600) / 60;
        let second = sec_of_day % 60;
        let (y, m, d) = civil_from_days(days);
        let suffix = match tz {
            Some(t) if t.eq_ignore_ascii_case("UTC") || t == "+00:00" || t == "-00:00" => {
                "Z".to_owned()
            }
            Some(t) if !t.is_empty() => {
                if t.starts_with('+') || t.starts_with('-') {
                    t.to_owned()
                } else {
                    format!(" {t}")
                }
            }
            _ => String::new(),
        };
        if frac == 0 || frac_width == 0 {
            format!("{y:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}{suffix}")
        } else {
            let frac_full = format!("{frac:0width$}", width = frac_width);
            let frac_trimmed = frac_full.trim_end_matches('0');
            format!(
                "{y:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}.{frac_trimmed}{suffix}"
            )
        }
    }
}
