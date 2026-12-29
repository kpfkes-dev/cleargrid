use engine_core::{CellCoord, CellValue, DateSystem};
use legacy_formats::{
    execute_sql, execute_sql_with_base_dir, execute_sql_with_tables, execute_sql_workbook,
    is_parquet_magic, SqlError, SqlTable,
};
use xlsx_io::{PackageKind, SheetModel, WorkbookPackage};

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

#[test]
fn sql_inner_and_left_join_with_aliases_and_aggregates() {
    let sales = SqlTable::from_csv(
        "Sales",
        "region,product,qty\nNorth,Widget,10\nSouth,Gadget,4\nWest,Widget,7\nNorth,Gadget,5\n",
    )
    .unwrap();
    let regions = SqlTable::from_csv(
        "Regions",
        "region,manager\nNorth,Alice\nSouth,Bob\n",
    )
    .unwrap();

    // INNER JOIN drops unmatched West row
    let inner = execute_sql_with_tables(
        &[sales.clone(), regions.clone()],
        "SELECT s.region, r.manager, SUM(s.qty) AS total_qty, AVG(s.qty) AS avg_qty, MIN(s.qty) AS min_q, MAX(s.qty) AS max_q, COUNT(*) AS cnt FROM Sales AS s INNER JOIN Regions AS r ON s.region = r.region GROUP BY s.region, r.manager ORDER BY total_qty DESC LIMIT 2",
    )
    .unwrap();
    assert_eq!(
        inner.columns,
        vec!["region", "manager", "total_qty", "avg_qty", "min_q", "max_q", "cnt"]
    );
    assert_eq!(inner.row_count(), 2);
    assert_eq!(
        inner.rows[0],
        vec![
            CellValue::Text("North".into()),
            CellValue::Text("Alice".into()),
            CellValue::Number(15.0),
            CellValue::Number(7.5),
            CellValue::Number(5.0),
            CellValue::Number(10.0),
            CellValue::Number(2.0),
        ]
    );
    assert_eq!(inner.rows[1][0], CellValue::Text("South".into()));
    assert_eq!(inner.rows[1][1], CellValue::Text("Bob".into()));

    // LEFT JOIN keeps unmatched West row with Empty manager
    let left = execute_sql_with_tables(
        &[sales.clone(), regions.clone()],
        "SELECT s.region, r.manager, s.qty FROM Sales AS s LEFT JOIN Regions AS r ON s.region = r.region WHERE s.region = 'West' OR s.region = 'South' ORDER BY s.region ASC",
    )
    .unwrap();
    assert_eq!(left.row_count(), 2);
    assert_eq!(
        left.rows[0],
        vec![CellValue::Text("South".into()), CellValue::Text("Bob".into()), CellValue::Number(4.0)]
    );
    assert_eq!(
        left.rows[1],
        vec![CellValue::Text("West".into()), CellValue::Empty, CellValue::Number(7.0)]
    );

    // Ambiguous unqualified column across joined tables
    assert!(matches!(
        execute_sql_with_tables(
            &[sales, regions],
            "SELECT region FROM Sales INNER JOIN Regions ON Sales.region = Regions.region"
        ),
        Err(SqlError::AmbiguousColumn(_))
    ));

    // Formatters
    let tsv = left.to_tsv();
    assert!(tsv.starts_with("region\tmanager\tqty\nSouth\tBob\t4\nWest\t\t7"));
    let json = left.to_json();
    assert!(json.contains("\"columns\":[\"region\",\"manager\",\"qty\"]"));
    assert!(json.contains("[\"West\",null,7]"));
    let md = left.to_markdown();
    assert!(md.contains("| region | manager | qty |"));
    assert!(md.contains("| West |  | 7 |"));
}

#[test]
fn sql_workbook_and_external_csv_tsv_and_binary_parquet_probe() {
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sh_sales = SheetModel::new("Sales");
    sh_sales.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Text("region".into()), None);
    sh_sales.set_cell(CellCoord::new(1, 2).unwrap(), CellValue::Text("amount".into()), None);
    sh_sales.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::Text("North".into()), None);
    sh_sales.set_cell(CellCoord::new(2, 2).unwrap(), CellValue::Number(120.0), None);
    sh_sales.set_cell(CellCoord::new(3, 1).unwrap(), CellValue::Text("East".into()), None);
    sh_sales.set_cell(CellCoord::new(3, 2).unwrap(), CellValue::Number(80.0), None);
    pkg.sheets.push(sh_sales);

    let dir = std::env::temp_dir().join(format!("cleargrid_sql_ext_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tsv_path = dir.join("targets.tsv");
    std::fs::write(&tsv_path, "region\ttarget\nNorth\t100\nEast\t90\n").unwrap();
    let pq_path = dir.join("data.parquet");
    // Real binary PAR1 magic with invalid UTF-8 bytes
    std::fs::write(&pq_path, b"PAR1\x00\xff\xfe\x80").unwrap();

    // Workbook sheet joined with external TSV relative to base_dir
    let res = execute_sql_workbook(
        &pkg,
        "SELECT s.region, s.amount, t.target FROM Sales AS s INNER JOIN 'targets.tsv' AS t ON s.region = t.region WHERE s.amount >= 80 ORDER BY s.amount DESC",
        Some(&dir),
    )
    .unwrap();
    assert_eq!(res.row_count(), 2);
    assert_eq!(res.rows[0], vec![CellValue::Text("North".into()), CellValue::Number(120.0), CellValue::Number(100.0)]);
    assert_eq!(res.rows[1], vec![CellValue::Text("East".into()), CellValue::Number(80.0), CellValue::Number(90.0)]);

    // Binary Parquet file returns ParquetRequiresPlugin instead of UTF-8 error
    assert_eq!(
        SqlTable::from_csv_file("p", &pq_path),
        Err(SqlError::ParquetRequiresPlugin)
    );
    assert_eq!(
        execute_sql_with_base_dir(&[], "SELECT * FROM 'data.parquet'", Some(&dir)),
        Err(SqlError::ParquetRequiresPlugin)
    );

    let _ = std::fs::remove_dir_all(&dir);
}
