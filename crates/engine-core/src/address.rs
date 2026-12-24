#![forbid(unsafe_code)]

use crate::error::CellError;

/// Maximum 1-based row index (`1..=1_048_576`).
pub const MAX_ROWS: u32 = 1_048_576;
/// Maximum 1-based column index (`1..=16_384`, `XFD`).
pub const MAX_COLS: u32 = 16_384;

/// Validated 1-based cell coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellCoord {
    pub row: u32,
    pub col: u32,
}

impl CellCoord {
    pub fn new(row: u32, col: u32) -> Result<Self, CellError> {
        if row == 0 || row > MAX_ROWS || col == 0 || col > MAX_COLS {
            return Err(CellError::Ref);
        }
        Ok(Self { row, col })
    }

    pub fn format_a1(self) -> String {
        let col_str = col_index_to_label(self.col).unwrap_or_default();
        format!("{col_str}{}", self.row)
    }

    pub fn format(self) -> String {
        self.format_a1()
    }
}

/// A1 reference with absolute/relative flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct A1Ref {
    pub coord: CellCoord,
    pub abs_row: bool,
    pub abs_col: bool,
}

impl A1Ref {
    pub fn new(row: u32, col: u32, abs_row: bool, abs_col: bool) -> Result<Self, CellError> {
        Ok(Self {
            coord: CellCoord::new(row, col)?,
            abs_row,
            abs_col,
        })
    }

    pub fn format(self) -> String {
        let col_prefix = if self.abs_col { "$" } else { "" };
        let row_prefix = if self.abs_row { "$" } else { "" };
        let col_str = col_index_to_label(self.coord.col).unwrap_or_default();
        format!("{col_prefix}{col_str}{row_prefix}{}", self.coord.row)
    }
}

/// Rectangular A1 range reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeRef {
    pub start: A1Ref,
    pub end: A1Ref,
}

impl RangeRef {
    pub const fn new(start: A1Ref, end: A1Ref) -> Self {
        Self { start, end }
    }

    /// Normalizes start/end so start is top-left and end is bottom-right.
    pub fn normalized(self) -> Self {
        let (r1, ar1, r2, ar2) = if self.start.coord.row <= self.end.coord.row {
            (
                self.start.coord.row,
                self.start.abs_row,
                self.end.coord.row,
                self.end.abs_row,
            )
        } else {
            (
                self.end.coord.row,
                self.end.abs_row,
                self.start.coord.row,
                self.start.abs_row,
            )
        };
        let (c1, ac1, c2, ac2) = if self.start.coord.col <= self.end.coord.col {
            (
                self.start.coord.col,
                self.start.abs_col,
                self.end.coord.col,
                self.end.abs_col,
            )
        } else {
            (
                self.end.coord.col,
                self.end.abs_col,
                self.start.coord.col,
                self.start.abs_col,
            )
        };
        Self {
            start: A1Ref {
                coord: CellCoord { row: r1, col: c1 },
                abs_row: ar1,
                abs_col: ac1,
            },
            end: A1Ref {
                coord: CellCoord { row: r2, col: c2 },
                abs_row: ar2,
                abs_col: ac2,
            },
        }
    }

    pub fn format(self) -> String {
        format!("{}:{}", self.start.format(), self.end.format())
    }
}

/// 3D sheet span reference (`Sheet1:Sheet3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRangeRef {
    pub start_sheet: String,
    pub end_sheet: String,
}

impl SheetRangeRef {
    pub fn new(start_sheet: impl Into<String>, end_sheet: impl Into<String>) -> Self {
        Self {
            start_sheet: start_sheet.into(),
            end_sheet: end_sheet.into(),
        }
    }
}

/// Converts a 1-based column index (`1..=16_384`) to uppercase ASCII column letters (`A..=XFD`).
pub fn col_index_to_label(col: u32) -> Result<String, CellError> {
    if col == 0 || col > MAX_COLS {
        return Err(CellError::Ref);
    }
    let mut n = col;
    let mut buf = [0u8; 4];
    let mut len = 0;
    while n > 0 {
        n -= 1;
        buf[len] = b'A' + (n % 26) as u8;
        len += 1;
        n /= 26;
    }
    buf[..len].reverse();
    Ok(String::from_utf8_lossy(&buf[..len]).into_owned())
}

/// Parses ASCII case-insensitive column letters (`A..=XFD`) to a 1-based index.
pub fn col_label_to_index(label: &str) -> Result<u32, CellError> {
    if label.is_empty() || label.len() > 3 {
        return Err(CellError::Ref);
    }
    let mut acc: u32 = 0;
    for b in label.bytes() {
        let up = b.to_ascii_uppercase();
        if !up.is_ascii_uppercase() {
            return Err(CellError::Ref);
        }
        acc = acc
            .checked_mul(26)
            .and_then(|v| v.checked_add((up - b'A' + 1) as u32))
            .ok_or(CellError::Ref)?;
    }
    if acc == 0 || acc > MAX_COLS {
        return Err(CellError::Ref);
    }
    Ok(acc)
}

