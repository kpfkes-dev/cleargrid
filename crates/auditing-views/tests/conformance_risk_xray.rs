use auditing_views::{audit_workbook_risk, RiskSeverity, RiskSheetInput};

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
