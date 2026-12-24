#![forbid(unsafe_code)]

//! Cross-platform JSON-RPC 2.0 wire contract for ClearGrid extension hosts.

use engine_core::CellValue;

use crate::host::{PluginError, PluginRegistry};

#[derive(Debug, Clone, PartialEq)]
pub struct JsonRpcRequest {
    pub id: String,
    pub method: String,
    pub params_name: Option<String>,
    pub args: Vec<CellValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonRpcResponse {
    pub id: String,
    pub ok: bool,
    pub result_json: String,
    pub error_code: Option<i32>,
    pub error_message: Option<String>,
}

impl JsonRpcResponse {
    pub fn to_wire_json(&self) -> String {
        if self.ok {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":\"{}\",\"result\":{}}}",
                self.id, self.result_json
            )
        } else {
            let code = self.error_code.unwrap_or(-32000);
            let msg = self
                .error_message
                .as_deref()
                .unwrap_or("plugin error")
                .replace('"', "\\\"");
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":\"{}\",\"error\":{{\"code\":{},\"message\":\"{}\"}}}}",
                self.id, code, msg
            )
        }
    }
}

/// Dispatches a JSON-RPC 2.0 plugin call against a [`PluginRegistry`].
///
/// Supported methods:
/// - `plugin.list` -> array of registered plugin manifests
/// - `plugin.manifest` (`params_name = plugin_id`) -> single plugin manifest
/// - `plugin.call` (`params_name = fn_name`, `args`) -> evaluated `CellValue` JSON
pub fn dispatch_rpc(registry: &PluginRegistry, req: &JsonRpcRequest) -> JsonRpcResponse {
    match req.method.as_str() {
        "plugin.list" => {
            let items: Vec<String> = registry.list_plugins().iter().map(|m| m.to_json()).collect();
            JsonRpcResponse {
                id: req.id.clone(),
                ok: true,
                result_json: format!("[{}]", items.join(",")),
                error_code: None,
                error_message: None,
            }
        }
        "plugin.manifest" => {
            let Some(pid) = req.params_name.as_deref() else {
                return err_resp(&req.id, -32602, "missing plugin id");
            };
            match registry.get_manifest(pid) {
                Some(m) => JsonRpcResponse {
                    id: req.id.clone(),
                    ok: true,
                    result_json: m.to_json(),
                    error_code: None,
                    error_message: None,
                },
                None => err_resp(&req.id, -32001, &format!("plugin not found: '{pid}'")),
            }
        }
        "plugin.call" => {
            let Some(fname) = req.params_name.as_deref() else {
                return err_resp(&req.id, -32602, "missing function name");
            };
            match registry.invoke_function(fname, &req.args) {
                Ok(v) => JsonRpcResponse {
                    id: req.id.clone(),
                    ok: true,
                    result_json: cell_val_json(&v),
                    error_code: None,
                    error_message: None,
                },
                Err(PluginError::FunctionNotFound(m)) => err_resp(&req.id, -32601, &m),
                Err(e) => err_resp(&req.id, -32001, &e.to_string()),
            }
        }
        other => err_resp(&req.id, -32601, &format!("method not found: '{other}'")),
    }
}

fn err_resp(id: &str, code: i32, msg: &str) -> JsonRpcResponse {
    JsonRpcResponse {
        id: id.to_owned(),
        ok: false,
        result_json: "null".into(),
        error_code: Some(code),
        error_message: Some(msg.to_owned()),
    }
}

fn cell_val_json(v: &CellValue) -> String {
    match v {
        CellValue::Empty => "{\"type\":\"empty\"}".into(),
        CellValue::Number(n) => format!("{{\"type\":\"number\",\"value\":{n}}}"),
        CellValue::Bool(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
        CellValue::Text(s) => format!("{{\"type\":\"text\",\"value\":\"{}\"}}", s.replace('"', "\\\"")),
        CellValue::Error(e) => format!("{{\"type\":\"error\",\"value\":\"{}\"}}", e.as_str()),
        CellValue::Array { .. } => "{\"type\":\"array\"}".into(),
        CellValue::Image(i) => format!("{{\"type\":\"image\",\"alt\":\"{}\"}}", i.alt_text.replace('"', "\\\"")),
    }
}
