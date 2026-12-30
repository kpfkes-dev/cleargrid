#![forbid(unsafe_code)]

//! Minimal, reliable stdio MCP (JSON-RPC 2.0) server mode for `cleargrid-cli`.
//!
//! Usage:
//!   cleargrid-cli mcp [file.xlsx|file.cgrid] [--read-write]

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use agent_bridge::{
    BridgeSession, NamedRangeMeta, PermissionMode, TableMeta, DEFAULT_SHEET_NAME,
    MAX_PAYLOAD_BYTES, MCP_PROTOCOL_VERSION,
};
use engine_core::{format_sheet_name, parse_a1_ref, parse_error_code, unescape_sheet_name, CellCoord, CellValue};
use xlsx_io::{export_cgrid, write_file_atomic_in_root, write_package, CellEntry, WorkbookPackage};

use crate::ci::{eval_missing_values, load_workbook};
use crate::json_escape;

const EXIT_OK: i32 = 0;
const EXIT_ERR: i32 = 1;

fn is_unc_or_network_path(path: &str) -> bool {
    let p = path.trim();
    (p.starts_with(r"\\")
        && (!p.starts_with(r"\\?\")
            || p.starts_with(r"\\?\UNC\")
            || p.starts_with(r"\\?\unc\")))
        || p.starts_with("//")
}

fn check_symlink_not_unc(path: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        if let Ok(target) = std::fs::read_link(path) {
            if let Some(s) = target.to_str() {
                if is_unc_or_network_path(s) {
                    return Err("blocked symlink pointing to UNC/network path".to_owned());
                }
            }
        }
    }
    Ok(())
}

struct McpState {
    session: BridgeSession,
    mode: PermissionMode,
    allowed_root: PathBuf,
    workbook_path: Option<PathBuf>,
    workbook_pkg: Option<WorkbookPackage>,
}

impl McpState {
    fn new(mode: PermissionMode, allowed_root: PathBuf) -> Self {
        let mut session = BridgeSession::new();
        session.set_mode(mode);
        Self {
            session,
            mode,
            allowed_root,
            workbook_path: None,
            workbook_pkg: None,
        }
    }

    fn validate_path(&self, raw: &str) -> Result<PathBuf, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("path cannot be empty".to_owned());
        }
        if trimmed.contains('\0') {
            return Err("invalid path: contains NUL byte".to_owned());
        }
        if is_unc_or_network_path(trimmed) {
            return Err(format!("blocked UNC/network path: '{trimmed}'"));
        }
        let p = Path::new(trimmed);
        for comp in p.components() {
            match comp {
                std::path::Component::ParentDir => {
                    return Err(format!("path traversal ('..') is not allowed: '{trimmed}'"));
                }
                std::path::Component::Normal(seg) => {
                    if seg.to_string_lossy().contains(':') {
                        return Err(format!("invalid path component: '{trimmed}'"));
                    }
                }
                _ => {}
            }
        }
        let candidate = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.allowed_root.join(p)
        };
        check_symlink_not_unc(&candidate)?;
        let canon = std::fs::canonicalize(&candidate)
            .map_err(|e| format!("cannot resolve path '{trimmed}': {e}"))?;
        if !canon.starts_with(&self.allowed_root) {
            return Err(format!(
                "path escapes allowed root '{}': '{trimmed}'",
                self.allowed_root.display()
            ));
        }
        Ok(candidate)
    }

    fn load_file(&mut self, path: &Path) -> Result<(), String> {
        let pkg = load_workbook(path)?;
        let mut session = BridgeSession::new();
        session.set_mode(PermissionMode::ReadWrite);
        populate_session_from_package(&mut session, &pkg)?;
        session.set_mode(self.mode);
        self.session = session;
        self.workbook_path = Some(path.to_path_buf());
        self.workbook_pkg = Some(pkg);
        Ok(())
    }

    fn persist_after_patch(&mut self) -> Result<(), String> {
        if self.mode != PermissionMode::ReadWrite {
            return Ok(());
        }
        let (Some(path), Some(pkg_base)) = (self.workbook_path.clone(), self.workbook_pkg.clone()) else {
            return Ok(());
        };

        let mut pkg = pkg_base;
        let default_sheet = pkg
            .sheets
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| DEFAULT_SHEET_NAME.to_owned());

        // Group current session cells by lowercase sheet name -> coord -> raw string.
        let mut session_by_sheet: BTreeMap<String, BTreeMap<CellCoord, String>> = BTreeMap::new();
        for (raw_key, val) in self.session.list_cells() {
            let (opt_sh, a1) = split_optional_sheet(&raw_key);
            let Ok(parsed) = parse_a1_ref(&a1) else {
                continue;
            };
            let sh_name = opt_sh.unwrap_or_else(|| default_sheet.clone());
            session_by_sheet
                .entry(sh_name.to_ascii_lowercase())
                .or_default()
                .insert(parsed.coord, val);
        }

        // Track formula cells whose cached value may be stale because a dependent changed.
        let mut changed_any = false;
        for sh in &mut pkg.sheets {
            let sh_cells = session_by_sheet
                .remove(&sh.name.to_ascii_lowercase())
                .unwrap_or_default();

            let to_remove: Vec<CellCoord> = sh
                .cells
                .keys()
                .copied()
                .filter(|c| !sh_cells.contains_key(c))
                .collect();
            for c in to_remove {
                sh.cells.remove(&c);
                changed_any = true;
            }

            for (coord, raw) in sh_cells {
                let existing_raw = sh.cells.get(&coord).map(entry_to_raw);
                if existing_raw.as_deref() == Some(raw.as_str()) {
                    continue;
                }
                changed_any = true;
                let entry = raw_to_cell_entry(&raw);
                sh.cells.insert(coord, entry);
            }
        }

        if changed_any {
            // Clear cached values for formula cells so recomputation updates all dependents.
            for sh in &mut pkg.sheets {
                for entry in sh.cells.values_mut() {
                    if entry.formula.is_some() {
                        entry.value = CellValue::Empty;
                    }
                }
            }
            let computed = eval_missing_values(&pkg);
            for ((si, coord), val) in computed {
                if let Some(sh) = pkg.sheets.get_mut(si) {
                    if let Some(entry) = sh.cells.get_mut(&coord) {
                        entry.value = val;
                    }
                }
            }
        } else {
            return Ok(());
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let bytes = match ext.as_str() {
            "cgrid" => export_cgrid(&pkg).into_bytes(),
            "xlsx" | "xltx" => write_package(&pkg).map_err(|e| format!("{e:?}"))?,
            other => {
                return Err(format!(
                    "unsupported workbook extension '.{other}' for save"
                ))
            }
        };
        write_file_atomic_in_root(&path, &bytes, &self.allowed_root)
            .map_err(|e| format!("atomic save failed: {e}"))?;
        self.workbook_pkg = Some(pkg);
        Ok(())
    }
}

pub fn run_mcp(args: &[String]) -> i32 {
    let mut file_path: Option<&str> = None;
    let mut allow_root_arg: Option<&str> = None;
    let mut read_write = false;

    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "-h" | "--help" => {
                print_mcp_help();
                return EXIT_OK;
            }
            "--read-write" => read_write = true,
            "--allow-root" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("error: --allow-root requires a directory path");
                    return EXIT_ERR;
                };
                allow_root_arg = Some(val.as_str());
                i += 1;
            }
            flag if flag.starts_with("--allow-root=") => {
                allow_root_arg = Some(&flag["--allow-root=".len()..]);
            }
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown flag '{flag}'");
                print_mcp_help();
                return EXIT_ERR;
            }
            pos => {
                if file_path.is_some() {
                    eprintln!("error: `mcp` accepts at most one workbook path");
                    return EXIT_ERR;
                }
                file_path = Some(pos);
            }
        }
        i += 1;
    }

    let root_raw = if let Some(explicit) = allow_root_arg {
        if is_unc_or_network_path(explicit) {
            eprintln!("error: blocked UNC/network --allow-root '{explicit}'");
            return EXIT_ERR;
        }
        PathBuf::from(explicit)
    } else if let Some(fp) = file_path {
        if is_unc_or_network_path(fp) {
            eprintln!("error: blocked UNC/network path '{fp}'");
            return EXIT_ERR;
        }
        let p = Path::new(fp);
        p.parent()
            .filter(|par| !par.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        match std::env::current_dir() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: cannot determine current directory: {e}");
                return EXIT_ERR;
            }
        }
    };
    let allowed_root = match std::fs::canonicalize(&root_raw) {
        Ok(d) if d.is_dir() => d,
        Ok(_) => {
            eprintln!("error: allowed root '{}' is not a directory", root_raw.display());
            return EXIT_ERR;
        }
        Err(e) => {
            eprintln!("error: invalid allowed root '{}': {e}", root_raw.display());
            return EXIT_ERR;
        }
    };

    let mode = if read_write {
        PermissionMode::ReadWrite
    } else {
        PermissionMode::ReadOnly
    };
    let mut state = McpState::new(mode, allowed_root);

    if let Some(path_str) = file_path {
        let checked = match state.validate_path(path_str) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: invalid workbook path '{path_str}': {e}");
                return EXIT_ERR;
            }
        };
        if let Err(e) = state.load_file(&checked) {
            eprintln!("error: failed to load '{path_str}': {e}");
            return EXIT_ERR;
        }
        eprintln!(
            "cleargrid-cli mcp: loaded '{path_str}' (mode={})",
            mode.as_str()
        );
    } else {
        eprintln!(
            "cleargrid-cli mcp: ready with empty session (mode={})",
            mode.as_str()
        );
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut line = String::new();
    let mut first_line = true;

    loop {
        line.clear();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {}
            Err(e) => {
                eprintln!("cleargrid-cli mcp: stdin read error: {e}");
                return EXIT_ERR;
            }
        }

        let mut raw = line.trim_end_matches(&['\r', '\n'][..]);
        if first_line {
            raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
            first_line = false;
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(resp) = handle_mcp_line(&mut state, trimmed) {
            if let Err(e) = writeln!(out, "{resp}").and_then(|()| out.flush()) {
                eprintln!("cleargrid-cli mcp: stdout write error: {e}");
                return EXIT_ERR;
            }
        }
    }

    EXIT_OK
}

