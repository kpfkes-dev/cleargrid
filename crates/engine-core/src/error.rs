#![forbid(unsafe_code)]

use std::fmt;

/// Exact 9-code spreadsheet error set required by parity invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellError {
    Null,
    Div0,
    Value,
    Ref,
    Name,
    Num,
    Na,
    Spill,
    Calc,
}

impl CellError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Null => "#NULL!",
            Self::Div0 => "#DIV/0!",
            Self::Value => "#VALUE!",
            Self::Ref => "#REF!",
            Self::Name => "#NAME?",
            Self::Num => "#NUM!",
            Self::Na => "#N/A",
            Self::Spill => "#SPILL!",
            Self::Calc => "#CALC!",
        }
    }
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parses one of the 9 standard error codes ASCII case-insensitively.
pub fn parse_error_code(raw: &str) -> Option<CellError> {
    if raw.eq_ignore_ascii_case("#NULL!") {
        Some(CellError::Null)
    } else if raw.eq_ignore_ascii_case("#DIV/0!") {
        Some(CellError::Div0)
    } else if raw.eq_ignore_ascii_case("#VALUE!") {
        Some(CellError::Value)
    } else if raw.eq_ignore_ascii_case("#REF!") {
        Some(CellError::Ref)
    } else if raw.eq_ignore_ascii_case("#NAME?") {
        Some(CellError::Name)
    } else if raw.eq_ignore_ascii_case("#NUM!") {
        Some(CellError::Num)
    } else if raw.eq_ignore_ascii_case("#N/A") {
        Some(CellError::Na)
    } else if raw.eq_ignore_ascii_case("#SPILL!") {
        Some(CellError::Spill)
    } else if raw.eq_ignore_ascii_case("#CALC!") {
        Some(CellError::Calc)
    } else {
        None
    }
}
