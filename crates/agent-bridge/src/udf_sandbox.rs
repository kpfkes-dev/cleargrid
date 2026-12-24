#![forbid(unsafe_code)]

//! Sandboxed Custom Functions (UDF) host:
//! - Safe native Rust UDF registry implementing `calc_graph::FunctionHandler`
//! - Strict WASM binary validator & import capability guard (no fake VM)
//! - Fail-closed local Python UDF subprocess runner (explicit opt-in, stdin JSON, no shell)

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

use calc_graph::FunctionHandler;
use engine_core::{CellError, CellValue};

pub const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6D];
pub const WASM_VERSION_1: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

/// Security policy governing custom functions. Fail-closed by default.
#[derive(Debug, Clone)]
pub struct SandboxPolicy {
    pub allow_local_python: bool,
    pub python_bin: String,
    pub allowed_python_fns: BTreeSet<String>,
    pub max_wasm_bytes: usize,
    pub max_output_bytes: usize,
    pub forbid_wasi_imports: bool,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        Self {
            allow_local_python: false,
            python_bin: "python".to_owned(),
            allowed_python_fns: BTreeSet::new(),
            max_wasm_bytes: 1_048_576,
            max_output_bytes: 65_536,
            forbid_wasi_imports: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdfError {
    SandboxDenied(String),
    InvalidName(String),
    InvalidWasm(String),
    WasmRuntimeNotEnabled,
    ExecutionFailed(String),
    OutputTooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmModuleInfo {
    pub byte_len: usize,
    pub sections: Vec<u8>,
    pub imports: Vec<(String, String)>,
}

/// Validates a WASM binary's magic header, version, size budget, and import capability rules.
pub fn validate_wasm_module(bytes: &[u8], policy: &SandboxPolicy) -> Result<WasmModuleInfo, UdfError> {
    if bytes.len() > policy.max_wasm_bytes {
        return Err(UdfError::InvalidWasm(format!(
            "module exceeds max_wasm_bytes ({} > {})",
            bytes.len(),
            policy.max_wasm_bytes
        )));
    }
    if bytes.len() < 8 || bytes[0..4] != WASM_MAGIC || bytes[4..8] != WASM_VERSION_1 {
        return Err(UdfError::InvalidWasm("invalid WASM magic or version".to_owned()));
    }

    let mut pos = 8usize;
    let mut sections = Vec::new();
    let mut imports = Vec::new();

    while pos < bytes.len() {
        let sec_id = bytes[pos];
        pos += 1;
        let sec_len = read_leb_u32(bytes, &mut pos)
            .ok_or_else(|| UdfError::InvalidWasm("truncated section length".to_owned()))?
            as usize;
        let sec_end = pos
            .checked_add(sec_len)
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| UdfError::InvalidWasm("truncated section body".to_owned()))?;
        sections.push(sec_id);

        // Section 2 = Import section: parse (module, field) pairs to enforce sandbox policy.
        if sec_id == 2 {
            let mut ip = pos;
            if let Some(count) = read_leb_u32(bytes, &mut ip) {
                for _ in 0..count {
                    let Some(m_len) = read_leb_u32(bytes, &mut ip).map(|v| v as usize) else { break };
                    if ip + m_len > sec_end { break; }
                    let module = String::from_utf8_lossy(&bytes[ip..ip + m_len]).into_owned();
                    ip += m_len;

                    let Some(f_len) = read_leb_u32(bytes, &mut ip).map(|v| v as usize) else { break };
                    if ip + f_len > sec_end { break; }
                    let field = String::from_utf8_lossy(&bytes[ip..ip + f_len]).into_owned();
                    ip += f_len;

                    // Skip import descriptor kind + payload conservatively.
                    if ip >= sec_end { break; }
                    let kind = bytes[ip];
                    ip += 1;
                    match kind {
                        0 => { let _ = read_leb_u32(bytes, &mut ip); } // func type idx
                        1 => { ip += 1; let _ = read_leb_u32(bytes, &mut ip); } // table
                        2 | 3 => {
                            if let Some(flags) = read_leb_u32(bytes, &mut ip) {
                                let _ = read_leb_u32(bytes, &mut ip);
                                if flags & 1 != 0 { let _ = read_leb_u32(bytes, &mut ip); }
                            }
                        }
                        _ => break,
                    }

                    if policy.forbid_wasi_imports {
                        let ml = module.to_ascii_lowercase();
                        let fl = field.to_ascii_lowercase();
                        if ml.contains("wasi") || ml.contains("sock") || fl.contains("http") || fl.contains("env_exec") {
                            return Err(UdfError::SandboxDenied(format!(
                                "forbidden WASM import: {module}::{field}"
                            )));
                        }
                    }
                    imports.push((module, field));
                }
            }
        }
        pos = sec_end;
    }

    Ok(WasmModuleInfo {
        byte_len: bytes.len(),
        sections,
        imports,
    })
}

fn read_leb_u32(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let mut result = 0u32;
    let mut shift = 0u32;
    loop {
        let b = *bytes.get(*pos)?;
        *pos += 1;
        result |= u32::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
        if shift >= 35 {
            return None;
        }
    }
}

type NativeUdf = Arc<dyn Fn(&[CellValue]) -> CellValue + Send + Sync>;

/// Sandboxed registry for custom worksheet functions (native Rust, validated WASM, opt-in Python).
#[derive(Clone, Default)]
pub struct UdfRegistry {
    pub policy: SandboxPolicy,
    native_fns: BTreeMap<String, NativeUdf>,
    wasm_modules: BTreeMap<String, WasmModuleInfo>,
}

impl UdfRegistry {
    pub fn new(policy: SandboxPolicy) -> Self {
        Self {
            policy,
            native_fns: BTreeMap::new(),
            wasm_modules: BTreeMap::new(),
        }
    }

    pub fn validate_name(name: &str) -> Result<String, UdfError> {
        let clean = name.trim().to_ascii_uppercase();
        if clean.is_empty()
            || clean.len() > 64
            || !clean
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
            || !clean.as_bytes()[0].is_ascii_alphabetic()
        {
            return Err(UdfError::InvalidName(name.to_owned()));
        }
        Ok(clean)
    }

    pub fn register_native<F>(&mut self, name: &str, f: F) -> Result<(), UdfError>
    where
        F: Fn(&[CellValue]) -> CellValue + Send + Sync + 'static,
    {
        let key = Self::validate_name(name)?;
        self.native_fns.insert(key, Arc::new(f));
        Ok(())
    }

    pub fn register_wasm(&mut self, name: &str, bytes: &[u8]) -> Result<WasmModuleInfo, UdfError> {
        let key = Self::validate_name(name)?;
        let info = validate_wasm_module(bytes, &self.policy)?;
        self.wasm_modules.insert(key, info.clone());
        Ok(info)
    }

    pub fn call_wasm(&self, name: &str, _args: &[CellValue]) -> Result<CellValue, UdfError> {
        let key = Self::validate_name(name)?;
        if !self.wasm_modules.contains_key(&key) {
            return Err(UdfError::InvalidName(format!("unregistered WASM UDF: {key}")));
        }
        // Fail honestly until an embedded WASM runtime crate (e.g. wasmi) is explicitly approved.
        Err(UdfError::WasmRuntimeNotEnabled)
    }

    /// Executes an allowlisted local Python UDF snippet via `stdin` (no shell interpolation).
    /// Requires `policy.allow_local_python == true` AND membership in `policy.allowed_python_fns`.
    pub fn invoke_python_udf(
        &self,
        fn_name: &str,
        script_body: &str,
        args: &[f64],
    ) -> Result<CellValue, UdfError> {
        if !self.policy.allow_local_python {
            return Err(UdfError::SandboxDenied(
                "local Python UDF execution disabled by SandboxPolicy".to_owned(),
            ));
        }
        let key = Self::validate_name(fn_name)?;
        if !self.policy.allowed_python_fns.contains(&key)
            && !self.policy.allowed_python_fns.contains(fn_name)
        {
            return Err(UdfError::SandboxDenied(format!(
                "Python UDF '{fn_name}' is not in allowed_python_fns"
            )));
        }
        let args_json = args
            .iter()
            .map(|v| format!("{v}"))
            .collect::<Vec<_>>()
            .join(",");
        let wrapper = format!(
            "import json\n{script_body}\nprint(json.dumps({fn_name}(*[{args_json}])))\n"
        );
        let mut child = Command::new(&self.policy.python_bin)
            .args(["-I", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| UdfError::ExecutionFailed(e.to_string()))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(wrapper.as_bytes())
                .map_err(|e| UdfError::ExecutionFailed(e.to_string()))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| UdfError::ExecutionFailed(e.to_string()))?;
        if output.stdout.len() > self.policy.max_output_bytes {
            return Err(UdfError::OutputTooLarge);
        }
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(UdfError::ExecutionFailed(err));
        }
        let out_s = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if let Ok(n) = out_s.parse::<f64>() {
            Ok(CellValue::number(n))
        } else if out_s == "true" {
            Ok(CellValue::Bool(true))
        } else if out_s == "false" {
            Ok(CellValue::Bool(false))
        } else if let Some(inner) = out_s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Ok(CellValue::Text(inner.to_owned()))
        } else {
            Ok(CellValue::Text(out_s))
        }
    }
}

impl FunctionHandler for UdfRegistry {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        let key = name.trim().to_ascii_uppercase();
        if let Some(f) = self.native_fns.get(&key) {
            return Some(f(args));
        }
        if self.wasm_modules.contains_key(&key) {
            return Some(CellValue::Error(CellError::Calc));
        }
        None
    }
}