fn print_mcp_help() {
    println!(
        "\
cleargrid-cli mcp - Run ClearGrid ultra-low-token MCP server over stdio

Usage:
  cleargrid-cli mcp [file.xlsx|file.cgrid] [--read-write] [--allow-root <dir>]

Options:
  --read-write        Allow mutating calls (patch_cells with dry_run: false).
                      Default is strict read_only (dry_run previews still work).
  --allow-root <dir>  Restrict open_workbook and writes to files within <dir>.
                      Defaults to the initial workbook's directory or cwd.
  -h, --help          Show this help and ready-to-paste client configs.

Claude Desktop / Cursor config (mcpServers):
{{
  \"mcpServers\": {{
    \"cleargrid\": {{
      \"command\": \"cleargrid-cli\",
      \"args\": [\"mcp\", \"/path/to/model.xlsx\"]
    }}
  }}
}}

OpenCode config (mcp):
{{
  \"mcp\": {{
    \"cleargrid\": {{
      \"type\": \"local\",
      \"command\": [\"cleargrid-cli\", \"mcp\", \"/path/to/model.xlsx\"],
      \"enabled\": true
    }}
  }}
}}

Note: Append \"--read-write\" to args/command only when you want the agent
to persist edits (patch_cells with dry_run: false)."
    );
}

