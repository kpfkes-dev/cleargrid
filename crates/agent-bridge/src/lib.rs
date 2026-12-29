#![forbid(unsafe_code)]

//! ClearGrid `agent-bridge`: built-in MCP / JSON-RPC 2.0 server with `read_only` default,
//! undoable transactional edits, and isolated Agent Sandbox Branches with PR-style diff review.

pub mod commands;
mod compact;
mod sandbox;
pub mod udf_sandbox;

use std::collections::{BTreeMap, BTreeSet};

pub use commands::{
    all_commands, catalog_to_json, commands_in, dispatch_command, lookup_command,
    CommandCategory, CommandHandler, CommandSpec, DispatchResult, COMMAND_CATALOG,
};
pub use compact::{
    formula_a1_to_r1c1, formula_r1c1_to_a1, CompactRange, DependentDelta, NamedRangeMeta,
    PatchCellChange, PatchEdit, PatchResult, R1C1Block, SheetOutline, TableMeta, WorkbookOutline,
    DEFAULT_SHEET_NAME,
};
pub use sandbox::{BranchDiff, CellDiff};
use sandbox::SandboxBranch;
pub use udf_sandbox::{
    validate_wasm_module, SandboxPolicy, UdfError, UdfRegistry, WasmModuleInfo, WASM_MAGIC,
    WASM_VERSION_1,
};

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MAX_PAYLOAD_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionMode {
    ReadOnly,
    ReadWrite,
}

impl PermissionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::ReadWrite => "read_write",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    ReadOnlyMode,
    InvalidParams,
    MethodNotFound,
    ParseError,
    BranchExists,
    BranchNotFound,
    SheetNotFound,
    Conflict,
}

