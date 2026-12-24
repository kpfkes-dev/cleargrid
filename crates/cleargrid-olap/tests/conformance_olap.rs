#![forbid(unsafe_code)]

use cleargrid_olap::{
    cube_member, cube_ranked_member, cube_set_count, cube_value, eval_dax, ColumnarTable,
    OlapModel, Relationship,
};
use engine_core::{CellError, CellValue};

fn build_star_model() -> OlapModel {
    let sales = ColumnarTable::from_csv(
        "Sales",
        "StoreId,Amount\n1,100\n1,200\n2,150\n3,50\n3,\n",
    );
    let stores = ColumnarTable::from_csv(
        "Stores",
        "StoreId,Region\n1,East\n2,West\n3,East\n",
    );
    let mut model = OlapModel::new();
    model.add_table(sales);
    model.add_table(stores);
    model.add_relationship(Relationship {
        from_table: "Sales".into(),
        from_col: "StoreId".into(),
        to_table: "Stores".into(),
        to_col: "StoreId".into(),
    });
    model.add_measure("TotalSales", "SUM(Sales[Amount])");
    model.add_measure("AvgSale", "AVERAGE(Sales[Amount])");
    model
}

#[test]
fn columnar_validity_bitmap_and_schema_json() {
    let model = build_star_model();
    let sales = model.table("Sales").unwrap();
    let schema = sales.schema_json();
    assert!(schema.contains("\"table\":\"Sales\""));
    assert!(schema.contains("\"type\":\"float64\""));
    assert_eq!(sales.row_count, 5);
    assert!(!sales.col("Amount").unwrap().is_valid(4));
}

#[test]
fn dax_aggregations_calculate_and_star_schema_propagation() {
    let model = build_star_model();
    assert_eq!(eval_dax(&model, "[TotalSales]", &[]).unwrap(), CellValue::Number(500.0));
    assert_eq!(eval_dax(&model, "COUNT(Sales[Amount])", &[]).unwrap(), CellValue::Number(4.0));
    assert_eq!(eval_dax(&model, "AVERAGE(Sales[Amount])", &[]).unwrap(), CellValue::Number(125.0));
    assert_eq!(eval_dax(&model, "MIN(Sales[Amount])", &[]).unwrap(), CellValue::Number(50.0));
    assert_eq!(eval_dax(&model, "MAX(Sales[Amount])", &[]).unwrap(), CellValue::Number(200.0));
    assert_eq!(eval_dax(&model, "DISTINCTCOUNT(Sales[StoreId])", &[]).unwrap(), CellValue::Number(3.0));

    // Dimension filter propagates Stores[Region]="East" -> StoreId in {1, 3} -> 100+200+50 = 350
    let east = eval_dax(&model, "CALCULATE([TotalSales], Stores[Region] = \"East\")", &[]).unwrap();
    assert_eq!(east, CellValue::Number(350.0));

    // Combined dimension + fact filter
    let big_east = eval_dax(
        &model,
        "CALCULATE([TotalSales], Stores[Region] = \"East\", Sales[Amount] >= 100)",
        &[],
    )
    .unwrap();
    assert_eq!(big_east, CellValue::Number(300.0));
}

#[test]
fn excel_cube_functions() {
    let model = build_star_model();
    assert_eq!(
        cube_value(&model, &["[Measures].[TotalSales]", "[Stores].[Region].[East]"]),
        CellValue::Number(350.0)
    );
    assert_eq!(
        cube_member(&model, "[Stores].[Region].[West]", None),
        CellValue::Text("West".into())
    );
    assert_eq!(
        cube_member(&model, "[Stores].[Region].[Mars]", None),
        CellValue::Error(CellError::Na)
    );
    assert_eq!(
        cube_set_count(&model, "[Stores].[Region].Members"),
        CellValue::Number(2.0)
    );
    assert_eq!(
        cube_ranked_member(&model, "[Stores].[Region].Members", 1, None),
        CellValue::Text("East".into())
    );
    assert_eq!(
        cube_ranked_member(&model, "[Stores].[Region].Members", 2, None),
        CellValue::Text("West".into())
    );
}