fn split_optional_sheet(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let bytes = rest.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                if bytes.get(i + 1) == Some(&b'!') {
                    let quoted = &trimmed[..i + 2];
                    let cell = &rest[i + 2..];
                    return (Some(unescape_sheet_name(quoted)), cell.to_owned());
                }
                break;
            }
            i += 1;
        }
    } else if let Some((sh, cell)) = trimmed.split_once('!') {
        if !sh.is_empty() && !sh.starts_with('#') && !cell.is_empty() {
            return (Some(sh.to_owned()), cell.to_owned());
        }
    }
    (None, trimmed.to_owned())
}

fn entry_to_raw(entry: &CellEntry) -> String {
    if let Some(f) = &entry.formula {
        let f_trim = f.trim();
        if f_trim.starts_with('=') {
            f_trim.to_owned()
        } else {
            format!("={f_trim}")
        }
    } else {
        format_cell_value_raw(&entry.value)
    }
}

fn raw_to_cell_entry(raw: &str) -> CellEntry {
    let trimmed = raw.trim();
    if let Some(body) = trimmed.strip_prefix('=') {
        CellEntry {
            value: CellValue::Empty,
            formula: Some(body.to_owned()),
        }
    } else if let Some(err) = parse_error_code(trimmed) {
        CellEntry {
            value: CellValue::Error(err),
            formula: None,
        }
    } else if let Ok(n) = trimmed.parse::<f64>() {
        CellEntry {
            value: CellValue::number(n),
            formula: None,
        }
    } else if trimmed.eq_ignore_ascii_case("TRUE") {
        CellEntry {
            value: CellValue::Bool(true),
            formula: None,
        }
    } else if trimmed.eq_ignore_ascii_case("FALSE") {
        CellEntry {
            value: CellValue::Bool(false),
            formula: None,
        }
    } else {
        CellEntry {
            value: CellValue::Text(raw.to_owned()),
            formula: None,
        }
    }
}

