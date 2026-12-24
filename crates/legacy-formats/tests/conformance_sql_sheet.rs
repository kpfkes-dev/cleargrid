use engine_core::CellValue;
use legacy_formats::{execute_sql, is_parquet_magic, SqlError, SqlTable};

const SALES_CSV: &str = "\
region,product,qty,price
North,Widget,10,5.0
South,Gadget,4,12.5
North,Gadget,6,12.5
East,Widget,8,5.0
South,Widget,2,5.0
";

#[test]
fn sql_select_where_group_order_limit() {
    let tbl = SqlTable::from_csv("sales", SALES_CSV).unwrap();
    assert_eq!(tbl.row_count(), 5);

    // WHERE + LIKE + ORDER BY + LIMIT
    let res = execute_sql(
        &tbl,
        "SELECT region, product, qty FROM sales WHERE product LIKE 'Wid%' AND qty >= 5 ORDER BY qty DESC LIMIT 2",
    )
    .unwrap();
    assert_eq!(res.columns, vec!["region", "product", "qty"]);
    assert_eq!(res.row_count(), 2);
    assert_eq!(res.rows[0][0], CellValue::Text("North".into()));
    assert_eq!(res.rows[0][2], CellValue::Number(10.0));
    assert_eq!(res.rows[1][0], CellValue::Text("East".into()));

    // GROUP BY + SUM + COUNT + AVG + ORDER BY
    let grp = execute_sql(
        &tbl,
        "SELECT region, SUM(qty) AS total_qty, COUNT(*) AS orders FROM sales GROUP BY region ORDER BY total_qty DESC",
    )
    .unwrap();
    assert_eq!(grp.columns, vec!["region", "total_qty", "orders"]);
    assert_eq!(grp.row_count(), 3);
    assert_eq!(grp.rows[0], vec![CellValue::Text("North".into()), CellValue::Number(16.0), CellValue::Number(2.0)]);
    assert_eq!(grp.rows[1], vec![CellValue::Text("East".into()), CellValue::Number(8.0), CellValue::Number(1.0)]);
    assert_eq!(grp.rows[2], vec![CellValue::Text("South".into()), CellValue::Number(6.0), CellValue::Number(2.0)]);

    // Spill array includes header row
    match grp.to_cell_array() {
        CellValue::Array { rows, cols, .. } => {
            assert_eq!((rows, cols), (4, 3));
        }
        other => panic!("expected array, got {other:?}"),
    }
}

#[test]
fn sql_parquet_magic_and_error_handling() {
    assert!(is_parquet_magic(b"PAR1xxxx"));
    assert!(!is_parquet_magic(b"a,b,c"));
    assert_eq!(
        SqlTable::from_csv("p", "PAR1binary"),
        Err(SqlError::ParquetRequiresPlugin)
    );

    let tbl = SqlTable::from_csv("sales", SALES_CSV).unwrap();
    assert!(matches!(
        execute_sql(&tbl, "SELECT nope FROM sales"),
        Err(SqlError::UnknownColumn(_))
    ));
    assert!(matches!(
        execute_sql(&tbl, "SELECT * FROM missing"),
        Err(SqlError::UnknownTable(_))
    ));
}
