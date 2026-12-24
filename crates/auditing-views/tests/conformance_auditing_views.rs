use auditing_views::{
    check_cell_flags, clamp_zoom, compute_status_aggregates, display_cell_content, AuditCellKind,
    AuditFlag, CustomView, DependencyAudit, FreezePane, PaneQuadrant, StatusItem, WatchWindow,
};

#[test]
fn precedents_dependents_and_cycles() {
    let mut audit = DependencyAudit::new();
    audit.add_edge("C1", "A1");
    audit.add_edge("C1", "B1");
    audit.add_edge("D1", "C1");

    assert_eq!(audit.direct_precedents("C1"), vec!["A1", "B1"]);
    assert_eq!(audit.all_precedents("D1"), vec!["A1", "B1", "C1"]);
    assert_eq!(audit.direct_dependents("A1"), vec!["C1"]);
    assert_eq!(audit.all_dependents("A1"), vec!["C1", "D1"]);
    assert!(audit.direct_precedents("A1").is_empty());

    let mut cyc = DependencyAudit::new();
    cyc.add_edge("A1", "B1");
    cyc.add_edge("B1", "C1");
    cyc.add_edge("C1", "A1");
    assert_eq!(cyc.all_precedents("A1"), vec!["B1", "C1"]);
    assert_eq!(cyc.all_dependents("A1"), vec!["B1", "C1"]);
}

#[test]
fn display_flags_watch_and_views() {
    assert_eq!(display_cell_content(true, "=SUM(A1:A5)", "15"), "=SUM(A1:A5)");
    assert_eq!(display_cell_content(false, "=SUM(A1:A5)", "15"), "15");
    assert_eq!(display_cell_content(true, "", "42"), "42");

    assert_eq!(
        check_cell_flags(AuditCellKind::Error, "#DIV/0!", true, true, false),
        vec![AuditFlag::FormulaError]
    );
    assert_eq!(
        check_cell_flags(AuditCellKind::Text, "123.45", false, true, false),
        vec![AuditFlag::NumberStoredAsText]
    );
    assert!(check_cell_flags(AuditCellKind::Text, "   ", false, true, false).is_empty());
    assert_eq!(
        check_cell_flags(AuditCellKind::Error, "#REF!", true, false, true),
        vec![AuditFlag::FormulaError, AuditFlag::UnlockedFormula]
    );

    let mut ww = WatchWindow::new();
    ww.add("Sheet1!A1", "=1+2", "3");
    ww.add("Sheet1!B2", "=A1*2", "6");
    assert_eq!(ww.list().len(), 2);
    ww.update("Sheet1!A1", "=1+3", "4");
    assert_eq!(ww.get("Sheet1!A1").unwrap().value, "4");
    ww.remove("Sheet1!B2");
    assert_eq!(ww.list().len(), 1);

    assert_eq!(clamp_zoom(5), 10);
    assert_eq!(clamp_zoom(125), 125);
    assert_eq!(clamp_zoom(999), 400);

    let pane = FreezePane { rows: 2, cols: 1 };
    assert_eq!(pane.quadrant(1, 1), PaneQuadrant::TopLeft);
    assert_eq!(pane.quadrant(2, 3), PaneQuadrant::TopRight);
    assert_eq!(pane.quadrant(5, 1), PaneQuadrant::BottomLeft);
    assert_eq!(pane.quadrant(5, 3), PaneQuadrant::BottomRight);

    let view = CustomView::new("PrintPreview", 85, true, pane, false);
    assert_eq!(view.zoom, 85);
    assert!(view.show_formulas);
    assert!(!view.show_gridlines);
}

#[test]
fn status_bar_aggregates() {
    let items = vec![
        StatusItem::Number(10.0),
        StatusItem::Number(20.0),
        StatusItem::Text("hi".into()),
        StatusItem::Empty,
        StatusItem::Bool(true),
        StatusItem::Error("#N/A".into()),
    ];
    let agg = compute_status_aggregates(&items);
    assert_eq!(agg.count, 5);
    assert_eq!(agg.numerical_count, 2);
    assert_eq!(agg.sum, Some(30.0));
    assert_eq!(agg.average, Some(15.0));
    assert_eq!(agg.min, Some(10.0));
    assert_eq!(agg.max, Some(20.0));

    let empty = compute_status_aggregates(&[StatusItem::Text("x".into()), StatusItem::Empty]);
    assert_eq!(empty.count, 1);
    assert_eq!(empty.numerical_count, 0);
    assert_eq!(empty.sum, None);
    assert_eq!(empty.average, None);
}
