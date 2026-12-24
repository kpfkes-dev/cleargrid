#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use cleargrid_plugin_sdk::{
    dispatch_rpc, validate_wasm_plugin_bytes, Capability, FunctionSpec, HostPolicy,
    JsonRpcRequest, PluginError, PluginManifest, PluginRegistry, PluginRuntime, WasmCheck,
};
use engine_core::CellValue;

fn sample_manifest(caps: Vec<Capability>) -> PluginManifest {
    PluginManifest {
        id: "acme.math".into(),
        name: "Acme Math".into(),
        version: "1.0.0".into(),
        runtime: PluginRuntime::Native,
        entry: "libacme_math".into(),
        capabilities: caps,
        functions: vec![FunctionSpec {
            name: "ACME.DOUBLE".into(),
            description: "Doubles a number".into(),
            min_args: 1,
            max_args: Some(1),
        }],
    }
}

#[test]
fn manifest_validation_and_capability_default_deny() {
    let mut reg = PluginRegistry::new(HostPolicy::default());
    // Network denied under fail-closed default policy
    let res = reg.register_native(sample_manifest(vec![Capability::Network]), BTreeMap::new());
    assert_eq!(res, Err(PluginError::CapabilityDenied(Capability::Network)));

    // Invalid empty id rejected
    let mut bad = sample_manifest(vec![Capability::Udf]);
    bad.id = "   ".into();
    assert!(matches!(
        reg.register_native(bad, BTreeMap::new()),
        Err(PluginError::InvalidManifest(_))
    ));
}

#[test]
fn native_plugin_jsonrpc_dispatch_and_errors() {
    let mut reg = PluginRegistry::new(HostPolicy::default());
    let mut handlers = BTreeMap::new();
    handlers.insert(
        "ACME.DOUBLE".to_owned(),
        Arc::new(|args: &[CellValue]| match args.first() {
            Some(CellValue::Number(n)) => Ok(CellValue::number(n * 2.0)),
            _ => Err("expected number".into()),
        }) as _,
    );
    reg.register_native(sample_manifest(vec![Capability::Udf]), handlers)
        .expect("register plugin");

    let list = dispatch_rpc(
        &reg,
        &JsonRpcRequest {
            id: "1".into(),
            method: "plugin.list".into(),
            params_name: None,
            args: vec![],
        },
    );
    assert!(list.ok);
    assert!(list.result_json.contains("\"acme.math\""));

    let call = dispatch_rpc(
        &reg,
        &JsonRpcRequest {
            id: "2".into(),
            method: "plugin.call".into(),
            params_name: Some("ACME.DOUBLE".into()),
            args: vec![CellValue::Number(21.0)],
        },
    );
    assert!(call.ok);
    assert!(call.to_wire_json().contains("\"value\":42"));

    let unknown = dispatch_rpc(
        &reg,
        &JsonRpcRequest {
            id: "3".into(),
            method: "plugin.nope".into(),
            params_name: None,
            args: vec![],
        },
    );
    assert!(!unknown.ok);
    assert_eq!(unknown.error_code, Some(-32601));
}

#[test]
fn wasm_abi_validator_enforces_header_and_blocks_wasi() {
    let good = b"\0asm\x01\x00\x00\x00";
    assert_eq!(
        validate_wasm_plugin_bytes(good, 1024),
        WasmCheck::Valid { byte_len: 8 }
    );
    assert_eq!(
        validate_wasm_plugin_bytes(b"not-wasm", 1024),
        WasmCheck::InvalidHeader
    );
    let mut bad_wasi = good.to_vec();
    bad_wasi.extend_from_slice(b"wasi_snapshot_preview1");
    assert_eq!(
        validate_wasm_plugin_bytes(&bad_wasi, 1024),
        WasmCheck::ForbiddenImport("wasi_snapshot_preview1".into())
    );
}
