#![forbid(unsafe_code)]

//! ClearGrid `agent-bridge`: built-in MCP / JSON-RPC 2.0 server with `read_only` default and undoable transactional edits.

use std::collections::BTreeMap;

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
}

impl BridgeError {
    pub fn code(&self) -> i32 {
        match self {
            Self::ReadOnlyMode => -32001,
            Self::InvalidParams => -32602,
            Self::MethodNotFound => -32601,
            Self::ParseError => -32700,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ReadOnlyMode => "READ_ONLY_MODE",
            Self::InvalidParams => "INVALID_PARAMS",
            Self::MethodNotFound => "METHOD_NOT_FOUND",
            Self::ParseError => "PARSE_ERROR",
        }
    }
}

#[derive(Debug, Clone)]
struct EditDelta {
    cell_ref: String,
    before: Option<String>,
    after: Option<String>,
}

/// Transactional MCP/JSON-RPC session over spreadsheet cells.
/// Defaults strictly to `PermissionMode::ReadOnly`.
#[derive(Debug, Clone)]
pub struct BridgeSession {
    mode: PermissionMode,
    cells: BTreeMap<String, String>,
    undo_stack: Vec<EditDelta>,
    redo_stack: Vec<EditDelta>,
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
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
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
            "get_mode",
            "set_cell",
            "clear_cell",
            "undo",
            "redo",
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

    fn validate_ref(cell_ref: &str) -> Result<(), BridgeError> {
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
        self.undo_stack.push(EditDelta {
            cell_ref: cell_ref.to_owned(),
            before,
            after: Some(value.to_owned()),
        });
        self.redo_stack.clear();
        Ok(())
    }

    pub fn clear_cell(&mut self, cell_ref: &str) -> Result<(), BridgeError> {
        self.require_write()?;
        Self::validate_ref(cell_ref)?;
        let before = self.cells.remove(cell_ref);
        self.undo_stack.push(EditDelta {
            cell_ref: cell_ref.to_owned(),
            before,
            after: None,
        });
        self.redo_stack.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> Result<bool, BridgeError> {
        self.require_write()?;
        let Some(delta) = self.undo_stack.pop() else {
            return Ok(false);
        };
        match &delta.before {
            Some(v) => {
                self.cells.insert(delta.cell_ref.clone(), v.clone());
            }
            None => {
                self.cells.remove(&delta.cell_ref);
            }
        }
        self.redo_stack.push(delta);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, BridgeError> {
        self.require_write()?;
        let Some(delta) = self.redo_stack.pop() else {
            return Ok(false);
        };
        match &delta.after {
            Some(v) => {
                self.cells.insert(delta.cell_ref.clone(), v.clone());
            }
            None => {
                self.cells.remove(&delta.cell_ref);
            }
        }
        self.undo_stack.push(delta);
        Ok(true)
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
            _ => jsonrpc_err(id, &BridgeError::MethodNotFound),
        }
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
