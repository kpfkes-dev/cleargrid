#![forbid(unsafe_code)]

//! ClearGrid `cleargrid-plugin-sdk`: cross-platform JSON-RPC/gRPC/WASM extension SDK
//! with capability-gated fail-closed sandboxing.

pub mod host;
pub mod jsonrpc;
pub mod manifest;
pub mod wasm_abi;

pub use host::{HostPolicy, PluginError, PluginFunction, PluginRegistry};
pub use jsonrpc::{dispatch_rpc, JsonRpcRequest, JsonRpcResponse};
pub use manifest::{Capability, FunctionSpec, PluginManifest, PluginRuntime};
pub use wasm_abi::{validate_wasm_plugin_bytes, WasmCheck};
