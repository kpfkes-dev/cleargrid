#![forbid(unsafe_code)]

use cleargrid_etl::{
    eval_m_query, AggFn, DataTable, EtlError, JoinKind, Predicate, QueryPlan, RowExpr,
};
use engine_core::CellValue;

#[test]
fn lazy_plan_filter_add_column_sort_take_and_explain() {
    let csv = "\
Region,Product,Qty,Price
East,Pen,10,2.5
West,Book,2,15
East,Book,5,15
North,Pen,20,2.5
";
    let plan = QueryPlan::from_csv(csv)
        .add_column(
            "Revenue",
            RowExpr::Mul(
                Box::new(RowExpr::Col("Qty".into())),
                Box::new(RowExpr::Col("Price".into())),
            ),
        )
        .filter(Predicate::Gt { col: "Revenue".into(), val: 25.0 })
        .sort_by("Revenue", true)
        .select_columns(vec!["Region".into(), "Product".into(), "Revenue".into()])
        .take(2);

    let explained = plan.plan_explain();
    assert_eq!(explained.len(), 6);
    assert!(explained[1].starts_with("AddColumn(Revenue)"));
    assert!(explained[3].contains("DESC"));

    let out = plan.collect().unwrap();
    assert_eq!(out.columns, vec!["Region", "Product", "Revenue"]);
    assert_eq!(out.rows.len(), 2);
    assert_eq!(out.rows[0], vec![CellValue::Text("East".into()), CellValue::Text("Book".into()), CellValue::Number(75.0)]);
    assert_eq!(out.rows[1], vec![CellValue::Text("North".into()), CellValue::Text("Pen".into()), CellValue::Number(50.0)]);

    let arr = out.to_cell_array();
    assert!(matches!(arr, CellValue::Array { rows: 3, cols: 3, .. }));
}

#[test]
fn group_by_join_distinct_and_missing_column_error() {
    let sales = DataTable::from_csv("Dept,Amount\nA,10\nB,20\nA,30\nA,30\n");
    let grouped = QueryPlan::from_table(sales)
        .distinct()
        .group_by("Dept", "Amount", AggFn::Sum, "Total")
        .collect()
        .unwrap();
    assert_eq!(grouped.rows.len(), 2);
    assert_eq!(grouped.rows[0], vec![CellValue::Text("A".into()), CellValue::Number(40.0)]);
    assert_eq!(grouped.rows[1], vec![CellValue::Text("B".into()), CellValue::Number(20.0)]);

    let meta = DataTable::from_csv("Dept,Lead\nA,Alice\n");
    let joined = QueryPlan::from_table(grouped)
        .join(meta, "Dept", "Dept", JoinKind::Left)
        .collect()
        .unwrap();
    assert_eq!(joined.columns, vec!["Dept", "Total", "Lead"]);
    assert_eq!(joined.rows[0][2], CellValue::Text("Alice".into()));
    assert_eq!(joined.rows[1][2], CellValue::Empty);

    let err = QueryPlan::from_csv("A\n1\n")
        .select_columns(vec!["NoSuchCol".into()])
        .collect();
    assert_eq!(err, Err(EtlError::ColumnNotFound("NoSuchCol".into())));
}

#[test]
fn power_query_m_let_in_pipeline() {
    let script = r#"
        let
            Source = Table.FromCsv("Region,Sales\nEast,120\nWest,50\nEast,80\nNorth,200"),
            Filtered = Table.SelectRows(Source, each [Sales] >= 80),
            Grouped = Table.Group(Filtered, {"Region"}, {{"TotalSales", each List.Sum([Sales])}}),
            Sorted = Table.Sort(Grouped, {"TotalSales", Order.Descending}),
            Top = Table.FirstN(Sorted, 2)
        in
            Top
    "#;
    let out = eval_m_query(script).expect("eval M query");
    assert_eq!(out.columns, vec!["Region", "TotalSales"]);
    assert_eq!(out.rows.len(), 2);
    assert_eq!(out.rows[0], vec![CellValue::Text("East".into()), CellValue::Number(200.0)]);
    assert_eq!(out.rows[1], vec![CellValue::Text("North".into()), CellValue::Number(200.0)]);
}