/// Parses a single A1 cell reference (`[$]COL[$]ROW`) with strict bounds and no leading zeros.
pub fn parse_a1_ref(raw: &str) -> Result<A1Ref, CellError> {
    let bytes = raw.as_bytes();
    let mut i = 0;
    if bytes.is_empty() {
        return Err(CellError::Ref);
    }

    let abs_col = if bytes[i] == b'$' {
        i += 1;
        true
    } else {
        false
    };

    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start {
        return Err(CellError::Ref);
    }
    let col = col_label_to_index(&raw[col_start..i])?;

    let abs_row = if i < bytes.len() && bytes[i] == b'$' {
        i += 1;
        true
    } else {
        false
    };

    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == row_start || i != bytes.len() {
        return Err(CellError::Ref);
    }
    let row_str = &raw[row_start..i];
    if row_str.starts_with('0') {
        return Err(CellError::Ref);
    }
    let row = row_str.parse::<u32>().map_err(|_| CellError::Ref)?;
    A1Ref::new(row, col, abs_row, abs_col)
}

/// Parses and resolves an R1C1 cell reference relative to a 1-based origin cell.
pub fn resolve_r1c1_ref(raw: &str, origin: CellCoord) -> Result<CellCoord, CellError> {
    let bytes = raw.as_bytes();
    let mut i = 0;
    if i >= bytes.len() || !bytes[i].eq_ignore_ascii_case(&b'R') {
        return Err(CellError::Ref);
    }
    i += 1;
    let row = parse_r1c1_axis(bytes, &mut i, origin.row, MAX_ROWS)?;

    if i >= bytes.len() || !bytes[i].eq_ignore_ascii_case(&b'C') {
        return Err(CellError::Ref);
    }
    i += 1;
    let col = parse_r1c1_axis(bytes, &mut i, origin.col, MAX_COLS)?;

    if i != bytes.len() {
        return Err(CellError::Ref);
    }
    CellCoord::new(row, col)
}

fn parse_r1c1_axis(bytes: &[u8], idx: &mut usize, origin: u32, max: u32) -> Result<u32, CellError> {
    if *idx < bytes.len() && bytes[*idx] == b'[' {
        *idx += 1;
        let start = *idx;
        if *idx < bytes.len() && (bytes[*idx] == b'-' || bytes[*idx] == b'+') {
            *idx += 1;
        }
        let num_start = *idx;
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            *idx += 1;
        }
        if *idx == num_start || *idx >= bytes.len() || bytes[*idx] != b']' {
            return Err(CellError::Ref);
        }
        let offset_str = std::str::from_utf8(&bytes[start..*idx]).map_err(|_| CellError::Ref)?;
        *idx += 1;
        let offset = offset_str.parse::<i64>().map_err(|_| CellError::Ref)?;
        let resolved = i64::from(origin) + offset;
        if resolved < 1 || resolved > i64::from(max) {
            return Err(CellError::Ref);
        }
        Ok(resolved as u32)
    } else if *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
        let start = *idx;
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            *idx += 1;
        }
        let num_str = std::str::from_utf8(&bytes[start..*idx]).map_err(|_| CellError::Ref)?;
        if num_str.starts_with('0') {
            return Err(CellError::Ref);
        }
        let val = num_str.parse::<u32>().map_err(|_| CellError::Ref)?;
        if val < 1 || val > max {
            return Err(CellError::Ref);
        }
        Ok(val)
    } else {
        Ok(origin)
    }
}

/// Validates a worksheet tab name (1..=31 Unicode scalar values, no `\ / ? * [ ] :`).
pub fn is_valid_sheet_name(name: &str) -> bool {
    let count = name.chars().count();
    if count == 0 || count > 31 {
        return false;
    }
    !name
        .chars()
        .any(|c| matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
}

/// Formats a worksheet name for use in A1/R1C1 references, quoting and escaping `'` -> `''` as needed.
pub fn format_sheet_name(name: &str) -> String {
    if !needs_sheet_quoting(name) {
        return name.to_owned();
    }
    let escaped = name.replace('\'', "''");
    format!("'{escaped}'")
}

/// Unescapes a potentially single-quoted worksheet name prefix.
pub fn unescape_sheet_name(raw: &str) -> String {
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else {
        raw.to_owned()
    }
}

fn needs_sheet_quoting(name: &str) -> bool {
    if name.is_empty() {
        return true;
    }
    let mut chars = name.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return true,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return true;
    }
    if chars.any(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
        return true;
    }
    if name.eq_ignore_ascii_case("TRUE")
        || name.eq_ignore_ascii_case("FALSE")
        || name.eq_ignore_ascii_case("R")
        || name.eq_ignore_ascii_case("C")
        || name.eq_ignore_ascii_case("RC")
    {
        return true;
    }
    if parse_a1_ref(name).is_ok() {
        return true;
    }
    false
}
