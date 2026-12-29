#![forbid(unsafe_code)]

use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellError, CellValue};
use functions_core::{eval_with_core_functions, CoreFunctions};

fn eval_sheet(setup: &[(&str, CellValue)], formula: &str) -> CellValue {
    let mut engine = CalcEngine::new(CalcConfig::default());
    let s = engine.add_sheet("Sheet1").unwrap();
    for (a1, val) in setup {
        let coord = engine_core::parse_a1_ref(a1).unwrap().coord;
        engine.set_value(CellKey::new(s, coord), val.clone());
    }
    let out = CellCoord::new(100, 1).unwrap();
    engine.set_formula(CellKey::new(s, out), formula).unwrap();
    engine.recalculate_with_handler(&CoreFunctions);
    engine.get_value(CellKey::new(s, out))
}

#[test]
fn wave_c_float_comparison_15_sig_digits() {
    assert_eq!(eval_with_core_functions("=0.1+0.2=0.3"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=0.1+0.2<>0.3"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=0.1+0.2<0.3"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=0.1+0.2>0.3"), CellValue::Bool(false));
    // Distinct values at the 14th significant digit must remain unequal.
    assert_eq!(
        eval_with_core_functions("=1.0000000000001=1"),
        CellValue::Bool(false)
    );
}

#[test]
fn wave_c_rounding_edge_cases() {
    assert_eq!(eval_with_core_functions("=ROUNDUP(0.1+0.2,1)"), CellValue::Number(0.3));
    assert_eq!(eval_with_core_functions("=ROUNDDOWN(4.6*100,0)"), CellValue::Number(460.0));
    assert_eq!(eval_with_core_functions("=FLOOR(0.7,0.1)"), CellValue::Number(0.7));
    assert_eq!(eval_with_core_functions("=ROUND(1.005,2)"), CellValue::Number(1.01));
    assert_eq!(eval_with_core_functions("=ROUND(-1.005,2)"), CellValue::Number(-1.01));
}

#[test]
fn wave_c_text_fraction_formats() {
    assert_eq!(
        eval_with_core_functions("=TEXT(1.5,\"# ?/?\")"),
        CellValue::Text("1 1/2".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=TEXT(1.5,\"#/#\")"),
        CellValue::Text("3/2".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=TEXT(0.5,\"?/??\")"),
        CellValue::Text("1/2 ".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=TEXT(0.5,\"# ?/?\")"),
        CellValue::Text(" 1/2".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=TEXT(1.25,\"# ?/8\")"),
        CellValue::Text("1 2/8".to_owned())
    );
}

#[test]
fn wave_c_char_code_windows_1252() {
    assert_eq!(
        eval_with_core_functions("=CHAR(128)"),
        CellValue::Text("€".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=CODE(\"€\")"),
        CellValue::Number(128.0)
    );
    assert_eq!(
        eval_with_core_functions("=UNICODE(\"€\")"),
        CellValue::Number(8364.0)
    );
    assert_eq!(
        eval_with_core_functions("=CHAR(147)"),
        CellValue::Text("\u{201C}".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=CODE(\"\u{201C}\")"),
        CellValue::Number(147.0)
    );
    assert_eq!(
        eval_with_core_functions("=CHAR(150)"),
        CellValue::Text("\u{2013}".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=CODE(\"\u{2013}\")"),
        CellValue::Number(150.0)
    );
    // Direct extended module dispatch matches Windows-1252 too.
    assert_eq!(
        functions_core::extended::dispatch("CHAR", &[CellValue::Number(128.0)]),
        Some(CellValue::Text("€".to_owned()))
    );
    assert_eq!(
        functions_core::extended::dispatch("CODE", &[CellValue::Text("€".to_owned())]),
        Some(CellValue::Number(128.0))
    );
}

#[test]
fn wave_c_dec2bin_twos_complement() {
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(-1)"),
        CellValue::Text("1111111111".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(-2)"),
        CellValue::Text("1111111110".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(-512)"),
        CellValue::Text("1000000000".to_owned())
    );
    // Excel ignores places for negative numbers.
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(-1,5)"),
        CellValue::Text("1111111111".to_owned())
    );
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(512)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(-513)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=DEC2BIN(10,0)"),
        CellValue::Error(CellError::Num)
    );
}

#[test]
fn wave_c_domain_errors_power_floor_date() {
    assert_eq!(
        eval_with_core_functions("=POWER(0,0)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=FLOOR(2.5,-1)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=FLOOR(-2.5,-1)"),
        CellValue::Number(-2.0)
    );
    assert_eq!(
        eval_with_core_functions("=DATE(1E18,1,1)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=DATE(10000,1,1)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=DATE(-1,1,1)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=DATE(9999,12,32)"),
        CellValue::Error(CellError::Num)
    );
}

#[test]
fn wave_c_range_union_in_parentheses() {
    let cells = [
        ("A1", CellValue::Number(10.0)),
        ("A2", CellValue::Number(20.0)),
        ("B1", CellValue::Number(30.0)),
        ("B2", CellValue::Number(40.0)),
    ];
    assert_eq!(eval_sheet(&cells, "=SUM((A1,A2))"), CellValue::Number(30.0));
    assert_eq!(
        eval_sheet(&cells, "=SUM((A1,A2,B1))"),
        CellValue::Number(60.0)
    );
    assert_eq!(
        eval_sheet(&cells, "=SUM((A1:A2,B1:B2))"),
        CellValue::Number(100.0)
    );
    assert_eq!(
        eval_sheet(&cells, "=SUBTOTAL(9,(A1,A2))"),
        CellValue::Number(30.0)
    );
    assert_eq!(
        eval_sheet(&cells, "=1+(A1,A2)"),
        CellValue::Error(CellError::Value)
    );
}
