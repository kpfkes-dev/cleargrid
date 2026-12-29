#![forbid(unsafe_code)]

use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellError, CellRange1, CellValue};
use functions_core::CoreFunctions;

fn coord(a1: &str) -> CellCoord {
    engine_core::parse_a1_ref(a1).unwrap().coord
}

fn range(a1_range: &str) -> CellRange1 {
    let (l, r) = a1_range.split_once(':').unwrap();
    CellRange1::new(coord(l).row, coord(l).col, coord(r).row, coord(r).col).normalized()
}

#[test]
fn cse_array_formula_does_not_self_block_with_spill() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Sheet1".to_owned()).unwrap();
    // Seed occupied cached values inside target H2:J4 (simulating legacy XML)
    for r in 2..=4 {
        for c in 8..=10 {
            engine.set_value(CellKey::new(s, CellCoord::new(r, c).unwrap()), CellValue::number(99.0));
        }
    }
    engine.set_value(CellKey::new(s, coord("B2")), CellValue::number(2.0));
    engine.set_value(CellKey::new(s, coord("E2")), CellValue::number(3.0));
    engine
        .set_array_formula(CellKey::new(s, coord("H2")), "B2:D4+E2:G4", range("H2:J4"))
        .unwrap();
    engine.recalculate_with_handler(&CoreFunctions);

    assert_eq!(engine.get_value(CellKey::new(s, coord("H2"))), CellValue::number(5.0));
    assert_eq!(engine.get_value(CellKey::new(s, coord("I2"))), CellValue::number(0.0));
    assert_eq!(engine.get_value(CellKey::new(s, coord("J4"))), CellValue::number(0.0));
}

#[test]
fn subtotal_9_excludes_autofilter_hidden_but_keeps_manual_hidden() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Sheet1".to_owned()).unwrap();
    engine.set_value(CellKey::new(s, coord("A2")), CellValue::number(10.0));
    engine.set_value(CellKey::new(s, coord("A3")), CellValue::number(20.0));
    engine.set_value(CellKey::new(s, coord("A4")), CellValue::number(30.0));

    engine.set_row_filter_hidden(s, 2, true); // AutoFilter hidden (10)
    engine.set_row_hidden(s, 3, true);        // Manually hidden (20)

    engine.set_formula(CellKey::new(s, coord("B1")), "SUBTOTAL(9,A2:A4)").unwrap();
    engine.set_formula(CellKey::new(s, coord("B2")), "SUBTOTAL(109,A2:A4)").unwrap();
    engine.recalculate_with_handler(&CoreFunctions);

    // SUBTOTAL(9) skips filter-hidden row 2 (10) -> 20 + 30 = 50
    assert_eq!(engine.get_value(CellKey::new(s, coord("B1"))), CellValue::number(50.0));
    // SUBTOTAL(109) skips both filter-hidden row 2 and manual-hidden row 3 -> 30
    assert_eq!(engine.get_value(CellKey::new(s, coord("B2"))), CellValue::number(30.0));
}

#[test]
fn aggregate_ignores_nested_subtotal_and_errors_in_graph() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Sheet2".to_owned()).unwrap();
    engine.set_value(CellKey::new(s, coord("E1")), CellValue::number(10.0));
    engine.set_value(CellKey::new(s, coord("E2")), CellValue::number(20.0));
    engine.set_formula(CellKey::new(s, coord("E3")), "1/0").unwrap();
    engine.set_value(CellKey::new(s, coord("E4")), CellValue::number(30.0));
    engine.set_formula(CellKey::new(s, coord("E5")), "SUBTOTAL(4,E1:E2)").unwrap();

    // options=2: ignore errors AND nested SUBTOTAL/AGGREGATE -> avg(10, 20, 30) = 20
    engine.set_formula(CellKey::new(s, coord("F1")), "AGGREGATE(1,2,E1:E5)").unwrap();
    // options=3: ignore hidden, errors, nested -> hide row 2 (20) -> avg(10, 30) = 20
    engine.set_row_hidden(s, 2, true);
    engine.set_formula(CellKey::new(s, coord("F2")), "AGGREGATE(1,3,E1:E5)").unwrap();
    engine.recalculate_with_handler(&CoreFunctions);

    assert_eq!(engine.get_value(CellKey::new(s, coord("F1"))), CellValue::number(20.0));
    assert_eq!(engine.get_value(CellKey::new(s, coord("F2"))), CellValue::number(20.0));
}

#[test]
fn disjoint_range_intersection_and_external_ref_parse() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Feuil1".to_owned()).unwrap();
    engine.set_value(CellKey::new(s, coord("B2")), CellValue::number(7.0));

    engine.set_formula(CellKey::new(s, coord("A4")), "A1:B1 D1:D9").unwrap();
    engine.set_formula(CellKey::new(s, coord("A5")), "[1]Feuil8!A1").unwrap();
    engine.set_formula(CellKey::new(s, coord("A6")), "A1:C3 B2:D4").unwrap();
    engine.recalculate_with_handler(&CoreFunctions);

    assert_eq!(engine.get_value(CellKey::new(s, coord("A4"))), CellValue::Error(CellError::Null));
    assert_eq!(engine.get_value(CellKey::new(s, coord("A5"))), CellValue::Error(CellError::Ref));
    assert_eq!(engine.get_value(CellKey::new(s, coord("A6"))), CellValue::number(7.0));
}