fn populate_session_from_package(
    session: &mut BridgeSession,
    pkg: &WorkbookPackage,
) -> Result<(), String> {
    if let Some(first) = pkg.sheets.first() {
        session.set_active_sheet(&first.name);
    }
    for (sheet_idx, sh) in pkg.sheets.iter().enumerate() {
        session.register_sheet(&sh.name);
        let is_hidden = !sh.visibility.is_empty() && !sh.visibility.eq_ignore_ascii_case("visible");
        if is_hidden {
            let _ = session.set_sheet_hidden(&sh.name, true);
        }

        let is_default = sh.name == DEFAULT_SHEET_NAME && sheet_idx == 0;
        let sheet_prefix = if is_default {
            String::new()
        } else {
            format!("{}!", format_sheet_name(&sh.name))
        };

        for (coord, entry) in &sh.cells {
            let cell_ref = format!("{sheet_prefix}{}", coord.format_a1());
            let raw = entry_to_raw(entry);
            if !raw.is_empty() {
                session
                    .set_cell(&cell_ref, &raw)
                    .map_err(|e| format!("set_cell {cell_ref}: {}", e.as_str()))?;
            }
        }

        for t in &sh.tables {
            let n = t.range.normalized();
            let start = engine_core::CellCoord::new(n.start_row.get(), n.start_col.get())
                .map(|c| c.format_a1())
                .unwrap_or_default();
            let end = engine_core::CellCoord::new(n.end_row.get(), n.end_col.get())
                .map(|c| c.format_a1())
                .unwrap_or_default();
            if !start.is_empty() && !end.is_empty() {
                let _ = session.register_table(TableMeta {
                    name: t.name.clone(),
                    sheet: sh.name.clone(),
                    range: format!("{start}:{end}"),
                    columns: t.columns.clone(),
                    header_row_count: t.header_row_count,
                    totals_row_count: t.totals_row_count,
                });
            }
        }
    }

    for nr in &pkg.defined_names {
        let scope_sheet = nr
            .scope_sheet
            .and_then(|idx| pkg.sheets.get(idx))
            .map(|s| s.name.clone());
        let _ = session.define_name(NamedRangeMeta {
            name: nr.name.clone(),
            scope_sheet,
            refers_to: nr.refers_to.clone(),
        });
    }

    Ok(())
}

fn format_cell_value_raw(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            let val = if *n == 0.0 { 0.0 } else { *n };
            if val.fract() == 0.0 && val.abs() < 1e15 {
                format!("{}", val as i64)
            } else {
                format!("{val}")
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { .. } => String::new(),
        CellValue::Image(img) => img.alt_text.clone(),
    }
}

fn handle_mcp_line(state: &mut McpState, trimmed: &str) -> Option<String> {
    if trimmed.len() > MAX_PAYLOAD_BYTES {
        return Some(rpc_error("null", -32700, "PARSE_ERROR"));
    }
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') || !is_balanced_json_object(trimmed) {
        return Some(rpc_error("null", -32700, "PARSE_ERROR"));
    }

    let id_tok = extract_raw_json_value(trimmed, "id");
    let Some(method) = extract_str_field(trimmed, "method") else {
        let id_str = id_tok.as_deref().unwrap_or("null");
        return Some(rpc_error(id_str, -32700, "PARSE_ERROR"));
    };

    // Notifications (no `id`) MUST NOT produce a response.
    if method.starts_with("notifications/") || id_tok.is_none() {
        return None;
    }
    let id = id_tok.unwrap_or_else(|| "null".to_owned());

    let resp = match method.as_str() {
        "initialize" => format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"protocolVersion\":\"{MCP_PROTOCOL_VERSION}\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"cleargrid-cli\",\"version\":\"{}\"}}}}}}",
            env!("CARGO_PKG_VERSION")
        ),
        "ping" => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{}}}}"),
        "tools/list" => format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"tools\":[{}]}}}}",
            mcp_tools_schema_json()
        ),
        "tools/call" => handle_tools_call(state, &id, trimmed),
        _ => {
            // Forward direct JSON-RPC calls to agent-bridge (e.g. get_outline, read_range_compact, patch_cells).
            let raw_resp = state.session.handle_jsonrpc(trimmed);
            if method == "patch_cells"
                && state.mode == PermissionMode::ReadWrite
                && raw_resp.contains("\"applied\":true")
                && !raw_resp.contains("\"chg\":[]")
                && extract_raw_json_value(&raw_resp, "error").is_none()
            {
                if let Err(e) = state.persist_after_patch() {
                    let _ = state.session.undo();
                    return Some(rpc_error(&id, -32005, &format!("SAVE_FAILED: {e}")));
                }
            }
            replace_json_id(&raw_resp, &id)
        }
    };
    Some(resp)
}

