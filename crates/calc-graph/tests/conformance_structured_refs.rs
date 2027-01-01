#![forbid(unsafe_code)]

use calc_graph::{CalcConfig, CalcEngine, CellKey, FunctionHandler};
use engine_core::{CellCoord, CellError, CellRange1, CellValue, Col1, Row1, TableDef};

struct MiniFn;

impl FunctionHandler for MiniFn {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        match name {
            "SUM" => {
                let mut total = 0.0;
                for arg in args {
                    match arg {
                        CellValue::Number(n) => total += n,
                        CellValue::Array { values, .. } => {
                            for v in values {
                                if let CellValue::Number(n) = v {
                                    total += n;
                                } else if let CellValue::Error(e) = v {
                                    return Some(CellValue::Error(*e));
                                }
                            }
                        }
                        CellValue::Error(e) => return Some(CellValue::Error(*e)),
                        _ => {}
                    }
                }
                Some(CellValue::number(total))
            }
            "COUNTA" => {
                let mut cnt = 0.0;
                for arg in args {
                    match arg {
                        CellValue::Array { values, .. } => {
                            cnt += values.iter().filter(|v| !v.is_empty()).count() as f64;
                        }
                        CellValue::Empty => {}
                        _ => cnt += 1.0,
                    }
                }
                Some(CellValue::number(cnt))
            }
            _ => None,
        }
    }
}

fn coord(r: u32, c: u32) -> CellCoord {
    CellCoord::new(r, c).unwrap()
}

