#![forbid(unsafe_code)]

//! Clean-room Office Scripts host API shim over [`MacroHost`] + [`SandboxPolicy`].

use engine_core::{parse_a1_ref, CellValue};

use crate::vm::{MacroHost, SandboxPolicy};

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptAction {
    SetCellValue { cell: String, value: CellValue },
    SetCellFormula { cell: String, formula: String },
    GetCellValue { cell: String },
    ClearCell { cell: String },
    Log { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    InvalidCell(String),
    WriteLimitExceeded(usize),
    Host(String),
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCell(c) => write!(f, "invalid cell address '{c}'"),
            Self::WriteLimitExceeded(n) => write!(f, "script cell write limit exceeded ({n})"),
            Self::Host(m) => write!(f, "script host error: {m}"),
        }
    }
}

impl std::error::Error for ScriptError {}

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptResult {
    pub read_values: Vec<(String, CellValue)>,
    pub cells_written: usize,
    pub logs: Vec<String>,
}

/// Executes a batch of sandboxed Office Scripts host actions against any [`MacroHost`].
pub fn execute_script_actions(
    actions: &[ScriptAction],
    policy: &SandboxPolicy,
    host: &mut dyn MacroHost,
) -> Result<ScriptResult, ScriptError> {
    let sheet = host.active_sheet();
    let mut read_values = Vec::new();
    let mut writes = 0usize;

    for action in actions {
        match action {
            ScriptAction::SetCellValue { cell, value } => {
                writes += 1;
                if writes > policy.max_cells_written {
                    return Err(ScriptError::WriteLimitExceeded(policy.max_cells_written));
                }
                let a1 = parse_a1_ref(cell).map_err(|_| ScriptError::InvalidCell(cell.clone()))?;
                host.write_cell_value(sheet, a1.coord, value.clone())
                    .map_err(ScriptError::Host)?;
            }
            ScriptAction::SetCellFormula { cell, formula } => {
                writes += 1;
                if writes > policy.max_cells_written {
                    return Err(ScriptError::WriteLimitExceeded(policy.max_cells_written));
                }
                let a1 = parse_a1_ref(cell).map_err(|_| ScriptError::InvalidCell(cell.clone()))?;
                host.write_cell_formula(sheet, a1.coord, formula)
                    .map_err(ScriptError::Host)?;
            }
            ScriptAction::GetCellValue { cell } => {
                let a1 = parse_a1_ref(cell).map_err(|_| ScriptError::InvalidCell(cell.clone()))?;
                let v = host.read_cell(sheet, a1.coord);
                read_values.push((cell.clone(), v));
            }
            ScriptAction::ClearCell { cell } => {
                writes += 1;
                if writes > policy.max_cells_written {
                    return Err(ScriptError::WriteLimitExceeded(policy.max_cells_written));
                }
                let a1 = parse_a1_ref(cell).map_err(|_| ScriptError::InvalidCell(cell.clone()))?;
                host.clear_cell(sheet, a1.coord).map_err(ScriptError::Host)?;
            }
            ScriptAction::Log { message } => {
                host.log(message.clone());
            }
        }
    }

    Ok(ScriptResult {
        read_values,
        cells_written: writes,
        logs: host.take_logs(),
    })
}
