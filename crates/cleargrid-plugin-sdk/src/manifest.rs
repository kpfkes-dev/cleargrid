#![forbid(unsafe_code)]

//! Plugin manifest schema, capability taxonomy, and validation rules.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginRuntime {
    Native,
    JsonRpc,
    Grpc,
    Wasm,
}

impl PluginRuntime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::JsonRpc => "json-rpc",
            Self::Grpc => "grpc",
            Self::Wasm => "wasm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    Udf,
    CellsRead,
    CellsWrite,
    Network,
    Filesystem,
    Clipboard,
}

impl Capability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Udf => "udf",
            Self::CellsRead => "cells.read",
            Self::CellsWrite => "cells.write",
            Self::Network => "network",
            Self::Filesystem => "filesystem",
            Self::Clipboard => "clipboard",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionSpec {
    pub name: String,
    pub description: String,
    pub min_args: usize,
    pub max_args: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub runtime: PluginRuntime,
    pub entry: String,
    pub capabilities: Vec<Capability>,
    pub functions: Vec<FunctionSpec>,
}

impl PluginManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("plugin id must not be empty".into());
        }
        if self.name.trim().is_empty() {
            return Err("plugin name must not be empty".into());
        }
        if self.version.trim().is_empty() {
            return Err("plugin version must not be empty".into());
        }
        if self.entry.trim().is_empty() {
            return Err("plugin entry must not be empty".into());
        }
        let mut seen = HashSet::new();
        for f in &self.functions {
            let key = f.name.to_ascii_uppercase();
            if key.is_empty() {
                return Err("function name must not be empty".into());
            }
            if !seen.insert(key) {
                return Err(format!("duplicate function name '{}'", f.name));
            }
            if let Some(mx) = f.max_args {
                if mx < f.min_args {
                    return Err(format!("function '{}' has max_args < min_args", f.name));
                }
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let caps: Vec<String> = self
            .capabilities
            .iter()
            .map(|c| format!("\"{}\"", c.as_str()))
            .collect();
        let fns: Vec<String> = self
            .functions
            .iter()
            .map(|f| {
                let max_s = f.max_args.map(|m| m.to_string()).unwrap_or_else(|| "null".into());
                format!(
                    "{{\"name\":\"{}\",\"min_args\":{},\"max_args\":{}}}",
                    escape_json(&f.name),
                    f.min_args,
                    max_s
                )
            })
            .collect();
        format!(
            "{{\"id\":\"{}\",\"name\":\"{}\",\"version\":\"{}\",\"runtime\":\"{}\",\"capabilities\":[{}],\"functions\":[{}]}}",
            escape_json(&self.id),
            escape_json(&self.name),
            escape_json(&self.version),
            self.runtime.as_str(),
            caps.join(","),
            fns.join(",")
        )
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
