use auditing_views::xray_trace_formula;

#[test]
fn xray_expands_refs_ranges_nested_calls_and_let_lambda() {
    let trace = xray_trace_formula(
        "=SUM(A1:A3)+B1",
        |r| match r {
            "A1" => Some("10".into()),
            "A2" => Some("20".into()),
            "A3" => Some("30".into()),
            "B1" => Some("5".into()),
            _ => None,
        },
        |expr| match expr {
            "=SUM({10,20,30})" => "60".into(),
            "=60+5" => "65".into(),
            _ => "0".into(),
        },
    );
    assert_eq!(trace.final_value, "65");
    assert!(trace.error_origin.is_none());
    assert!(trace.steps.iter().any(|s| s.kind == "range" && s.expression == "A1:A3" && s.value == "{10,20,30}"));
    assert!(trace.steps.iter().any(|s| s.kind == "ref" && s.expression == "B1" && s.value == "5"));
    assert!(trace.steps.iter().any(|s| s.kind == "func" && s.expression == "SUM({10,20,30})" && s.value == "60"));
    let json = trace.to_json();
    assert!(json.contains("\"final_value\":\"65\"") && json.contains("\"error_origin\":null"));
}

#[test]
fn xray_pinpoints_exact_error_origin_node() {
    // Error originating from a referenced cell (#REF!)
    let t_ref = xray_trace_formula(
        "=SUM(A1,B1)+1",
        |r| match r {
            "A1" => Some("5".into()),
            "B1" => Some("#REF!".into()),
            _ => None,
        },
        |_| "#REF!".into(),
    );
    assert_eq!(t_ref.final_value, "#REF!");
    let origin = t_ref.error_origin.expect("expected error_origin");
    assert_eq!(origin.kind, "ref");
    assert_eq!(origin.expression, "B1");
    assert_eq!(origin.error.as_deref(), Some("#REF!"));

    // Error originating from division by zero inside arithmetic step
    let t_div = xray_trace_formula(
        "=A1/B1",
        |r| match r {
            "A1" => Some("10".into()),
            "B1" => Some("0".into()),
            _ => None,
        },
        |_| "#DIV/0!".into(),
    );
    assert_eq!(t_div.final_value, "#DIV/0!");
    let div_origin = t_div.error_origin.expect("expected #DIV/0! origin");
    assert_eq!(div_origin.error.as_deref(), Some("#DIV/0!"));

    // Error originating from a function call (#N/A)
    let t_fn = xray_trace_formula(
        "=1+MATCH(\"z\",{\"a\",\"b\"},0)",
        |_| None,
        |expr| {
            if expr.contains("MATCH") {
                "#N/A".into()
            } else {
                "0".into()
            }
        },
    );
    assert_eq!(t_fn.final_value, "#N/A");
    let fn_origin = t_fn.error_origin.expect("expected #N/A origin");
    assert_eq!(fn_origin.kind, "func");
    assert_eq!(fn_origin.error.as_deref(), Some("#N/A"));

    // LET/LAMBDA recognition
    let t_let = xray_trace_formula(
        "=LET(x,2,x*3)+LAMBDA(y,y+1)(4)",
        |_| None,
        |expr| {
            if expr.starts_with("=LET(") {
                "6".into()
            } else if expr.starts_with("=LAMBDA(") {
                "5".into()
            } else {
                "11".into()
            }
        },
    );
    assert_eq!(t_let.final_value, "11");
    assert!(t_let.steps.iter().any(|s| s.kind == "let" && s.value == "6"));
    assert!(t_let.steps.iter().any(|s| s.kind == "lambda" && s.value == "5"));
}
