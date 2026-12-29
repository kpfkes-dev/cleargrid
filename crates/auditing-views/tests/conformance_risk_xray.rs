use auditing_views::{
    audit_workbook_risk, audit_workbook_risk_with_errors, RiskBaseline, RiskSeverity,
    RiskSheetInput,
};

#[test]
fn risk_xray_flags_errors_cycles_volatile_external_magic_and_hidden() {
    let sheets = vec![
        RiskSheetInput {
            name: "Model".to_owned(),
            hidden: false,
            cells: vec![
                ("A1".into(), "=B1+1".into()),
                ("B1".into(), "=A1*1.075".into()),
                ("C1".into(), "#REF!".into()),
                ("D1".into(), "=NOW()".into()),
                ("E1".into(), "=WEBSERVICE(\"https://example.com\")".into()),
                ("F1".into(), "=10+20".into()),
            ],
        },
        RiskSheetInput {
            name: "Secrets".to_owned(),
            hidden: true,
            cells: vec![("A1".into(), "42".into())],
        },
    ];

    let report = audit_workbook_risk(&sheets);
    assert_eq!(report.formula_count, 5);
    assert_eq!(report.error_cells, 1);
    assert_eq!(report.circular_refs, 2);
    assert_eq!(report.volatile_formulas, 1);
    assert_eq!(report.external_links, 1);
    assert_eq!(report.hardcoded_in_formulas, 2); // 1.075 and 20
    assert_eq!(report.hidden_sheets, 1);
    assert!(report.risk_score >= 80);
    assert!(report.findings.iter().any(|f| f.severity == RiskSeverity::Critical && f.category == "circular_ref"));

    let json = report.to_json();
    assert!(json.contains("\"risk_score\":") && json.contains("\"circular_ref\"") && json.contains("\"hidden_sheet\""));
}

#[test]
fn risk_xray_clean_workbook_scores_zero() {
    let sheets = vec![RiskSheetInput {
        name: "Clean".to_owned(),
        hidden: false,
        cells: vec![
            ("A1".into(), "10".into()),
            ("A2".into(), "20".into()),
            ("A3".into(), "=SUM(A1,A2)".into()),
        ],
    }];
    let report = audit_workbook_risk(&sheets);
    assert_eq!(report.risk_score, 0);
    assert!(report.findings.is_empty());
}

#[test]
fn risk_baseline_round_trip_determinism_and_partition() {
    let sheets = vec![RiskSheetInput {
        name: "Sales \"Q1\"".to_owned(),
        hidden: false,
        cells: vec![
            ("C1".into(), "=NOW()".into()),
            ("A1".into(), "=10/0".into()),
        ],
    }];
    let eval_errors = vec![("Sales \"Q1\"".to_owned(), "A1".to_owned(), "#DIV/0!".to_owned())];
    let r1 = audit_workbook_risk_with_errors(&sheets, &eval_errors);
    assert_eq!(r1.error_cells, 1);
    assert_eq!(r1.volatile_formulas, 1);

    let b1 = RiskBaseline::from_report(&r1);
    let json1 = b1.to_json();
    let parsed = RiskBaseline::from_json(&json1).unwrap();
    assert_eq!(parsed, b1);
    assert_eq!(parsed.to_json(), json1);

    // Add a new risk finding and verify partition separates acked vs new.
    let sheets2 = vec![RiskSheetInput {
        name: "Sales \"Q1\"".to_owned(),
        hidden: false,
        cells: vec![
            ("C1".into(), "=NOW()".into()),
            ("A1".into(), "=10/0".into()),
            ("D1".into(), "#REF!".into()),
        ],
    }];
    let r2 = audit_workbook_risk_with_errors(&sheets2, &eval_errors);
    let (new_f, acked_f) = parsed.partition(&r2);
    assert_eq!(acked_f.len(), 2);
    assert_eq!(new_f.len(), 1);
    assert_eq!(new_f[0].category, "error_cell");
    assert_eq!(new_f[0].location, "Sales \"Q1\"!D1");

    assert!(RiskBaseline::from_json("{\"version\":99,\"entries\":[]}").is_err());
    assert!(RiskBaseline::from_json("{bad").is_err());
}

#[test]
fn risk_xray_ignores_string_literals_and_structured_table_refs() {
    let sheets = vec![RiskSheetInput {
        name: "Clean".to_owned(),
        hidden: false,
        cells: vec![
            ("A1".into(), "=SUM(Table1[Sales])".into()),
            ("A2".into(), "=\"report[1].txt\"".into()),
            ("A3".into(), "=\" NOW() \"".into()),
            ("A4".into(), "=\"#N/A\"".into()),
            ("A5".into(), "=IF(A1>0,\"say \"\"TODAY()\"\" and #REF!\",\"ok\")".into()),
        ],
    }];
    let report = audit_workbook_risk(&sheets);
    assert_eq!(report.error_cells, 0, "findings={:?}", report.findings);
    assert_eq!(report.volatile_formulas, 0, "findings={:?}", report.findings);
    assert_eq!(report.external_links, 0, "findings={:?}", report.findings);
    assert_eq!(report.risk_score, 0, "findings={:?}", report.findings);

    // Real external workbook refs, volatile calls, and unquoted errors must still be flagged.
    let flagged = vec![RiskSheetInput {
        name: "Dirty".to_owned(),
        hidden: false,
        cells: vec![
            ("A1".into(), "=[Book1.xlsx]Sheet1!A1".into()),
            ("A2".into(), "='[My Book.xlsx]Sheet 1'!B2".into()),
            ("A3".into(), "=NOW()".into()),
            ("A4".into(), "=#N/A".into()),
        ],
    }];
    let r2 = audit_workbook_risk(&flagged);
    assert_eq!(r2.external_links, 2, "findings={:?}", r2.findings);
    assert_eq!(r2.volatile_formulas, 1, "findings={:?}", r2.findings);
    assert_eq!(r2.error_cells, 1, "findings={:?}", r2.findings);
}
