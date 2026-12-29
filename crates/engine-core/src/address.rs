#![forbid(unsafe_code)]

use std::fmt;
use std::num::NonZeroU32;
use std::ops::Range;

use crate::error::CellError;

/// Maximum 1-based row index (`1..=1_048_576`).
pub const MAX_ROWS: u32 = 1_048_576;
/// Maximum 1-based column index (`1..=16_384`, `XFD`).
pub const MAX_COLS: u32 = 16_384;

/// Validated 1-based Excel/OOXML row index (`1..=MAX_ROWS`).
///
/// Backed by a private [`NonZeroU32`] so `0` is unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Row1(NonZeroU32);

impl Row1 {
    pub const MIN: Self = match NonZeroU32::new(1) {
        Some(v) => Self(v),
        None => panic!("1 is non-zero"),
    };
    pub const MAX: Self = match NonZeroU32::new(MAX_ROWS) {
        Some(v) => Self(v),
        None => panic!("MAX_ROWS is non-zero"),
    };

    pub const fn new(row: u32) -> Result<Self, CellError> {
        if row > MAX_ROWS {
            return Err(CellError::Ref);
        }
        match NonZeroU32::new(row) {
            Some(v) => Ok(Self(v)),
            None => Err(CellError::Ref),
        }
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }

    /// Converts to a 0-based row index.
    ///
    /// Infallible because `Row1` guarantees `1..=MAX_ROWS`, so `row - 1` cannot
    /// underflow and always lies in `0..MAX_ROWS`.
    pub const fn to_zero_based(self) -> Row0 {
        Row0(self.0.get() - 1)
    }
}

impl fmt::Display for Row1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<u32> for Row1 {
    type Error = CellError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Row1> for u32 {
    fn from(value: Row1) -> Self {
        value.get()
    }
}

impl From<Row1> for Row0 {
    fn from(value: Row1) -> Self {
        value.to_zero_based()
    }
}

impl TryFrom<Row0> for Row1 {
    type Error = CellError;

    fn try_from(value: Row0) -> Result<Self, Self::Error> {
        value.to_one_based()
    }
}

/// Validated 0-based internal grid/UI row index (`0..MAX_ROWS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Row0(u32);

impl Row0 {
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(MAX_ROWS - 1);

    pub const fn new(row: u32) -> Result<Self, CellError> {
        if row >= MAX_ROWS {
            return Err(CellError::Ref);
        }
        Ok(Self(row))
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    pub const fn to_one_based(self) -> Result<Row1, CellError> {
        match self.0.checked_add(1) {
            Some(v) => Row1::new(v),
            None => Err(CellError::Ref),
        }
    }
}

impl fmt::Display for Row0 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<u32> for Row0 {
    type Error = CellError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Row0> for u32 {
    fn from(value: Row0) -> Self {
        value.get()
    }
}

/// Validated 1-based Excel/OOXML column index (`1..=MAX_COLS`).
///
/// Backed by a private [`NonZeroU32`] so `0` is unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Col1(NonZeroU32);

impl Col1 {
    pub const MIN: Self = match NonZeroU32::new(1) {
        Some(v) => Self(v),
        None => panic!("1 is non-zero"),
    };
    pub const MAX: Self = match NonZeroU32::new(MAX_COLS) {
        Some(v) => Self(v),
        None => panic!("MAX_COLS is non-zero"),
    };

    pub const fn new(col: u32) -> Result<Self, CellError> {
        if col > MAX_COLS {
            return Err(CellError::Ref);
        }
        match NonZeroU32::new(col) {
            Some(v) => Ok(Self(v)),
            None => Err(CellError::Ref),
        }
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }

    /// Converts to a 0-based column index.
    ///
    /// Infallible because `Col1` guarantees `1..=MAX_COLS`, so `col - 1` cannot
    /// underflow and always lies in `0..MAX_COLS`.
    pub const fn to_zero_based(self) -> Col0 {
        Col0(self.0.get() - 1)
    }
}

impl fmt::Display for Col1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<u32> for Col1 {
    type Error = CellError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Col1> for u32 {
    fn from(value: Col1) -> Self {
        value.get()
    }
}

impl From<Col1> for Col0 {
    fn from(value: Col1) -> Self {
        value.to_zero_based()
    }
}

impl TryFrom<Col0> for Col1 {
    type Error = CellError;

