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

    // Binary Parquet file: without feature `parquet` returns ParquetRequiresPlugin;
    // with feature `parquet` corrupt PAR1 bytes return an I/O parquet error (not UTF-8 panic).
    #[cfg(not(feature = "parquet"))]
    {
        assert_eq!(
            SqlTable::from_csv_file("p", &pq_path),
            Err(SqlError::ParquetRequiresPlugin)
        );
        assert_eq!(
            execute_sql_with_base_dir(&[], "SELECT * FROM 'data.parquet'", Some(&dir)),
            Err(SqlError::ParquetRequiresPlugin)
        );
    }
    #[cfg(feature = "parquet")]
    {
        assert!(matches!(
            SqlTable::from_csv_file("p", &pq_path),
            Err(SqlError::Io(_))
        ));
        assert!(matches!(
            execute_sql_with_base_dir(&[], "SELECT * FROM 'data.parquet'", Some(&dir)),
            Err(SqlError::Io(_))
        ));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "parquet")]
#[test]
fn sql_reads_real_parquet_codecs_types_and_joins() {
    use std::sync::Arc;

    use arrow_array::array::{
        Array, BooleanArray, Date32Array, Date64Array, DictionaryArray, Float32Array, Float64Array,
        Int16Array, Int32Array, Int64Array, Int8Array, LargeStringArray, NullArray, StringArray,
        TimestampMicrosecondArray, TimestampMillisecondArray, TimestampNanosecondArray,
        TimestampSecondArray, UInt16Array, UInt32Array, UInt64Array, UInt8Array,
    };
    use arrow_array::types::Int32Type;
    use arrow_array::RecordBatch;
    use parquet::arrow::ArrowWriter;
    use parquet::basic::Compression;
    use parquet::file::properties::WriterProperties;

    let dir = std::env::temp_dir().join(format!("cleargrid_pq_real_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let dict_cat: DictionaryArray<Int32Type> =
        ["alpha", "beta", "alpha", "beta"].into_iter().collect();

    let cols: Vec<(&str, Arc<dyn Array>)> = vec![
        ("region", Arc::new(StringArray::from(vec![Some("North"), Some("South"), Some("North"), None]))),
        ("note", Arc::new(LargeStringArray::from(vec![Some("ok"), None, Some("fast"), Some("late")]))),
        ("category", Arc::new(dict_cat)),
        ("active", Arc::new(BooleanArray::from(vec![Some(true), Some(false), Some(true), None]))),
        ("qty", Arc::new(Int32Array::from(vec![Some(10), Some(4), Some(6), Some(2)]))),
        ("i8_v", Arc::new(Int8Array::from(vec![Some(-1), Some(0), Some(2), None]))),
        ("i16_v", Arc::new(Int16Array::from(vec![Some(-300), Some(10), Some(20), Some(30)]))),
        ("i64_v", Arc::new(Int64Array::from(vec![Some(1_000_000), Some(2), Some(3), Some(4)]))),
        ("u8_v", Arc::new(UInt8Array::from(vec![Some(1), Some(2), Some(3), Some(4)]))),
        ("u16_v", Arc::new(UInt16Array::from(vec![Some(10), Some(20), Some(30), Some(40)]))),
        ("u32_v", Arc::new(UInt32Array::from(vec![Some(100), Some(200), Some(300), Some(400)]))),
        ("u64_v", Arc::new(UInt64Array::from(vec![Some(1000), Some(2000), Some(3000), Some(4000)]))),
        ("f32_v", Arc::new(Float32Array::from(vec![Some(1.5), Some(2.5), None, Some(4.0)]))),
        ("price", Arc::new(Float64Array::from(vec![Some(5.0), Some(12.5), Some(12.5), Some(5.0)]))),
        ("d32", Arc::new(Date32Array::from(vec![Some(19723), Some(19724), None, Some(19726)]))), // 2024-01-01..
        ("d64", Arc::new(Date64Array::from(vec![Some(1_704_067_200_000), None, Some(1_704_153_600_000), Some(1_704_240_000_000)]))),
        ("ts_s", Arc::new(TimestampSecondArray::from(vec![Some(1_704_067_205), None, Some(1_704_067_210), Some(1_704_067_215)]).with_timezone("UTC"))),
        ("ts_ms", Arc::new(TimestampMillisecondArray::from(vec![Some(1_704_067_205_250), None, Some(1_704_067_210_000), Some(1_704_067_215_500)]))),
        ("ts_us", Arc::new(TimestampMicrosecondArray::from(vec![Some(1_704_067_205_123_456), None, Some(1_704_067_210_000_000), Some(1_704_067_215_000_000)]))),
        ("ts_ns", Arc::new(TimestampNanosecondArray::from(vec![Some(1_704_067_205_000_000_001), None, Some(1_704_067_210_000_000_000), Some(1_704_067_215_000_000_000)]))),
        ("empty_col", Arc::new(NullArray::new(4))),
    ];
    let batch = RecordBatch::try_from_iter(cols).unwrap();

    let codecs = [
        ("uncompressed.parquet", Compression::UNCOMPRESSED),
        ("snappy.parquet", Compression::SNAPPY),
        ("zstd.parquet", Compression::ZSTD(Default::default())),
        ("gzip.parquet", Compression::GZIP(Default::default())),
    ];

    for (fname, codec) in codecs {
        let pq_path = dir.join(fname);
        let props = WriterProperties::builder()
            .set_compression(codec)
            .set_dictionary_enabled(true)
            .build();
        let file = std::fs::File::create(&pq_path).unwrap();
        let mut writer = ArrowWriter::try_new(file, batch.schema(), Some(props)).unwrap();
        writer.write(&batch).unwrap();
        writer.close().unwrap();

        // Direct read & type verification
        let tbl = SqlTable::from_parquet_file("sales", &pq_path).unwrap();
        assert_eq!(tbl.row_count(), 4, "codec {fname}");
        assert_eq!(tbl.rows()[0][0], CellValue::Text("North".into()));
        assert_eq!(tbl.rows()[3][0], CellValue::Empty); // null string
        assert_eq!(tbl.rows()[0][2], CellValue::Text("alpha".into())); // dictionary
        assert_eq!(tbl.rows()[0][3], CellValue::Bool(true));
        assert_eq!(tbl.rows()[1][3], CellValue::Bool(false));
        assert_eq!(tbl.rows()[3][3], CellValue::Empty); // null bool
        assert_eq!(tbl.rows()[0][4], CellValue::Number(10.0)); // int32
        assert_eq!(tbl.rows()[0][5], CellValue::Number(-1.0)); // int8
        assert_eq!(tbl.rows()[0][6], CellValue::Number(-300.0)); // int16
        assert_eq!(tbl.rows()[0][7], CellValue::Number(1_000_000.0)); // int64
        assert_eq!(tbl.rows()[0][8], CellValue::Number(1.0)); // uint8
        assert_eq!(tbl.rows()[0][9], CellValue::Number(10.0)); // uint16
        assert_eq!(tbl.rows()[0][10], CellValue::Number(100.0)); // uint32
        assert_eq!(tbl.rows()[0][11], CellValue::Number(1000.0)); // uint64
        assert_eq!(tbl.rows()[0][12], CellValue::Number(1.5)); // float32
        assert_eq!(tbl.rows()[2][12], CellValue::Empty); // null float32
        assert_eq!(tbl.rows()[0][13], CellValue::Number(5.0)); // float64
        assert_eq!(tbl.rows()[0][14], CellValue::Text("2024-01-01".into())); // date32
        assert_eq!(tbl.rows()[0][15], CellValue::Text("2024-01-01".into())); // date64
        assert_eq!(tbl.rows()[0][16], CellValue::Text("2024-01-01T00:00:05Z".into())); // ts_s UTC
        assert_eq!(tbl.rows()[0][17], CellValue::Text("2024-01-01T00:00:05.25".into())); // ts_ms
        assert_eq!(tbl.rows()[0][18], CellValue::Text("2024-01-01T00:00:05.123456".into())); // ts_us
        assert_eq!(tbl.rows()[0][19], CellValue::Text("2024-01-01T00:00:05.000000001".into())); // ts_ns
        assert_eq!(tbl.rows()[0][20], CellValue::Empty); // null array

        // SQL SELECT / WHERE / GROUP BY / ORDER BY
        let grp = execute_sql(
            &tbl,
            "SELECT region, SUM(qty) AS total_qty, COUNT(*) AS cnt FROM sales WHERE active = TRUE GROUP BY region ORDER BY total_qty DESC",
        )
        .unwrap();
        assert_eq!(grp.row_count(), 1, "codec {fname}");
        assert_eq!(
            grp.rows[0],
            vec![
                CellValue::Text("North".into()),
                CellValue::Number(16.0),
                CellValue::Number(2.0),
            ]
        );
    }

    // JOIN SNAPPY parquet with CSV via execute_sql_with_base_dir
    let regions_csv = dir.join("regions.csv");
    std::fs::write(&regions_csv, "region,manager\nNorth,Alice\nSouth,Bob\n").unwrap();
    let join_csv = execute_sql_with_base_dir(
        &[],
        "SELECT s.region, r.manager, SUM(s.qty) AS total_qty FROM 'snappy.parquet' AS s INNER JOIN 'regions.csv' AS r ON s.region = r.region GROUP BY s.region, r.manager ORDER BY total_qty DESC",
        Some(&dir),
    )
    .unwrap();
    assert_eq!(join_csv.row_count(), 2);
    assert_eq!(
        join_csv.rows[0],
        vec![CellValue::Text("North".into()), CellValue::Text("Alice".into()), CellValue::Number(16.0)]
    );
    assert_eq!(
        join_csv.rows[1],
        vec![CellValue::Text("South".into()), CellValue::Text("Bob".into()), CellValue::Number(4.0)]
    );

    // JOIN SNAPPY parquet with a workbook sheet via execute_sql_workbook
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sh = SheetModel::new("Managers");
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Text("region".into()), None);
    sh.set_cell(CellCoord::new(1, 2).unwrap(), CellValue::Text("lead".into()), None);
    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::Text("North".into()), None);
    sh.set_cell(CellCoord::new(2, 2).unwrap(), CellValue::Text("Alice".into()), None);
    pkg.sheets.push(sh);

    let join_sheet = execute_sql_workbook(
        &pkg,
        "SELECT s.region, m.lead, SUM(s.qty) AS total_qty FROM 'snappy.parquet' AS s INNER JOIN Managers AS m ON s.region = m.region GROUP BY s.region, m.lead ORDER BY total_qty DESC",
        Some(&dir),
    )
    .unwrap();
    assert_eq!(join_sheet.row_count(), 1);
    assert_eq!(
        join_sheet.rows[0],
        vec![CellValue::Text("North".into()), CellValue::Text("Alice".into()), CellValue::Number(16.0)]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::approx_constant)]