impl BridgeError {
    pub fn code(&self) -> i32 {
        match self {
            Self::ReadOnlyMode => -32001,
            Self::BranchExists => -32002,
            Self::BranchNotFound => -32003,
            Self::SheetNotFound => -32004,
            Self::Conflict => -32009,
            Self::InvalidParams => -32602,
            Self::MethodNotFound => -32601,
            Self::ParseError => -32700,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ReadOnlyMode => "READ_ONLY_MODE",
            Self::BranchExists => "BRANCH_EXISTS",
            Self::BranchNotFound => "BRANCH_NOT_FOUND",
            Self::SheetNotFound => "SHEET_NOT_FOUND",
            Self::Conflict => "CONFLICT",
            Self::InvalidParams => "INVALID_PARAMS",
            Self::MethodNotFound => "METHOD_NOT_FOUND",
            Self::ParseError => "PARSE_ERROR",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct EditDelta {
    pub(crate) cell_ref: String,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

/// Transactional MCP/JSON-RPC session over spreadsheet cells.
/// Defaults strictly to `PermissionMode::ReadOnly`.
#[derive(Debug, Clone)]
pub struct BridgeSession {
    mode: PermissionMode,
    pub(crate) cells: BTreeMap<String, String>,
    pub(crate) sheet_order: Vec<String>,
    pub(crate) active_sheet: Option<String>,
    pub(crate) tables: Vec<TableMeta>,
    pub(crate) named_ranges: Vec<NamedRangeMeta>,
    pub(crate) hidden_sheets: BTreeSet<String>,
    pub(crate) branches: BTreeMap<String, SandboxBranch>,
    pub(crate) undo_stack: Vec<Vec<EditDelta>>,
    pub(crate) redo_stack: Vec<Vec<EditDelta>>,
}

impl Default for BridgeSession {
    fn default() -> Self {
        Self::new()
    }
}

impl BridgeSession {
    pub fn new() -> Self {
        Self {
            mode: PermissionMode::ReadOnly,
            cells: BTreeMap::new(),
            sheet_order: Vec::new(),
            active_sheet: None,
            tables: Vec::new(),
            named_ranges: Vec::new(),
            hidden_sheets: BTreeSet::new(),
            branches: BTreeMap::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// Registers a worksheet name in workbook tab order (preserving empty sheets).
    pub fn register_sheet(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self.sheet_order.iter().any(|s| s.eq_ignore_ascii_case(trimmed)) {
            self.sheet_order.push(trimmed.to_owned());
        }
    }

    /// Sets the active/default sheet used when MCP calls omit `sheet`.
    pub fn set_active_sheet(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.active_sheet = None;
            return;
        }
        self.register_sheet(trimmed);
        self.active_sheet = Some(trimmed.to_owned());
    }

    /// Returns the explicitly configured active sheet, if any.
    pub fn active_sheet(&self) -> Option<&str> {
        self.active_sheet.as_deref()
    }

    pub fn mode(&self) -> PermissionMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: PermissionMode) {
        self.mode = mode;
    }

    pub fn tools_list(&self) -> &'static [&'static str] {
        &[
            "get_cell",
            "list_cells",
            "get_outline",
            "read_range_compact",
            "patch_cells",
            "get_mode",
            "set_cell",
            "clear_cell",
            "undo",
            "redo",
            "create_branch",
            "list_branches",
            "branch_set_cell",
            "branch_clear_cell",
            "branch_get_cell",
            "diff_branch",
            "accept_branch",
            "accept_branch_range",
            "reject_branch",
            "xray_formula",
            "recalc_heatmap",
            "commands/list",
            "commands/exec",
        ]
    }

    pub fn get_cell(&self, cell_ref: &str) -> &str {
        self.cells.get(cell_ref).map(String::as_str).unwrap_or("")
    }

    pub fn list_cells(&self) -> Vec<(String, String)> {
        self.cells.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    fn require_write(&self) -> Result<(), BridgeError> {
        if self.mode == PermissionMode::ReadOnly {
            Err(BridgeError::ReadOnlyMode)
        } else {
            Ok(())
        }
    }

    pub(crate) fn validate_ref(cell_ref: &str) -> Result<(), BridgeError> {
        if cell_ref.is_empty()
            || cell_ref.len() > 64
            || cell_ref.bytes().any(|b| b < 0x20 || b == 0x7F)
        {
            return Err(BridgeError::InvalidParams);
        }
        Ok(())
    }

    pub fn set_cell(&mut self, cell_ref: &str, value: &str) -> Result<(), BridgeError> {
        self.require_write()?;
        Self::validate_ref(cell_ref)?;
        let before = self.cells.insert(cell_ref.to_owned(), value.to_owned());
        self.undo_stack.push(vec![EditDelta {
            cell_ref: cell_ref.to_owned(),
            before,
            after: Some(value.to_owned()),
        }]);
        self.redo_stack.clear();
        Ok(())
    }

    pub fn clear_cell(&mut self, cell_ref: &str) -> Result<(), BridgeError> {
        self.require_write()?;
        Self::validate_ref(cell_ref)?;
        let before = self.cells.remove(cell_ref);
        self.undo_stack.push(vec![EditDelta {
            cell_ref: cell_ref.to_owned(),
            before,
            after: None,
        }]);
        self.redo_stack.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> Result<bool, BridgeError> {
        self.require_write()?;
        let Some(batch) = self.undo_stack.pop() else {
            return Ok(false);
        };
        for delta in batch.iter().rev() {
            match &delta.before {
                Some(v) => {
                    self.cells.insert(delta.cell_ref.clone(), v.clone());
                }
                None => {
                    self.cells.remove(&delta.cell_ref);
                }
            }
        }
        self.redo_stack.push(batch);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, BridgeError> {
        self.require_write()?;
        let Some(batch) = self.redo_stack.pop() else {
            return Ok(false);
        };
        for delta in &batch {
            match &delta.after {
                Some(v) => {
                    self.cells.insert(delta.cell_ref.clone(), v.clone());
                }
                None => {
                    self.cells.remove(&delta.cell_ref);
                }
            }
        }
        self.undo_stack.push(batch);
        Ok(true)
    }

    /// Runs X-Ray Formula Debugger on `formula` against the live cells of this session.
    pub fn xray_formula(&self, formula: &str) -> auditing_views::XRayTrace {
        let cells = &self.cells;
        auditing_views::xray_trace_formula(
            formula,
            |r| {
                cells
                    .get(r)
                    .or_else(|| cells.get(&r.to_ascii_uppercase()))
                    .cloned()
            },
            |expr| format_cell_value(&functions_core::eval_with_core_functions(expr)),
        )
    }

    /// Computes a Recalc Heatmap over all formula cells currently stored in this session.
    pub fn recalc_heatmap(&self, top_n: usize) -> Vec<calc_graph::CellMetrics> {
        let mut engine = calc_graph::CalcEngine::new(calc_graph::CalcConfig::default());
        let Ok(sh) = engine.add_sheet("Sheet1") else {
            return Vec::new();
        };
        for (r, v) in &self.cells {
            let Ok(a1) = engine_core::parse_a1_ref(r) else {
                continue;
            };
            let key = calc_graph::CellKey::new(sh, a1.coord);
            if v.starts_with('=') {
                let _ = engine.set_formula(key, v);
            } else if let Ok(n) = v.trim().parse::<f64>() {
                engine.set_value(key, engine_core::CellValue::number(n));
            } else if v.eq_ignore_ascii_case("TRUE") {
                engine.set_value(key, engine_core::CellValue::Bool(true));
            } else if v.eq_ignore_ascii_case("FALSE") {
                engine.set_value(key, engine_core::CellValue::Bool(false));
            } else {
                engine.set_value(key, engine_core::CellValue::Text(v.clone()));
            }
        }
        engine.recalculate_with_handler(&functions_core::CoreFunctions);
        engine.recalc_heatmap(top_n)
    }

    /// Minimal stdlib JSON-RPC 2.0 / MCP request dispatcher.
    pub fn handle_jsonrpc(&mut self, raw: &str) -> String {
        if raw.len() > MAX_PAYLOAD_BYTES {
            return jsonrpc_err(0, &BridgeError::ParseError);
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            return jsonrpc_err(0, &BridgeError::ParseError);
        }
        let id = extract_u64(trimmed, "id").unwrap_or(0);
        let Some(method) = extract_str(trimmed, "method") else {
            return jsonrpc_err(id, &BridgeError::ParseError);
        };

        match method.as_str() {
            "initialize" => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"protocolVersion\":\"{MCP_PROTOCOL_VERSION}\",\"serverInfo\":{{\"name\":\"cleargrid-agent-bridge\",\"version\":\"{}\"}}}}}}",
                env!("CARGO_PKG_VERSION")
            ),
            "tools/list" => {
                let items = self
                    .tools_list()
                    .iter()
                    .map(|name| format!("{{\"name\":\"{name}\"}}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"tools\":[{items}]}}}}")
            }
            "get_mode" => jsonrpc_ok_str(id, self.mode.as_str()),
            "get_cell" => {
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                jsonrpc_ok_str(id, self.get_cell(&r))
            }
            "list_cells" => {
                let s = self
                    .list_cells()
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",");
                jsonrpc_ok_str(id, &s)
            }
            "get_outline" => {
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                    self.get_outline().to_json()
                )
            }
            "read_range_compact" => {
                let sheet = extract_str(trimmed, "sheet");
                let range = extract_str(trimmed, "range");
                let compress = compact::extract_bool(trimmed, "compress_r1c1").unwrap_or(false);
                match self.read_range_compact(sheet.as_deref(), range.as_deref(), compress) {
                    Ok(res) => {
                        format!(
                            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                            res.to_json()
                        )
                    }
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "patch_cells" => {
                let sheet = extract_str(trimmed, "sheet");
                let dry_run = compact::extract_bool(trimmed, "dry_run").unwrap_or(true);
                match compact::parse_patch_edits(trimmed)
                    .and_then(|edits| self.patch_cells(sheet.as_deref(), &edits, dry_run))
                {
                    Ok(res) => {
                        format!(
                            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                            res.to_json()
                        )
                    }
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "set_cell" => {
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                let v = extract_str(trimmed, "value").unwrap_or_default();
                match self.set_cell(&r, &v) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "clear_cell" => {
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                match self.clear_cell(&r) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "undo" => match self.undo() {
                Ok(changed) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{changed}}}"),
                Err(e) => jsonrpc_err(id, &e),
            },
            "redo" => match self.redo() {
                Ok(changed) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{changed}}}"),
                Err(e) => jsonrpc_err(id, &e),
            },
            "create_branch" => {
                let name = extract_str(trimmed, "name").unwrap_or_default();
                match self.create_branch(&name) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "list_branches" => {
                let list = self
                    .list_branches()
                    .into_iter()
                    .map(|b| format!("\"{b}\""))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":[{list}]}}")
            }
            "branch_set_cell" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                let v = extract_str(trimmed, "value").unwrap_or_default();
                match self.branch_set_cell(&br, &r, &v) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "branch_clear_cell" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                match self.branch_clear_cell(&br, &r) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "branch_get_cell" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                let r = extract_str(trimmed, "ref").unwrap_or_default();
                match self.branch_get_cell(&br, &r) {
                    Ok(val) => jsonrpc_ok_str(id, val),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "diff_branch" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                match self.diff_branch(&br) {
                    Ok(diff) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}", diff.to_json()),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "accept_branch" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                match self.accept_branch(&br) {
                    Ok(n) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{n}}}"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "accept_branch_range" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                let range = extract_str(trimmed, "range").unwrap_or_default();
                match self.accept_branch_range(&br, &range) {
                    Ok(n) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{n}}}"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "reject_branch" => {
                let br = extract_str(trimmed, "branch").unwrap_or_default();
                match self.reject_branch(&br) {
                    Ok(()) => jsonrpc_ok_str(id, "OK"),
                    Err(e) => jsonrpc_err(id, &e),
                }
            }
            "xray_formula" => {
                let formula = extract_str(trimmed, "formula").unwrap_or_default();
                let trace = self.xray_formula(&formula);
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}", trace.to_json())
            }
            "recalc_heatmap" => {
                let top_n = extract_u64(trimmed, "top_n").unwrap_or(10) as usize;
                let hm = self.recalc_heatmap(top_n);
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                    calc_graph::heatmap_to_json(&hm)
                )
            }
            "commands/list" => {
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                    commands::catalog_to_json()
                )
            }
            "commands/exec" => {
                let cmd_id = extract_str(trimmed, "command").unwrap_or_default();
                let arg = extract_str(trimmed, "arg").unwrap_or_default();
                let res = commands::dispatch_command(self, &cmd_id, &arg);
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                    res.to_json()
                )
            }
            _ => jsonrpc_err(id, &BridgeError::MethodNotFound),
        }
    }
}

