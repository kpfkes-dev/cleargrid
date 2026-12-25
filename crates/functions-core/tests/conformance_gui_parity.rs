#![forbid(unsafe_code)]

use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellError, CellValue};
use functions_core::CoreFunctions;

#[test]
fn weekday_matches_excel_1900_lotus_bug() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("S").unwrap();
    let cases = [
        ("=WEEKDAY(0)", 7.0),
        ("=WEEKDAY(1)", 1.0),
        ("=WEEKDAY(60)", 4.0),
        ("=WEEKDAY(61)", 5.0),
        ("=WEEKDAY(1,2)", 7.0),
        ("=WEEKDAY(1,3)", 6.0),
    ];
    for (idx, (f, _)) in cases.iter().enumerate() {
        let k = CellKey::new(s, CellCoord::new(idx as u32 + 1, 1).unwrap());
        engine.set_formula(k, *f).unwrap();
    }
    engine.recalculate_with_handler(&CoreFunctions);
    for (idx, (f, expected)) in cases.iter().enumerate() {
        let k = CellKey::new(s, CellCoord::new(idx as u32 + 1, 1).unwrap());
        assert_eq!(engine.get_value(k), CellValue::number(*expected), "failed {f}");
    }
}

#[test]
fn calc_engine_evaluates_let_lambda_and_hof_over_live_ranges() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Ranges").unwrap();
    for r in 1..=4u32 {
        engine.set_value(CellKey::new(s, CellCoord::new(r, 1).unwrap()), CellValue::number(r as f64));
        engine.set_value(CellKey::new(s, CellCoord::new(r, 2).unwrap()), CellValue::number((r * 10) as f64));
    }
    let k_let = CellKey::new(s, CellCoord::new(1, 5).unwrap());
    let k_lam = CellKey::new(s, CellCoord::new(2, 5).unwrap());
    let k_map = CellKey::new(s, CellCoord::new(3, 5).unwrap());
    let k_red = CellKey::new(s, CellCoord::new(6, 5).unwrap());
    let k_iso = CellKey::new(s, CellCoord::new(7, 5).unwrap());
    engine.set_formula(k_let, "=LET(x,A2,y,B2,x+y)").unwrap();
    engine.set_formula(k_lam, "=LAMBDA(x,y,x+y)(3,4)").unwrap();
    engine.set_formula(k_map, "=MAP(A1:A3,LAMBDA(v,v*2))").unwrap();
    engine.set_formula(k_red, "=REDUCE(0,A1:A4,LAMBDA(a,v,a+v))").unwrap();
    engine.set_formula(k_iso, "=LAMBDA(x,ISOMITTED(x))()").unwrap();

    engine.recalculate_with_handler(&CoreFunctions);
    assert_eq!(engine.get_value(k_let), CellValue::number(22.0));
    assert_eq!(engine.get_value(k_lam), CellValue::number(7.0));
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(3, 5).unwrap())), CellValue::number(2.0));
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(4, 5).unwrap())), CellValue::number(4.0));
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(5, 5).unwrap())), CellValue::number(6.0));
    assert_eq!(engine.get_value(k_red), CellValue::number(10.0));
    assert_eq!(engine.get_value(k_iso), CellValue::Error(CellError::Value));
}

#[test]
fn new_excel_functions_true_false_hyperlink_percentof_trimrange_euro_ets() {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("S").unwrap();
    engine.set_value(CellKey::new(s, CellCoord::new(1, 1).unwrap()), CellValue::number(1.0));
    engine.set_value(CellKey::new(s, CellCoord::new(2, 1).unwrap()), CellValue::number(2.0));
    engine.set_value(CellKey::new(s, CellCoord::new(3, 1).unwrap()), CellValue::number(3.0));
    engine.set_value(CellKey::new(s, CellCoord::new(4, 1).unwrap()), CellValue::number(4.0));
    engine.set_value(CellKey::new(s, CellCoord::new(1, 2).unwrap()), CellValue::number(10.0));
    engine.set_value(CellKey::new(s, CellCoord::new(3, 2).unwrap()), CellValue::number(30.0));

    let k_true = CellKey::new(s, CellCoord::new(1, 4).unwrap());
    let k_false = CellKey::new(s, CellCoord::new(2, 4).unwrap());
    let k_link = CellKey::new(s, CellCoord::new(3, 4).unwrap());
    let k_pct = CellKey::new(s, CellCoord::new(4, 4).unwrap());
    let k_trim = CellKey::new(s, CellCoord::new(5, 4).unwrap());
    let k_euro = CellKey::new(s, CellCoord::new(8, 4).unwrap());
    let k_ets = CellKey::new(s, CellCoord::new(9, 4).unwrap());
    let k_ets_ci = CellKey::new(s, CellCoord::new(10, 4).unwrap());
    let k_ets_seas = CellKey::new(s, CellCoord::new(11, 4).unwrap());
    let k_ets_stat = CellKey::new(s, CellCoord::new(12, 4).unwrap());

    engine.set_formula(k_true, "=TRUE()").unwrap();
    engine.set_formula(k_false, "=FALSE()").unwrap();
    engine.set_formula(k_link, r#"=HYPERLINK("https://example.com","Example")"#).unwrap();
    engine.set_formula(k_pct, "=PERCENTOF(A1:A2,A1:A4)").unwrap();
    engine.set_formula(k_trim, "=TRIMRANGE(B1:B3)").unwrap();
    engine.set_formula(k_euro, r#"=EUROCONVERT(100,"DEM","EUR")"#).unwrap();
    engine.set_formula(k_ets, "=FORECAST.ETS(5,{10,20,30,40},{1,2,3,4})").unwrap();
    engine.set_formula(k_ets_ci, "=FORECAST.ETS.CONFINT(5,{10,20,30,40},{1,2,3,4})").unwrap();
    engine.set_formula(k_ets_seas, "=FORECAST.ETS.SEASONALITY({10,20,10,20,10,20},{1,2,3,4,5,6})").unwrap();
    engine.set_formula(k_ets_stat, "=FORECAST.ETS.STAT({10,20,30,40},{1,2,3,4},7)").unwrap();

    engine.recalculate_with_handler(&CoreFunctions);
    assert_eq!(engine.get_value(k_true), CellValue::Bool(true));
    assert_eq!(engine.get_value(k_false), CellValue::Bool(false));
    assert_eq!(engine.get_value(k_link), CellValue::Text("Example".to_owned()));
    match engine.get_value(k_pct) {
        CellValue::Number(n) => assert!((n - 0.3).abs() < 1e-12),
        other => panic!("expected 0.3, got {other:?}"),
    }
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(5, 4).unwrap())), CellValue::number(10.0));
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(6, 4).unwrap())), CellValue::number(0.0));
    assert_eq!(engine.get_value(CellKey::new(s, CellCoord::new(7, 4).unwrap())), CellValue::number(30.0));
    match engine.get_value(k_euro) {
        CellValue::Number(n) => assert!((n - 51.13).abs() < 1e-9, "euro got {n}"),
        other => panic!("expected 51.13, got {other:?}"),
    }
    match engine.get_value(k_ets) {
        CellValue::Number(n) => assert!((n - 50.0).abs() < 1.0, "ets got {n}"),
        other => panic!("expected ~50, got {other:?}"),
    }
    assert!(matches!(engine.get_value(k_ets_ci), CellValue::Number(n) if n >= 0.0));
    assert!(matches!(engine.get_value(k_ets_seas), CellValue::Number(n) if n >= 0.0));
    assert!(matches!(engine.get_value(k_ets_stat), CellValue::Number(n) if n >= 0.0));
}