fn sql_csv_supports_multiline_quoted_fields_and_preserves_leading_zeros() {
    let csv = "\
code,note,qty,price,zero,neg_zero,frac
007,\"line1\nline2\",42,3.14,0,-0.0,0.5
0123,\"quoted \"\"a\"\"\nb\",7,0.25,00,-007,100
";
    // In-memory CSV parser
    let tbl = SqlTable::from_csv("items", csv).unwrap();
    assert_eq!(tbl.row_count(), 2);
    assert_eq!(
        tbl.rows()[0],
        vec![
            CellValue::Text("007".into()),
            CellValue::Text("line1\nline2".into()),
            CellValue::Number(42.0),
            CellValue::Number(3.14),
            CellValue::Number(0.0),
            CellValue::Number(0.0),
            CellValue::Number(0.5),
        ]
    );
    assert_eq!(
        tbl.rows()[1],
        vec![
            CellValue::Text("0123".into()),
            CellValue::Text("quoted \"a\"\nb".into()),
            CellValue::Number(7.0),
            CellValue::Number(0.25),
            CellValue::Text("00".into()),
            CellValue::Text("-007".into()),
            CellValue::Number(100.0),
        ]
    );

    // SQL query over the parsed table
    let res = execute_sql(
        &tbl,
        "SELECT code, note, qty, price FROM items WHERE code = '007'",
    )
    .unwrap();
    assert_eq!(res.row_count(), 1);
    assert_eq!(res.rows[0][0], CellValue::Text("007".into()));
    assert_eq!(res.rows[0][1], CellValue::Text("line1\nline2".into()));
    assert_eq!(res.rows[0][2], CellValue::Number(42.0));
    assert_eq!(res.rows[0][3], CellValue::Number(3.14));

    // Delimiter detection with semicolon + quoted newline
    let semi_csv = "code;note\n007;\"line1\nline2\"\n";
    assert_eq!(legacy_formats::detect_delimiter(semi_csv), ';');
    let semi_tbl = SqlTable::from_csv("semi", semi_csv).unwrap();
    assert_eq!(semi_tbl.row_count(), 1);
    assert_eq!(semi_tbl.rows()[0][0], CellValue::Text("007".into()));
    assert_eq!(semi_tbl.rows()[0][1], CellValue::Text("line1\nline2".into()));

    // Streaming file parser (from_csv_file)
    let dir = std::env::temp_dir().join(format!("cleargrid_sql_ml_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("multiline.csv");
    std::fs::write(&path, csv).unwrap();
    let file_tbl = SqlTable::from_csv_file("items_file", &path).unwrap();
    assert_eq!(file_tbl.row_count(), 2);
    assert_eq!(file_tbl.rows()[0], tbl.rows()[0]);
    assert_eq!(file_tbl.rows()[1], tbl.rows()[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sql_csv_file_supports_bare_cr_and_rejects_malformed_quotes() {
    let dir = std::env::temp_dir().join(format!("cleargrid_sql_cr_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Regression #8: bare-CR line endings must preserve every row.
    let cr_path = dir.join("bare_cr.csv");
    std::fs::write(&cr_path, "id,name\r1,Alice\r2,Bob\r3,Charlie\r").unwrap();
    let tbl = SqlTable::from_csv_file("cr_tbl", &cr_path).unwrap();
    assert_eq!(tbl.columns, vec!["id", "name"]);
    assert_eq!(tbl.row_count(), 3);
    assert_eq!(tbl.rows()[0], vec![CellValue::Number(1.0), CellValue::Text("Alice".into())]);
    assert_eq!(tbl.rows()[2], vec![CellValue::Number(3.0), CellValue::Text("Charlie".into())]);

    // Regression #7: malformed quotes return Syntax error in both string and file paths.
    assert!(matches!(
        SqlTable::from_csv("bad1", "a,b\n\"x\"junk,2\n"),
        Err(SqlError::Syntax(_))
    ));
    assert!(matches!(
        SqlTable::from_csv("bad2", "a,b\n\"unclosed,2"),
        Err(SqlError::Syntax(_))
    ));
    let bad_path = dir.join("bad_quote.csv");
    std::fs::write(&bad_path, "a,b\n\"x\"junk,2\n").unwrap();
    assert!(matches!(
        SqlTable::from_csv_file("bad_file", &bad_path),
        Err(SqlError::Syntax(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sql_quoted_column_with_parens_unicode_and_null_vs_empty_group() {
    // #22: Quoted column containing parentheses must not be treated as an aggregate.
    let prices = SqlTable::new(
        "prices",
        vec!["Группа".into(), "Цена (USD)".into()],
        vec![
            vec![CellValue::Text("Привет".into()), CellValue::Number(10.0)],
            vec![CellValue::Text("привет".into()), CellValue::Number(20.0)],
            vec![CellValue::Empty, CellValue::Number(1.0)],
            vec![CellValue::Text("".into()), CellValue::Number(2.0)],
        ],
    );
    let tags = SqlTable::new(
        "tags",
        vec!["ключ".into(), "метка".into()],
        vec![vec![CellValue::Text("ПРИВЕТ".into()), CellValue::Text("OK".into())]],
    );

    let r_col = execute_sql_with_base_dir(
        std::slice::from_ref(&prices),
        r#"SELECT "Цена (USD)" AS usd FROM prices WHERE "Группа" = 'привет' ORDER BY usd ASC"#,
        None,
    )
    .unwrap();
    assert_eq!(r_col.columns, vec!["usd"]);
    assert_eq!(r_col.row_count(), 2);
    assert_eq!(r_col.rows[0], vec![CellValue::Number(10.0)]);
    assert_eq!(r_col.rows[1], vec![CellValue::Number(20.0)]);

    let r_agg = execute_sql_with_base_dir(
        std::slice::from_ref(&prices),
        r#"SELECT SUM("Цена (USD)") AS total FROM prices WHERE "Группа" LIKE 'прив%'"#,
        None,
    )
    .unwrap();
    assert_eq!(r_agg.rows, vec![vec![CellValue::Number(30.0)]]);

    // #23: Unicode case-insensitive JOIN on Cyrillic strings.
    let r_join = execute_sql_with_base_dir(
        &[prices.clone(), tags],
        r#"SELECT p."Цена (USD)" AS usd, t."метка" FROM prices AS p INNER JOIN tags AS t ON p."Группа" = t."ключ" ORDER BY usd ASC"#,
        None,
    )
    .unwrap();
    assert_eq!(r_join.row_count(), 2);
    assert_eq!(r_join.rows[0][1], CellValue::Text("OK".into()));

    // #24: GROUP BY distinguishes NULL (Empty) from empty string "" (case-sensitive groups).
    let r_grp = execute_sql_with_base_dir(
        &[prices],
        r#"SELECT "Группа", SUM("Цена (USD)") AS s FROM prices GROUP BY "Группа" ORDER BY s ASC"#,
        None,
    )
    .unwrap();
    assert_eq!(r_grp.row_count(), 4);
    assert_eq!(r_grp.rows[0], vec![CellValue::Empty, CellValue::Number(1.0)]);
    assert_eq!(
        r_grp.rows[1],
        vec![CellValue::Text("".into()), CellValue::Number(2.0)]
    );
    assert_eq!(
        r_grp.rows[2],
        vec![CellValue::Text("Привет".into()), CellValue::Number(10.0)]
    );
    assert_eq!(
        r_grp.rows[3],
        vec![CellValue::Text("привет".into()), CellValue::Number(20.0)]
    );
}

#[test]
fn sql_join_corrupt_parquet_returns_parquet_error_not_csv() {
    // #29: A .parquet file missing PAR1 magic must fail as Parquet error, not CSV parse.
    let dir = std::env::temp_dir().join(format!(
        "cleargrid_corrupt_pq_join_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("broken.parquet"), b"col1,col2\n1,2\n").unwrap();

    let base = SqlTable::new(
        "base",
        vec!["col1".into()],
        vec![vec![CellValue::Number(1.0)]],
    );
    let err = execute_sql_with_base_dir(
        &[base],
        "SELECT * FROM base INNER JOIN 'broken.parquet' AS b ON base.col1 = b.col1",
        Some(&dir),
    )
    .unwrap_err();
    #[cfg(not(feature = "parquet"))]
    assert_eq!(err, SqlError::ParquetRequiresPlugin);
    #[cfg(feature = "parquet")]
    assert!(
        matches!(err, SqlError::Io(ref msg) if msg.to_ascii_lowercase().contains("parquet")),
        "expected parquet error, got: {err:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "parquet")]
#[test]
fn sql_parquet_preserves_i64_u64_precision_and_tz_offset() {
    use std::fs::File;
    use std::sync::Arc;
    use arrow_array::array::Array;
    use arrow_array::{Int64Array, RecordBatch, TimestampSecondArray, UInt64Array};
    use parquet::arrow::ArrowWriter;

    // #26: Values exceeding 2^53 stay exact as Text; non-UTC tz offset is kept.
    let dir = std::env::temp_dir().join(format!(
        "cleargrid_pq_i64_tz_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pq_path = dir.join("precision.parquet");

    let big_i64: i64 = (1_i64 << 53) + 12345;
    let neg_big_i64: i64 = -((1_i64 << 53) + 7);
    let big_u64: u64 = (1_u64 << 53) + 99999;

    let cols: Vec<(&str, Arc<dyn Array>)> = vec![
        ("i64_col", Arc::new(Int64Array::from(vec![42, big_i64, neg_big_i64]))),
        ("u64_col", Arc::new(UInt64Array::from(vec![7, big_u64, 0]))),
        (
            "ts_tz",
            Arc::new(
                TimestampSecondArray::from(vec![1_704_067_200, 1_704_067_201, 1_704_067_202])
                    .with_timezone("+02:00"),
            ),
        ),
    ];
    let batch = RecordBatch::try_from_iter(cols).unwrap();
    let file = File::create(&pq_path).unwrap();
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();

    let tbl = SqlTable::from_parquet_file("prec", &pq_path).unwrap();
    assert_eq!(tbl.rows()[0][0], CellValue::Number(42.0));
    assert_eq!(tbl.rows()[1][0], CellValue::Text(big_i64.to_string()));
    assert_eq!(tbl.rows()[2][0], CellValue::Text(neg_big_i64.to_string()));
    assert_eq!(tbl.rows()[0][1], CellValue::Number(7.0));
    assert_eq!(tbl.rows()[1][1], CellValue::Text(big_u64.to_string()));
    assert_eq!(
        tbl.rows()[0][2],
        CellValue::Text("2024-01-01T00:00:00+02:00".into())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sql_unquoted_cyrillic_and_emoji_do_not_panic() {
    let tbl = SqlTable::new(
        "данные",
        vec!["имя".into(), "статус🚀".into(), "сумма".into()],
        vec![
            vec![
                CellValue::Text("Привет".into()),
                CellValue::Text("🔥OK".into()),
                CellValue::Number(10.0),
            ],
            vec![
                CellValue::Text("Мир".into()),
                CellValue::Text("DONE".into()),
                CellValue::Number(25.0),
            ],
        ],
    );
    // Unquoted Cyrillic and emoji tokens must never panic on UTF-8 boundaries.
    let res = execute_sql(
        &tbl,
        "SELECT имя, статус🚀, сумма FROM данные WHERE статус🚀 = 🔥OK ORDER BY сумма DESC LIMIT 1",
    )
    .unwrap();
    assert_eq!(res.row_count(), 1);
    assert_eq!(res.rows[0][0], CellValue::Text("Привет".into()));
    assert_eq!(res.rows[0][2], CellValue::Number(10.0));

    // Malformed unquoted Cyrillic/emoji query returns an error, never panics.
    let _ = execute_sql(&tbl, "SELECT 🚀Привет🔥 FROM данные WHERE имя = мир");
}

#[test]
fn sql_blocks_unc_traversal_absolute_and_unscoped_external_files() {
    let dir = std::env::temp_dir().join(format!("cleargrid_sql_sec_{}", std::process::id()));
    let outside = std::env::temp_dir().join(format!("cleargrid_sql_out_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(dir.join("ok.csv"), "a\n1\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "secret\n").unwrap();
    let secret = outside.join("secret.csv");
    std::fs::write(&secret, "s\n42\n").unwrap();

    // Valid relative file inside base_dir works.
    let ok = execute_sql_with_base_dir(&[], "SELECT * FROM 'ok.csv'", Some(&dir)).unwrap();
    assert_eq!(ok.row_count(), 1);

    // No base_dir => external file access disabled.
    assert!(matches!(
        execute_sql_with_base_dir(&[], "SELECT * FROM 'ok.csv'", None),
        Err(SqlError::Io(_))
    ));

    // Absolute path blocked even when pointing to an existing file.
    let abs_q = format!("SELECT * FROM '{}'", secret.to_string_lossy());
    assert!(matches!(
        execute_sql_with_base_dir(&[], &abs_q, Some(&dir)),
        Err(SqlError::Io(_))
    ));

    // Parent traversal blocked.
    let trav = format!(
        "SELECT * FROM '../cleargrid_sql_out_{}/secret.csv'",
        std::process::id()
    );
    assert!(matches!(
        execute_sql_with_base_dir(&[], &trav, Some(&dir)),
        Err(SqlError::Io(_))
    ));

    // UNC & network paths blocked.
    for unc in [
        r"\\server\share\data.csv",
        r"\\?\UNC\server\share\data.csv",
        "//server/share/data.csv",
    ] {
        let q = format!("SELECT * FROM '{unc}'");
        assert!(
            matches!(execute_sql_with_base_dir(&[], &q, Some(&dir)), Err(SqlError::Io(_))),
            "expected UNC block for {unc}"
        );
    }

    // Non-tabular extension (plain name never hits FS; explicit relative path rejected by extension allowlist).
    assert!(matches!(
        execute_sql_with_base_dir(&[], "SELECT * FROM 'notes.txt'", Some(&dir)),
        Err(SqlError::UnknownTable(_))
    ));
    assert!(matches!(
        execute_sql_with_base_dir(&[], "SELECT * FROM './notes.txt'", Some(&dir)),
        Err(SqlError::Io(_))
    ));
    assert!(matches!(
        execute_sql_with_base_dir(&[], "SELECT * FROM 'ok.csv:ads'", Some(&dir)),
        Err(SqlError::UnknownTable(_))
    ));
    assert!(matches!(
        execute_sql_with_base_dir(&[], "SELECT * FROM './ok.csv:ads.csv'", Some(&dir)),
        Err(SqlError::Io(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn sql_from_sheet_handles_sparse_far_coordinates_without_oom() {
    use engine_core::{Col0, Row0};
    let mut sh = SheetModel::new("Sparse");
    sh.set_cell(
        CellCoord::from_zero_based(Row0::new(0).unwrap(), Col0::new(0).unwrap()).unwrap(),
        CellValue::Text("id".into()),
        None,
    );
    sh.set_cell(
        CellCoord::from_zero_based(Row0::new(1_048_575).unwrap(), Col0::new(16_383).unwrap())
            .unwrap(),
        CellValue::Number(99.0),
        None,
    );
    let tbl = SqlTable::from_sheet(&sh).unwrap();
    assert_eq!(tbl.columns.len(), 2);
    assert_eq!(tbl.columns[0], "id");
    assert_eq!(tbl.columns[1], "col_16384");
    assert_eq!(tbl.row_count(), 1);
    assert_eq!(tbl.rows()[0][1], CellValue::Number(99.0));
}

#[test]
fn sql_null_semantics_typed_keys_doubled_quotes_unicode_idents_and_join_limit() {
    // M-3: NULL != '' and NULL != 'x' in WHERE; Number(1) != Text("1") and Bool(true) != Text("TRUE");
    // doubled quote identifier `"a""b"`; Unicode case-insensitive table/column names (`Продажи` == `продажи`).
    let sales = SqlTable::new(
        "Продажи",
        vec!["код".into(), "флаг".into(), "a\"b".into()],
        vec![
            vec![CellValue::Empty, CellValue::Empty, CellValue::Text("null_row".into())],
            vec![CellValue::Text("".into()), CellValue::Text("TRUE".into()), CellValue::Text("empty_str".into())],
            vec![CellValue::Number(1.0), CellValue::Bool(true), CellValue::Text("num_bool".into())],
            vec![CellValue::Text("1".into()), CellValue::Text("true".into()), CellValue::Text("text_one".into())],
        ],
    );
    let lookup = SqlTable::new(
        "Справочник",
        vec!["код".into(), "метка".into()],
        vec![vec![CellValue::Number(1.0), CellValue::Text("ONLY_NUM".into())]],
    );

    let eq_empty = execute_sql(&sales, r#"SELECT "a""b" FROM продажи WHERE КОД = ''"#).unwrap();
    assert_eq!(eq_empty.rows, vec![vec![CellValue::Text("empty_str".into())]]);

    let ne_x = execute_sql(&sales, r#"SELECT "a""b" FROM продажи WHERE КОД != 'x'"#).unwrap();
    assert_eq!(ne_x.row_count(), 3, "NULL row must not match != 'x'");

    let join_typed = execute_sql_with_base_dir(
        &[sales.clone(), lookup],
        r#"SELECT s."a""b", l."метка" FROM продажи AS s INNER JOIN справочник AS l ON s.код = l.код"#,
        None,
    )
    .unwrap();
    assert_eq!(
        join_typed.rows,
        vec![vec![CellValue::Text("num_bool".into()), CellValue::Text("ONLY_NUM".into())]]
    );

    let grp_typed = execute_sql(&sales, r#"SELECT код, COUNT(*) AS cnt FROM продажи GROUP BY код"#).unwrap();
    assert_eq!(grp_typed.row_count(), 4, "NULL, '', Number(1), Text('1') must be 4 distinct groups");

    let grp_bool = execute_sql(&sales, r#"SELECT флаг, COUNT(*) AS cnt FROM продажи GROUP BY флаг"#).unwrap();
    assert_eq!(grp_bool.row_count(), 4, "NULL, 'TRUE', Bool(true), 'true' must be 4 distinct groups");

    // M-4: Cartesian join blowup hits MAX_SQL_JOIN_ROWS cleanly without OOM.
    let big_rows: Vec<Vec<CellValue>> = (0..600).map(|_| vec![CellValue::Number(1.0)]).collect();
    let t1 = SqlTable::new("t1", vec!["k".into()], big_rows.clone());
    let t2 = SqlTable::new("t2", vec!["k".into()], big_rows);
    let err = execute_sql_with_base_dir(
        &[t1, t2],
        "SELECT * FROM t1 INNER JOIN t2 ON t1.k = t2.k",
        None,
    )
    .unwrap_err();
    assert!(matches!(err, SqlError::Syntax(ref m) if m.contains("row limit")), "got: {err:?}");
}

#[cfg(windows)]
#[test]
fn sql_blocks_symlink_to_unc_path() {
    let dir = std::env::temp_dir().join(format!("cleargrid_sql_unc_sym_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let link = dir.join("evil.csv");
    if std::os::windows::fs::symlink_file(r"\\127.0.0.1\share\evil.csv", &link).is_ok() {
        let err = execute_sql_with_base_dir(&[], "SELECT * FROM 'evil.csv'", Some(&dir)).unwrap_err();
        assert!(matches!(err, SqlError::Io(ref m) if m.to_lowercase().contains("unc")), "got: {err:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