fn mcp_tools_schema_json() -> String {
    [
        r#"{"name":"open_workbook","description":"Load an .xlsx, .xltx, or .cgrid workbook into the MCP session.","inputSchema":{"type":"object","properties":{"path":{"type":"string","description":"Path to .xlsx, .xltx, or .cgrid file"}},"required":["path"]}}"#,
        r#"{"name":"get_outline","description":"Schema-first workbook overview (sheets, bounds, tables, named ranges, formula/error counts, Risk X-Ray score) without dumping cell values.","inputSchema":{"type":"object","properties":{}}}"#,
        r#"{"name":"read_range_compact","description":"Compact TSV range output with optional lossless R1C1 formula compression (compress_r1c1: true).","inputSchema":{"type":"object","properties":{"sheet":{"type":"string"},"range":{"type":"string"},"compress_r1c1":{"type":"boolean","default":false}}}}"#,
        r#"{"name":"patch_cells","description":"Delta-only cell edits with dry_run preview (default true) returning changed values, recalculated dependents, and new Risk X-Ray findings. Writing (dry_run: false) requires --read-write.","inputSchema":{"type":"object","properties":{"sheet":{"type":"string"},"dry_run":{"type":"boolean","default":true},"edits":{"type":"array","items":{"type":"object","properties":{"ref":{"type":"string"},"value":{"type":["string","number","boolean","null"]}},"required":["ref","value"]}}},"required":["edits"]}}"#,
    ]
    .join(",")
}

fn handle_tools_call(state: &mut McpState, id: &str, request_json: &str) -> String {
    let params_raw = extract_raw_json_value(request_json, "params").unwrap_or_default();
    let Some(tool_name) = extract_str_field(&params_raw, "name") else {
        return rpc_error(id, -32602, "INVALID_PARAMS");
    };
    let args_raw = extract_raw_json_value(&params_raw, "arguments")
        .filter(|s| s.trim_start().starts_with('{'))
        .unwrap_or_else(|| "{}".to_owned());

    if tool_name == "open_workbook" {
        let Some(path_str) = extract_str_field(&args_raw, "path") else {
            return tool_result_text(id, "{\"error\":\"INVALID_PARAMS\",\"message\":\"missing path\"}", true);
        };
        let checked_path = match state.validate_path(&path_str) {
            Ok(p) => p,
            Err(e) => {
                let msg = format!("{{\"error\":\"PATH_DENIED\",\"message\":\"{}\"}}", json_escape(&e));
                return tool_result_text(id, &msg, true);
            }
        };
        return match state.load_file(&checked_path) {
            Ok(()) => {
                let outline = state.session.get_outline().to_json();
                tool_result_text(id, &outline, false)
            }
            Err(e) => {
                let msg = format!("{{\"error\":\"LOAD_FAILED\",\"message\":\"{}\"}}", json_escape(&e));
                tool_result_text(id, &msg, true)
            }
        };
    }

    // Wrap tool name + arguments into a standard agent-bridge JSON-RPC call.
    let inner_req = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"{}\",\"params\":{args_raw}}}",
        json_escape(&tool_name)
    );
    let inner_resp = state.session.handle_jsonrpc(&inner_req);
    if let Some(err_obj) = extract_raw_json_value(&inner_resp, "error") {
        tool_result_text(id, &err_obj, true)
    } else if let Some(res_val) = extract_raw_json_value(&inner_resp, "result") {
        if tool_name == "patch_cells"
            && state.mode == PermissionMode::ReadWrite
            && res_val.contains("\"applied\":true")
            && !res_val.contains("\"chg\":[]")
        {
            if let Err(e) = state.persist_after_patch() {
                let _ = state.session.undo();
                let msg = format!(
                    "{{\"error\":\"SAVE_FAILED\",\"message\":\"{}\"}}",
                    json_escape(&e)
                );
                return tool_result_text(id, &msg, true);
            }
        }
        tool_result_text(id, &res_val, false)
    } else {
        tool_result_text(id, &inner_resp, true)
    }
}

