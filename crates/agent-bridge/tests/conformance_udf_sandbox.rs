use agent_bridge::{
    validate_wasm_module, SandboxPolicy, UdfError, UdfRegistry, WASM_MAGIC, WASM_VERSION_1,
};
use calc_graph::{CalcConfig, CalcEngine, CellKey, FunctionHandler};
use engine_core::{CellCoord, CellError, CellValue};

fn build_minimal_wasm(imports: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION_1);
    if !imports.is_empty() {
        let mut body = Vec::new();
        body.push(imports.len() as u8);
        for (m, f) in imports {
            body.push(m.len() as u8);
            body.extend_from_slice(m.as_bytes());
            body.push(f.len() as u8);
            body.extend_from_slice(f.as_bytes());
            body.push(0x00); // func import
            body.push(0x00); // type index 0
        }
        out.push(0x02); // import section id
        out.push(body.len() as u8);
        out.extend_from_slice(&body);
    }
    out
}

#[test]
fn native_udf_plugs_into_calc_engine() {
    let mut reg = UdfRegistry::new(SandboxPolicy::default());
    reg.register_native("DOUBLE_ADD", |args| {
        let a = match args.first() {
            Some(CellValue::Number(n)) => *n,
            _ => 0.0,
        };
        let b = match args.get(1) {
            Some(CellValue::Number(n)) => *n,
            _ => 0.0,
        };
        CellValue::number((a + b) * 2.0)
    })
    .unwrap();

    assert_eq!(
        reg.call("double_add", &[CellValue::Number(3.0), CellValue::Number(4.0)]),
        Some(CellValue::Number(14.0))
    );

    let mut engine = CalcEngine::new(CalcConfig::default());
    let sh = engine.add_sheet("S").unwrap();
    let a1 = CellKey::new(sh, CellCoord::new(1, 1).unwrap());
    let a2 = CellKey::new(sh, CellCoord::new(2, 1).unwrap());
    engine.set_value(a1, CellValue::Number(5.0));
    engine.set_formula(a2, "=DOUBLE_ADD(A1,10)").unwrap();
    engine.recalculate_with_handler(&reg);
    assert_eq!(engine.get_value(a2), CellValue::Number(30.0));
}

#[test]
fn wasm_validator_enforces_header_and_blocks_wasi() {
    let policy = SandboxPolicy::default();
    assert!(matches!(validate_wasm_module(b"notwasm", &policy), Err(UdfError::InvalidWasm(_))));

    let clean = build_minimal_wasm(&[("math", "sin")]);
    let info = validate_wasm_module(&clean, &policy).unwrap();
    assert_eq!(info.imports, vec![("math".to_owned(), "sin".to_owned())]);

    let wasi = build_minimal_wasm(&[("wasi_snapshot_preview1", "fd_write")]);
    assert!(matches!(validate_wasm_module(&wasi, &policy), Err(UdfError::SandboxDenied(_))));

    let mut reg = UdfRegistry::new(policy);
    reg.register_wasm("CUSTOM_WASM", &clean).unwrap();
    assert_eq!(reg.call_wasm("CUSTOM_WASM", &[]), Err(UdfError::WasmRuntimeNotEnabled));
    assert_eq!(reg.call("CUSTOM_WASM", &[]), Some(CellValue::Error(CellError::Calc)));
}

#[test]
fn python_udf_fail_closed_and_isolated_execution() {
    // Default policy strictly denies local Python execution.
    let reg_denied = UdfRegistry::new(SandboxPolicy::default());
    assert!(matches!(
        reg_denied.invoke_python_udf("add", "def add(a, b): return a + b", &[2.0, 3.0]),
        Err(UdfError::SandboxDenied(_))
    ));

    // Explicit opt-in + allowlist runs Python with `-I` isolated mode via stdin.
    let mut policy = SandboxPolicy {
        allow_local_python: true,
        ..Default::default()
    };
    policy.allowed_python_fns.insert("my_add".to_owned());
    let reg = UdfRegistry::new(policy);

    assert_eq!(
        reg.invoke_python_udf("my_add", "def my_add(a, b): return a + b", &[12.0, 30.0]),
        Ok(CellValue::Number(42.0))
    );
    assert!(matches!(
        reg.invoke_python_udf("evil", "def evil(): return 1", &[]),
        Err(UdfError::SandboxDenied(_))
    ));
}
