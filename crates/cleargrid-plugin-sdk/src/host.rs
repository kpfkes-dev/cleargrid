#![forbid(unsafe_code)]

//! Capability-gated plugin registry and host execution policy.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use engine_core::CellValue;

use crate::manifest::{Capability, PluginManifest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    InvalidManifest(String),
    CapabilityDenied(Capability),
    DuplicatePlugin(String),
    FunctionNotFound(String),
    PayloadTooLarge { size: usize, limit: usize },
    Runtime(String),
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidManifest(m) => write!(f, "invalid manifest: {m}"),
            Self::CapabilityDenied(c) => write!(f, "capability denied by policy: '{}'", c.as_str()),
            Self::DuplicatePlugin(id) => write!(f, "plugin already registered: '{id}'"),
            Self::FunctionNotFound(n) => write!(f, "plugin function not found: '{n}'"),
            Self::PayloadTooLarge { size, limit } => {
                write!(f, "payload size {size} exceeds limit {limit}")
            }
            Self::Runtime(m) => write!(f, "plugin runtime error: {m}"),
        }
    }
}

impl std::error::Error for PluginError {}

/// Host security policy governing which capabilities plugins may request.
#[derive(Debug, Clone)]
pub struct HostPolicy {
    pub allowed_capabilities: HashSet<Capability>,
    pub max_payload_bytes: usize,
}

impl Default for HostPolicy {
    /// Fail-closed default: only pure `Udf` and `CellsRead` are permitted.
    fn default() -> Self {
        let mut allowed_capabilities = HashSet::new();
        allowed_capabilities.insert(Capability::Udf);
        allowed_capabilities.insert(Capability::CellsRead);
        Self {
            allowed_capabilities,
            max_payload_bytes: 1_048_576,
        }
    }
}

pub type PluginFunction = Arc<dyn Fn(&[CellValue]) -> Result<CellValue, String> + Send + Sync>;

struct RegisteredPlugin {
    manifest: PluginManifest,
    handlers: BTreeMap<String, PluginFunction>,
}

/// Thread-safe registry for native / JSON-RPC / gRPC / WASM plugin metadata & handlers.
pub struct PluginRegistry {
    policy: HostPolicy,
    plugins: BTreeMap<String, RegisteredPlugin>,
    fn_index: BTreeMap<String, String>,
}

impl PluginRegistry {
    pub fn new(policy: HostPolicy) -> Self {
        Self {
            policy,
            plugins: BTreeMap::new(),
            fn_index: BTreeMap::new(),
        }
    }

    pub fn policy(&self) -> &HostPolicy {
        &self.policy
    }

    pub fn register_native(
        &mut self,
        manifest: PluginManifest,
        handlers: BTreeMap<String, PluginFunction>,
    ) -> Result<(), PluginError> {
        manifest.validate().map_err(PluginError::InvalidManifest)?;
        if self.plugins.contains_key(&manifest.id) {
            return Err(PluginError::DuplicatePlugin(manifest.id));
        }
        for &cap in &manifest.capabilities {
            if !self.policy.allowed_capabilities.contains(&cap) {
                return Err(PluginError::CapabilityDenied(cap));
            }
        }
        let mut norm_handlers = BTreeMap::new();
        for (name, handler) in handlers {
            let key = name.to_ascii_uppercase();
            self.fn_index.insert(key.clone(), manifest.id.clone());
            norm_handlers.insert(key, handler);
        }
        self.plugins.insert(
            manifest.id.clone(),
            RegisteredPlugin {
                manifest,
                handlers: norm_handlers,
            },
        );
        Ok(())
    }

    pub fn list_plugins(&self) -> Vec<&PluginManifest> {
        self.plugins.values().map(|p| &p.manifest).collect()
    }

    pub fn get_manifest(&self, id: &str) -> Option<&PluginManifest> {
        self.plugins.get(id).map(|p| &p.manifest)
    }

    pub fn invoke_function(&self, name: &str, args: &[CellValue]) -> Result<CellValue, PluginError> {
        let key = name.to_ascii_uppercase();
        let pid = self
            .fn_index
            .get(&key)
            .ok_or_else(|| PluginError::FunctionNotFound(name.to_owned()))?;
        let plugin = self
            .plugins
            .get(pid)
            .ok_or_else(|| PluginError::FunctionNotFound(name.to_owned()))?;
        let handler = plugin
            .handlers
            .get(&key)
            .ok_or_else(|| PluginError::FunctionNotFound(name.to_owned()))?;
        handler(args).map_err(PluginError::Runtime)
    }
}