fn tool_result_text(id: &str, text: &str, is_error: bool) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{is_error}}}}}",
        json_escape(text)
    )
}

fn rpc_error(id: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
        json_escape(message)
    )
}

fn replace_json_id(json: &str, new_id: &str) -> String {
    let needle = "\"id\":";
    if let Some(pos) = json.find(needle) {
        let val_start = pos + needle.len();
        let rest = &json[val_start..];
        let trimmed = rest.trim_start();
        let lead = rest.len() - trimmed.len();
        let span = json_value_span(trimmed).unwrap_or(0);
        if span > 0 {
            let mut out = String::with_capacity(json.len() + new_id.len());
            out.push_str(&json[..val_start + lead]);
            out.push_str(new_id);
            out.push_str(&trimmed[span..]);
            return out;
        }
    }
    json.to_owned()
}

/// Validates that `s` is a single syntactically balanced JSON object (brackets, strings, escapes).
fn is_balanced_json_object(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut stack: Vec<u8> = Vec::new();
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            match b {
                b'\\' => {
                    i += 1;
                    if i >= bytes.len() {
                        return false;
                    }
                }
                b'"' => in_str = false,
                0x00..=0x1F => return false,
                _ => {}
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => stack.push(b'}'),
            b'[' => stack.push(b']'),
            b'}' | b']' => {
                if stack.pop() != Some(b) {
                    return false;
                }
                if stack.is_empty() {
                    return s[i + 1..].trim().is_empty();
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

fn find_key_value_start(json: &str, key: &str) -> Option<usize> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let s_start = i;
                let parsed = parse_json_str_at(json, &mut i)?;
                if depth == 1 && parsed == key {
                    let rest = &json[i..];
                    let trimmed = rest.trim_start();
                    if let Some(after_colon) = trimmed.strip_prefix(':') {
                        let after_ws = after_colon.trim_start();
                        let offset = (rest.len() - trimmed.len())
                            + 1
                            + (after_colon.len() - after_ws.len());
                        return Some(i + offset);
                    }
                }
                let _ = s_start;
            }
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

fn extract_raw_json_value(json: &str, key: &str) -> Option<String> {
    let start = find_key_value_start(json, key)?;
    let rest = &json[start..];
    let len = json_value_span(rest)?;
    Some(rest[..len].to_owned())
}

fn extract_str_field(json: &str, key: &str) -> Option<String> {
    let start = find_key_value_start(json, key)?;
    let mut i = start;
    parse_json_str_at(json, &mut i)
}

fn json_value_span(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let first = *bytes.first()?;
    match first {
        b'"' => {
            let mut i = 0;
            parse_json_str_at(s, &mut i)?;
            Some(i)
        }
        b'{' | b'[' => {
            let mut i = 0;
            let mut depth = 0i32;
            let mut in_str = false;
            while i < bytes.len() {
                let b = bytes[i];
                if in_str {
                    if b == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b == b'"' {
                        in_str = false;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'"' => in_str = true,
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            let end = s
                .find(|c: char| matches!(c, ',' | '}' | ']' | ' ' | '\t' | '\r' | '\n'))
                .unwrap_or(s.len());
            if end == 0 {
                None
            } else {
                Some(end)
            }
        }
    }
}

fn parse_json_str_at(json: &str, i: &mut usize) -> Option<String> {
    let bytes = json.as_bytes();
    if bytes.get(*i) != Some(&b'"') {
        return None;
    }
    *i += 1;
    let mut out = String::new();
    while *i < bytes.len() {
        match bytes[*i] {
            b'\\' => {
                *i += 1;
                let esc = *bytes.get(*i)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => out.push(esc as char),
                }
                *i += 1;
            }
            b'"' => {
                *i += 1;
                return Some(out);
            }
            _ => {
                let ch = json[*i..].chars().next()?;
                out.push(ch);
                *i += ch.len_utf8();
            }
        }
    }
    None
}