impl CommandHandler for BridgeSession {
    fn execute(&mut self, id: &str, arg: &str) -> DispatchResult {
        match id {
            "home.undo" => match self.undo() {
                Ok(changed) => DispatchResult::Ok(format!("undo={changed}")),
                Err(e) => DispatchResult::Error(e.as_str().to_owned()),
            },
            "home.redo" => match self.redo() {
                Ok(changed) => DispatchResult::Ok(format!("redo={changed}")),
                Err(e) => DispatchResult::Error(e.as_str().to_owned()),
            },
            "formulas.xray" => DispatchResult::Ok(self.xray_formula(arg).to_json()),
            "formulas.heatmap" => {
                let top_n = arg.trim().parse::<usize>().unwrap_or(10);
                DispatchResult::Ok(calc_graph::heatmap_to_json(&self.recalc_heatmap(top_n)))
            }
            "review.accept" => match self.accept_branch(arg) {
                Ok(n) => DispatchResult::Ok(format!("accepted={n}")),
                Err(e) => DispatchResult::Error(e.as_str().to_owned()),
            },
            "review.reject" => match self.reject_branch(arg) {
                Ok(()) => DispatchResult::Ok(format!("rejected={arg}")),
                Err(e) => DispatchResult::Error(e.as_str().to_owned()),
            },
            other => DispatchResult::Ok(format!("dispatched:{other}")),
        }
    }
}

