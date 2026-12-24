#![forbid(unsafe_code)]

use crate::error::CellError;

/// Metadata handle for an in-cell image value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineImageRef {
    pub id: String,
    pub alt_text: String,
    pub width_px: u32,
    pub height_px: u32,
    pub mime_type: String,
}

/// Canonical spreadsheet cell value.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(CellError),
    Array {
        rows: usize,
        cols: usize,
        values: Vec<CellValue>,
    },
    Image(InlineImageRef),
}

impl CellValue {
    /// Constructs a normalized numeric value enforcing IEEE-754 parity invariants:
    /// - `-0.0` -> `+0.0`
    /// - `NaN`, `+Inf`, `-Inf` -> `CellError::Num`
    /// - subnormal finite numbers -> `+0.0`
    pub fn number(raw: f64) -> Self {
        match normalize_number(raw) {
            Ok(n) => Self::Number(n),
            Err(e) => Self::Error(e),
        }
    }

    pub fn array(rows: usize, cols: usize, values: Vec<CellValue>) -> Result<Self, CellError> {
        let expected = rows.checked_mul(cols).ok_or(CellError::Num)?;
        if values.len() != expected {
            return Err(CellError::Value);
        }
        Ok(Self::Array { rows, cols, values })
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// Normalizes an `f64` according to ClearGrid IEEE-754 invariants.
pub fn normalize_number(raw: f64) -> Result<f64, CellError> {
    if raw.is_nan() || raw.is_infinite() {
        return Err(CellError::Num);
    }
    if raw == 0.0 || raw.is_subnormal() {
        return Ok(0.0);
    }
    Ok(raw)
}

/// Rounds a finite number to 15 significant decimal digits for display/input truncation.
pub fn round_to_15_sig_digits(raw: f64) -> Result<f64, CellError> {
    let n = normalize_number(raw)?;
    if n == 0.0 {
        return Ok(0.0);
    }
    let formatted = format!("{n:.14e}");
    formatted
        .parse::<f64>()
        .map_err(|_| CellError::Num)
        .and_then(normalize_number)
}