    fn try_from(value: Col0) -> Result<Self, Self::Error> {
        value.to_one_based()
    }
}

/// Validated 0-based internal grid/UI column index (`0..MAX_COLS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Col0(u32);

impl Col0 {
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(MAX_COLS - 1);

    pub const fn new(col: u32) -> Result<Self, CellError> {
        if col >= MAX_COLS {
            return Err(CellError::Ref);
        }
        Ok(Self(col))
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    pub const fn to_one_based(self) -> Result<Col1, CellError> {
        match self.0.checked_add(1) {
            Some(v) => Col1::new(v),
            None => Err(CellError::Ref),
        }
    }
}

impl fmt::Display for Col0 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<u32> for Col0 {
    type Error = CellError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Col0> for u32 {
    fn from(value: Col0) -> Self {
        value.get()
    }
}

/// Inclusive 1-based rectangular cell range (`start_row..=end_row`, `start_col..=end_col`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellRange1 {
    pub start_row: Row1,
    pub start_col: Col1,
    pub end_row: Row1,
    pub end_col: Col1,
}

impl CellRange1 {
    pub const fn new(start_row: Row1, start_col: Col1, end_row: Row1, end_col: Col1) -> Self {
        Self {
            start_row,
            start_col,
            end_row,
            end_col,
        }
    }

    /// Normalizes corners so `start_* <= end_*`.
    pub fn normalized(self) -> Self {
        Self {
            start_row: self.start_row.min(self.end_row),
            start_col: self.start_col.min(self.end_col),
            end_row: self.start_row.max(self.end_row),
            end_col: self.start_col.max(self.end_col),
        }
    }

    /// Returns the inclusive 0-based row bounds `(start, end)` after normalizing corners.
    pub fn row_bounds_0_inclusive(self) -> (Row0, Row0) {
        let n = self.normalized();
        (n.start_row.to_zero_based(), n.end_row.to_zero_based())
    }

    /// Returns the inclusive 0-based column bounds `(start, end)` after normalizing corners.
    pub fn col_bounds_0_inclusive(self) -> (Col0, Col0) {
        let n = self.normalized();
        (n.start_col.to_zero_based(), n.end_col.to_zero_based())
    }

    /// Returns the half-open (exclusive end) 0-based row index range after normalizing corners.
    pub fn row_range_0_exclusive(self) -> Range<u32> {
        let n = self.normalized();
        n.start_row.to_zero_based().get()..n.end_row.get()
    }

    /// Returns the half-open (exclusive end) 0-based column index range after normalizing corners.
    pub fn col_range_0_exclusive(self) -> Range<u32> {
        let n = self.normalized();
        n.start_col.to_zero_based().get()..n.end_col.get()
    }

    pub fn row_count(self) -> u32 {
        let n = self.normalized();
        n.end_row.get() - n.start_row.get() + 1
    }

    pub fn col_count(self) -> u32 {
        let n = self.normalized();
        n.end_col.get() - n.start_col.get() + 1
    }
}

/// Validated 1-based cell coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellCoord {
    pub row: Row1,
    pub col: Col1,
}

impl CellCoord {
    pub fn new(row: u32, col: u32) -> Result<Self, CellError> {
        Ok(Self {
            row: Row1::new(row)?,
            col: Col1::new(col)?,
        })
    }

    pub const fn from_typed(row: Row1, col: Col1) -> Self {
        Self { row, col }
    }