fn format_cell_value(v: &engine_core::CellValue) -> String {
    match v {
        engine_core::CellValue::Number(n) => {
            let v = if *n == 0.0 { 0.0 } else { *n };
            if v.fract() == 0.0 && v.abs() < 1e15 {
                format!("{}", v as i64)
            } else {
                format!("{v}")
            }
        }
        engine_core::CellValue::Text(s) => s.clone(),
        engine_core::CellValue::Bool(true) => "TRUE".to_owned(),
        engine_core::CellValue::Bool(false) => "FALSE".to_owned(),
        engine_core::CellValue::Error(e) => e.as_str().to_owned(),
        engine_core::CellValue::Empty => "0".to_owned(),
        engine_core::CellValue::Array { rows, cols, values } => {
            let mut row_s = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut col_s = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    col_s.push(format_cell_value(&values[r * cols + c]));
                }
                row_s.push(col_s.join(","));
            }
            format!("{{{}}}", row_s.join(";"))
        }
        engine_core::CellValue::Image(img) => img.alt_text.clone(),
    }
}

fn jsonrpc_ok_str(id: u64, val: &str) -> String {
    let mut esc = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\r' => esc.push_str("\\r"),
            '\t' => esc.push_str("\\t"),
            c => esc.push(c),
        }
    }
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":\"{esc}\"}}")
}

fn jsonrpc_err(id: u64, err: &BridgeError) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{},\"message\":\"{}\"}}}}",
        err.code(),
        err.as_str()
    )
}

fn find_val(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(pos) = json[from..].find(&needle) {
        let abs = from + pos + needle.len();
        let rest = &json[abs..];
        let trimmed = rest.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            return Some(
                abs + (rest.len() - trimmed.len())
                    + 1
                    + (after_colon.len() - after_colon.trim_start().len()),
            );
        }
        from = abs;
    }
    None
}

fn extract_str(json: &str, key: &str) -> Option<String> {
    let start = find_val(json, key)?;
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                let esc = *bytes.get(i)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => out.push(esc as char),
                }
                i += 1;
            }
            b'"' => return Some(out),
            _ => {
                let ch = json[i..].chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn extract_u64(json: &str, key: &str) -> Option<u64> {
    let start = find_val(json, key)?;
    let rest = &json[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse::<u64>().ok()
}