#[test]
fn structured_table_refs_resolve_columns_sections_and_this_row() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s0 = engine.add_sheet("Merged").unwrap();
    let s1 = engine.add_sheet("Summary").unwrap();

    // Table1 at A1:C5 with 1 header row and 1 totals row:
    // row 1: headers ("Item", "Qty", "Amount")
    // rows 2..=4: data (10.5, 50.0, 97.0 => sum = 157.5)
    // row 5: totals ("Total", 6, 157.5)
    engine.set_value(CellKey::new(s0, coord(1, 1)), CellValue::Text("Item".into()));
    engine.set_value(CellKey::new(s0, coord(1, 2)), CellValue::Text("Qty".into()));
    engine.set_value(CellKey::new(s0, coord(1, 3)), CellValue::Text("Amount".into()));

    engine.set_value(CellKey::new(s0, coord(2, 1)), CellValue::Text("A".into()));
    engine.set_value(CellKey::new(s0, coord(2, 2)), CellValue::number(1.0));
    engine.set_value(CellKey::new(s0, coord(2, 3)), CellValue::number(10.5));

    engine.set_value(CellKey::new(s0, coord(3, 1)), CellValue::Text("B".into()));
    engine.set_value(CellKey::new(s0, coord(3, 2)), CellValue::number(2.0));
    engine.set_value(CellKey::new(s0, coord(3, 3)), CellValue::number(50.0));

    engine.set_value(CellKey::new(s0, coord(4, 1)), CellValue::Text("C".into()));
    engine.set_value(CellKey::new(s0, coord(4, 2)), CellValue::number(3.0));
    engine.set_value(CellKey::new(s0, coord(4, 3)), CellValue::number(97.0));

    engine.set_value(CellKey::new(s0, coord(5, 1)), CellValue::Text("Total".into()));
    engine.set_value(CellKey::new(s0, coord(5, 2)), CellValue::number(6.0));
    engine.set_formula(CellKey::new(s0, coord(5, 3)), "=SUM(Table1[Amount])").unwrap();

    engine.register_table(TableDef {
        name: "Table1".into(),
        sheet: s0,
        range: CellRange1::new(
            Row1::new(1).unwrap(),
            Col1::new(1).unwrap(),
            Row1::new(5).unwrap(),
            Col1::new(3).unwrap(),
        ),
        columns: vec!["Item".into(), "Qty".into(), "Amount".into()],
        header_row_count: 1,
        totals_row_count: 1,
    });

    // Cross-sheet Table[Column], [#Data], [#Totals], [#Headers], [#All], column range
    let f_col = CellKey::new(s1, coord(1, 1));
    let f_data = CellKey::new(s1, coord(2, 1));
    let f_totals = CellKey::new(s1, coord(3, 1));
    let f_headers = CellKey::new(s1, coord(4, 1));
    let f_all = CellKey::new(s1, coord(5, 1));
    let f_col_span = CellKey::new(s1, coord(6, 1));
    let f_missing_tbl = CellKey::new(s1, coord(7, 1));
    let f_missing_col = CellKey::new(s1, coord(8, 1));
    let f_row_fn = CellKey::new(s1, coord(9, 1));
    let f_col_fn = CellKey::new(s1, coord(9, 2));
    let f_isref = CellKey::new(s1, coord(9, 3));

    // [@Column] inside data row 3 (col 4 = outside table, same sheet & data row)
    let f_this_row = CellKey::new(s0, coord(3, 4));
    let f_this_row_bare = CellKey::new(s0, coord(3, 3)); // test implicit table via separate cell

    engine.set_formula(f_col, "=SUM(Table1[Amount])").unwrap();
    engine.set_formula(f_data, "=SUM(Table1[[#Data],[Amount]])").unwrap();
    engine.set_formula(f_totals, "=Table1[[#Totals],[Amount]]").unwrap();
    engine.set_formula(f_headers, "=Table1[[#Headers],[Amount]]").unwrap();
    engine.set_formula(f_all, "=COUNTA(Table1[[#All],[Amount]])").unwrap();
    engine.set_formula(f_col_span, "=SUM(Table1[[#Data],[Qty]:[Amount]])").unwrap();
    engine.set_formula(f_missing_tbl, "=SUM(Nope[Amount])").unwrap();
    engine.set_formula(f_missing_col, "=SUM(Table1[Nope])").unwrap();
    engine.set_formula(f_row_fn, "=ROW(Table1[Amount])").unwrap();
    engine.set_formula(f_col_fn, "=COLUMN(Table1[Amount])").unwrap();
    engine.set_formula(f_isref, "=ISREF(Table1[Amount])").unwrap();
    engine.set_formula(f_this_row, "=Table1[@Amount]*2").unwrap();
    let _ = f_this_row_bare;

    engine.recalculate_with_handler(&MiniFn);

    assert_eq!(engine.get_value(CellKey::new(s0, coord(5, 3))), CellValue::number(157.5));
    assert_eq!(engine.get_value(f_col), CellValue::number(157.5));
    assert_eq!(engine.get_value(f_data), CellValue::number(157.5));
    assert_eq!(engine.get_value(f_totals), CellValue::number(157.5));
    assert_eq!(engine.get_value(f_headers), CellValue::Text("Amount".into()));
    assert_eq!(engine.get_value(f_all), CellValue::number(5.0));
    assert_eq!(engine.get_value(f_col_span), CellValue::number(163.5));
    assert_eq!(engine.get_value(f_missing_tbl), CellValue::Error(CellError::Ref));
    assert_eq!(engine.get_value(f_missing_col), CellValue::Error(CellError::Ref));
    assert_eq!(engine.get_value(f_row_fn), CellValue::number(2.0));
    assert_eq!(engine.get_value(CellKey::new(s1, coord(10, 1))), CellValue::number(3.0));
    assert_eq!(engine.get_value(CellKey::new(s1, coord(11, 1))), CellValue::number(4.0));
    assert_eq!(engine.get_value(f_col_fn), CellValue::number(3.0));
    assert_eq!(engine.get_value(f_isref), CellValue::Bool(true));
    assert_eq!(engine.get_value(f_this_row), CellValue::number(100.0));

    // Mutating a data cell marks structured-ref dependents dirty and recomputes.
    engine.set_value(CellKey::new(s0, coord(2, 3)), CellValue::number(20.5));
    engine.recalculate_with_handler(&MiniFn);
    assert_eq!(engine.get_value(f_col), CellValue::number(167.5));
    assert_eq!(engine.get_value(f_totals), CellValue::number(167.5));
}

#[test]
fn bare_this_row_ref_resolves_to_enclosing_table() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s0 = engine.add_sheet("Calc").unwrap();
    engine.set_value(CellKey::new(s0, coord(1, 1)), CellValue::Text("Price".into()));
    engine.set_value(CellKey::new(s0, coord(1, 2)), CellValue::Text("Qty".into()));
    engine.set_value(CellKey::new(s0, coord(1, 3)), CellValue::Text("Total".into()));
    engine.set_value(CellKey::new(s0, coord(2, 1)), CellValue::number(12.5));
    engine.set_value(CellKey::new(s0, coord(2, 2)), CellValue::number(4.0));
    engine.register_table(TableDef {
        name: "Orders".into(),
        sheet: s0,
        range: CellRange1::new(
            Row1::new(1).unwrap(),
            Col1::new(1).unwrap(),
            Row1::new(2).unwrap(),
            Col1::new(3).unwrap(),
        ),
        columns: vec!["Price".into(), "Qty".into(), "Total".into()],
        header_row_count: 1,
        totals_row_count: 0,
    });
    let total_cell = CellKey::new(s0, coord(2, 3));
    engine.set_formula(total_cell, "=[@Price]*[@Qty]").unwrap();
    engine.recalculate_with_handler(&MiniFn);
    assert_eq!(engine.get_value(total_cell), CellValue::number(50.0));
}