    pub const fn from_zero_based(row: Row0, col: Col0) -> Result<Self, CellError> {
        let r = match row.to_one_based() {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        let c = match col.to_one_based() {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        Ok(Self { row: r, col: c })
    }

    pub const fn row0(self) -> Row0 {
        self.row.to_zero_based()
    }

    pub const fn col0(self) -> Col0 {
        self.col.to_zero_based()
    }

    pub fn format_a1(self) -> String {
        let col_str = col_index_to_label(self.col.get()).unwrap_or_default();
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
        let col_str = col_index_to_label(self.coord.col.get()).unwrap_or_default();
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
    let row = parse_r1c1_axis(bytes, &mut i, origin.row.get(), MAX_ROWS)?;

    if i >= bytes.len() || !bytes[i].eq_ignore_ascii_case(&b'C') {
        return Err(CellError::Ref);
    }
    i += 1;
    let col = parse_r1c1_axis(bytes, &mut i, origin.col.get(), MAX_COLS)?;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_col_zero_and_upper_bounds() {
        assert_eq!(Row1::new(0), Err(CellError::Ref));
        assert_eq!(Col1::new(0), Err(CellError::Ref));
        assert_eq!(Row1::try_from(0u32), Err(CellError::Ref));
        assert_eq!(Col1::try_from(0u32), Err(CellError::Ref));

        assert_eq!(Row1::new(MAX_ROWS + 1), Err(CellError::Ref));
        assert_eq!(Col1::new(MAX_COLS + 1), Err(CellError::Ref));
        assert_eq!(Row0::new(MAX_ROWS), Err(CellError::Ref));
        assert_eq!(Col0::new(MAX_COLS), Err(CellError::Ref));

        assert_eq!(Row1::new(1).unwrap().get(), 1);
        assert_eq!(Row1::new(MAX_ROWS).unwrap().get(), MAX_ROWS);
        assert_eq!(Col1::new(1).unwrap().get(), 1);
        assert_eq!(Col1::new(MAX_COLS).unwrap().get(), MAX_COLS);
        assert_eq!(Row0::new(0).unwrap().get(), 0);
        assert_eq!(Row0::new(MAX_ROWS - 1).unwrap().get(), MAX_ROWS - 1);
        assert_eq!(Col0::new(0).unwrap().get(), 0);
        assert_eq!(Col0::new(MAX_COLS - 1).unwrap().get(), MAX_COLS - 1);
        assert_eq!(std::mem::size_of::<Option<Row1>>(), std::mem::size_of::<u32>());
        assert_eq!(std::mem::size_of::<Option<Col1>>(), std::mem::size_of::<u32>());
    }

    #[test]
    fn row_col_conversions_roundtrip() {
        let r1 = Row1::new(1).unwrap();
        let r0: Row0 = r1.into();
        assert_eq!(r0.get(), 0);
        assert_eq!(Row1::try_from(r0), Ok(r1));

        let rmax = Row1::MAX;
        assert_eq!(Row0::from(rmax), Row0::MAX);
        assert_eq!(Row1::try_from(Row0::MAX), Ok(rmax));

        let c1 = Col1::new(1).unwrap();
        let c0: Col0 = c1.into();
        assert_eq!(c0.get(), 0);
        assert_eq!(Col1::try_from(c0), Ok(c1));

        let cmax = Col1::MAX;
        assert_eq!(Col0::from(cmax), Col0::MAX);
        assert_eq!(Col1::try_from(Col0::MAX), Ok(cmax));

        let coord = CellCoord::from_zero_based(r0, c0).unwrap();
        assert_eq!(coord.format_a1(), "A1");
        assert_eq!(coord.row0(), r0);
        assert_eq!(coord.col0(), c0);
    }

    #[test]
    fn cell_range1_inclusive_and_exclusive_bounds() {
        // $A$6:$C$8 (1-based inclusive) == rows 5..=7 / 5..8, cols 0..=2 / 0..3 (0-based).
        let r = CellRange1::new(
            Row1::new(8).unwrap(),
            Col1::new(3).unwrap(),
            Row1::new(6).unwrap(),
            Col1::new(1).unwrap(),
        );
        assert_eq!(
            r.row_bounds_0_inclusive(),
            (Row0::new(5).unwrap(), Row0::new(7).unwrap())
        );
        assert_eq!(
            r.col_bounds_0_inclusive(),
            (Col0::new(0).unwrap(), Col0::new(2).unwrap())
        );
        assert_eq!(r.row_range_0_exclusive(), 5..8);
        assert_eq!(r.col_range_0_exclusive(), 0..3);
        assert_eq!(r.row_count(), 3);
        assert_eq!(r.col_count(), 3);

        // Upper boundary single-cell range: exclusive end equals MAX_ROWS without overflow.
        let last = CellRange1::new(Row1::MAX, Col1::MAX, Row1::MAX, Col1::MAX);
        assert_eq!(last.row_range_0_exclusive(), (MAX_ROWS - 1)..MAX_ROWS);
        assert_eq!(last.col_range_0_exclusive(), (MAX_COLS - 1)..MAX_COLS);
        assert_eq!(last.row_count(), 1);
        assert_eq!(last.col_count(), 1);
    }
}
