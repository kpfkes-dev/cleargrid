use tables_charts::{
    chart_axis_bounds, eval_cond_rules, filter_rows, pivot_aggregate, sparkline_normalize,
    validate_cell, CondPredicate, CondRule, FilterPredicate, PivotAgg, Slicer, TableDef,
    ValidationRule,
};

#[test]
fn tables_filters_and_validation() {
    let tbl = TableDef::new("Sales", 1, 10, vec!["ID", "Name", "Price"]);
    assert_eq!(tbl.column_index("price"), Some(2));
    assert_eq!(tbl.column_index("Tax"), None);
    assert_eq!(tbl.data_row_count(), 9);

    let vals = ["5", "10", "15", "20", "3"];
    assert_eq!(filter_rows(&vals, &FilterPredicate::NumGt(10.0)), vec![2, 3]);
    assert_eq!(filter_rows(&vals, &FilterPredicate::NumGe(10.0)), vec![1, 2, 3]);
    assert_eq!(filter_rows(&vals, &FilterPredicate::NumLt(10.0)), vec![0, 4]);

    let fruits = ["Apple", "Banana", "Grape", "Pear"];
    assert_eq!(
        filter_rows(&fruits, &FilterPredicate::TextContains("ap".into())),
        vec![0, 2]
    );
    let colors = ["red", "green", "blue", "yellow"];
    assert_eq!(
        filter_rows(&colors, &FilterPredicate::InList(vec!["red".into(), "blue".into()])),
        vec![0, 2]
    );

    assert!(validate_cell(&ValidationRule::WholeNumber { min: 1, max: 10 }, "5"));
    assert!(!validate_cell(&ValidationRule::WholeNumber { min: 1, max: 10 }, "5.5"));
    assert!(!validate_cell(&ValidationRule::WholeNumber { min: 1, max: 10 }, "11"));
    assert!(validate_cell(&ValidationRule::Decimal { min: 0.0, max: 1.0 }, "0.75"));
    assert!(!validate_cell(&ValidationRule::Decimal { min: 0.0, max: 1.0 }, "-0.1"));
    assert!(validate_cell(
        &ValidationRule::List(vec!["Yes".into(), "No".into()]),
        "No"
    ));
    assert!(!validate_cell(
        &ValidationRule::List(vec!["Yes".into(), "No".into()]),
        "Nope"
    ));
    assert!(validate_cell(&ValidationRule::TextLength { min: 2, max: 5 }, "abc"));
    assert!(!validate_cell(&ValidationRule::TextLength { min: 2, max: 5 }, "abcdef"));
}

#[test]
fn conditional_formatting_priority_and_stop_if_true() {
    let rules_stop = vec![
        CondRule { priority: 2, stop_if_true: false, dxf_id: 20, pred: CondPredicate::GreaterThan(20.0) },
        CondRule { priority: 1, stop_if_true: true, dxf_id: 10, pred: CondPredicate::GreaterThan(50.0) },
    ];
    assert_eq!(eval_cond_rules(&rules_stop, "100"), vec![10]);
    assert_eq!(eval_cond_rules(&rules_stop, "30"), vec![20]);
    assert!(eval_cond_rules(&rules_stop, "5").is_empty());

    let rules_fall = vec![
        CondRule { priority: 1, stop_if_true: false, dxf_id: 10, pred: CondPredicate::GreaterThan(50.0) },
        CondRule { priority: 2, stop_if_true: false, dxf_id: 20, pred: CondPredicate::GreaterThan(20.0) },
    ];
    assert_eq!(eval_cond_rules(&rules_fall, "100"), vec![10, 20]);
}

#[test]
fn pivot_slicer_sparkline_and_chart_axis() {
    let rows = vec![("A", 10.0), ("B", 5.0), ("A", 20.0), ("B", 15.0)];
    assert_eq!(pivot_aggregate(&rows, PivotAgg::Sum), vec![("A".into(), 30.0), ("B".into(), 20.0)]);
    assert_eq!(pivot_aggregate(&rows, PivotAgg::Count), vec![("A".into(), 2.0), ("B".into(), 2.0)]);
    assert_eq!(pivot_aggregate(&rows, PivotAgg::Average), vec![("A".into(), 15.0), ("B".into(), 10.0)]);
    assert_eq!(pivot_aggregate(&rows, PivotAgg::Min), vec![("A".into(), 10.0), ("B".into(), 5.0)]);
    assert_eq!(pivot_aggregate(&rows, PivotAgg::Max), vec![("A".into(), 20.0), ("B".into(), 15.0)]);

    let mut slc = Slicer::new();
    assert!(slc.matches("North"));
    slc.select("North");
    slc.select("South");
    assert!(slc.matches("North"));
    assert!(!slc.matches("West"));

    assert_eq!(sparkline_normalize(&[10.0, 20.0, 30.0]), vec![0.0, 0.5, 1.0]);
    assert_eq!(sparkline_normalize(&[5.0, 5.0, 5.0]), vec![0.5, 0.5, 0.5]);

    assert_eq!(chart_axis_bounds(&[2.0, 10.0, 4.0]), Some((2.0, 10.0)));
    assert_eq!(chart_axis_bounds(&[7.0, 7.0]), Some((6.0, 8.0)));
    assert_eq!(chart_axis_bounds(&[]), None);
}
