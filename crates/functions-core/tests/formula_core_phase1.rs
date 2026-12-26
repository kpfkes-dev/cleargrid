#![forbid(unsafe_code)]

//! Phase 1 formula-core parity regression tests (live workbook-free evaluation).

use engine_core::{CellError, CellValue};
use functions_core::eval_with_core_functions;

fn eval(f: &str) -> CellValue {
    eval_with_core_functions(f)
}

fn assert_num(f: &str, expected: f64) {
    match eval(f) {
        CellValue::Number(v) => assert!(
            (v - expected).abs() <= 1e-9 * expected.abs().max(1.0),
            "{f}: expected {expected}, got {v}"
        ),
        other => panic!("{f}: expected number {expected}, got {other:?}"),
    }
}

fn assert_text(f: &str, expected: &str) {
    match eval(f) {
        CellValue::Text(s) => assert_eq!(s, expected, "{f}"),
        other => panic!("{f}: expected text {expected:?}, got {other:?}"),
    }
}

fn assert_bool(f: &str, expected: bool) {
    match eval(f) {
        CellValue::Bool(b) => assert_eq!(b, expected, "{f}"),
        other => panic!("{f}: expected bool {expected}, got {other:?}"),
    }
}

fn assert_err(f: &str, expected: CellError) {
    match eval(f) {
        CellValue::Error(e) => assert_eq!(e, expected, "{f}"),
        other => panic!("{f}: expected error {expected:?}, got {other:?}"),
    }
}

fn assert_array(f: &str, expected: &[&[f64]]) {
    match eval(f) {
        CellValue::Array { rows, cols, values } => {
            assert_eq!(rows, expected.len(), "{f}: rows");
            assert_eq!(cols, expected.first().map_or(0, |r| r.len()), "{f}: cols");
            for (r, row) in expected.iter().enumerate() {
                for (c, want) in row.iter().enumerate() {
                    match &values[r * cols + c] {
                        CellValue::Number(v) => assert!(
                            (v - want).abs() <= 1e-9 * want.abs().max(1.0),
                            "{f}: cell[{r},{c}] expected {want}, got {v}"
                        ),
                        other => panic!("{f}: cell[{r},{c}] expected {want}, got {other:?}"),
                    }
                }
            }
        }
        other => panic!("{f}: expected numeric array, got {other:?}"),
    }
}

fn assert_text_array(f: &str, expected: &[&[&str]]) {
    match eval(f) {
        CellValue::Array { rows, cols, values } => {
            assert_eq!(rows, expected.len(), "{f}: rows");
            assert_eq!(cols, expected.first().map_or(0, |r| r.len()), "{f}: cols");
            for (r, row) in expected.iter().enumerate() {
                for (c, want) in row.iter().enumerate() {
                    match &values[r * cols + c] {
                        CellValue::Text(s) => assert_eq!(s, want, "{f}: cell[{r},{c}]"),
                        other => panic!("{f}: cell[{r},{c}] expected {want:?}, got {other:?}"),
                    }
                }
            }
        }
        other => panic!("{f}: expected text array, got {other:?}"),
    }
}

#[test]
fn elementwise_array_arithmetic_and_broadcast() {
    assert_array("={1,2,3}*2", &[&[2.0, 4.0, 6.0]]);
    assert_num("=SUM({1,2,3}*2)", 12.0);
    assert_num("=SUM({1,2;3,4}^2)", 30.0);
    assert_num("=SUM({1,2}*{10,20})", 50.0);
    assert_array("={1,2}+{1,2;3,4}", &[&[2.0, 4.0], &[4.0, 6.0]]);
    assert_err("={1,2}+{1,2,3}", CellError::Na);
    assert_array("=IF({TRUE,FALSE},1,2)", &[&[1.0, 2.0]]);
    assert_array("=-{1,2,3}", &[&[-1.0, -2.0, -3.0]]);
    assert_num("=SUM(SEQUENCE(3)*2)", 12.0);
}

#[test]
fn scalar_function_broadcasting() {
    assert_num("=SUM(ABS({-1,-2,-3}))", 6.0);
    // 1.234 -> 1.2, 2.345 -> 2.3 (round half away from zero matches Excel).
    assert_num("=SUM(ROUND({1.234,2.345},1))", 3.5);
    assert_array("=ABS({-1,-2})", &[&[1.0, 2.0]]);
    assert_num(
        "=SUMPRODUCT({1,2,3}*2,{4,5,6})",
        64.0, // 2*4 + 4*5 + 6*6
    );
    assert_num("=SUMPRODUCT({1,2,3},{4,5,6})", 32.0);
}

#[test]
fn array_result_oom_guards() {
    assert_err("=SEQUENCE(600,600)", CellError::Num);
    assert_err("=SEQUENCE(100000,100000)", CellError::Num);
    assert_err("=SEQUENCE(0,1)", CellError::Calc);
}

#[test]
fn approximate_lookup_and_match() {
    assert_text(
        "=VLOOKUP(6,{1,\"a\";5,\"b\";10,\"c\"},2,TRUE)",
        "b",
    );
    assert_err(
        "=VLOOKUP(6,{1,\"a\";5,\"b\";10,\"c\"},2,FALSE)",
        CellError::Na,
    );
    assert_text(
        "=HLOOKUP(6,{1,5,10;\"a\",\"b\",\"c\"},2,TRUE)",
        "b",
    );
    assert_num("=MATCH(6,{1,5,10},1)", 2.0);
    assert_num("=MATCH(6,{1,5,10},-1)", 2.0);
    assert_num("=MATCH(6,{10,5,1},-1)", 1.0);
    assert_text(
        "=XLOOKUP(6,{1,5,10},{\"a\",\"b\",\"c\"},\"miss\",-1)",
        "b",
    );
    assert_num("=XMATCH(5,{1,5,10})", 2.0);
    assert_num("=XMATCH(6,{1,5,10},0,-1)", 2.0);
    assert_num("=XMATCH(6,{1,5,10},-1,1)", 2.0);
    assert_array("=INDEX({1,2;3,4},0,2)", &[&[2.0], &[4.0]]);
    assert_array("=INDEX({1,2;3,4},2,0)", &[&[3.0, 4.0]]);
    assert_num("=INDEX({1,2;3,4},2,1)", 3.0);
    assert_num("=INDEX({1,2,3},2)", 2.0);
}

#[test]
fn lazy_choose_and_or() {
    assert_num("=CHOOSE(2,1/0,5)", 5.0);
    assert_num("=CHOOSE(1,10,1/0)", 10.0);
    assert_bool("=OR(TRUE,1/0)", true);
    assert_bool("=AND(FALSE,1/0)", false);
    assert_err("=AND(TRUE,1/0)", CellError::Div0);
    assert_err("=OR(FALSE,1/0)", CellError::Div0);
    assert_err("=AND(1/0,FALSE)", CellError::Div0);
    assert_err("=OR(1/0,TRUE)", CellError::Div0);
}

#[test]
fn unicode_casefold_and_wildcards() {
    assert_bool("=\"Ä\"=\"ä\"", true);
    assert_bool("=\"ПРИВЕТ\"=\"привет\"", true);
    assert_num("=COUNTIF({\"ПРИВЕТ\",\"привет\"},\"привет\")", 2.0);
    assert_num("=SEARCH(\"?\",\"abc\")", 1.0);
    assert_num("=SEARCH(\"~*\",\"a*b\")", 2.0);
    assert_num("=SEARCH(\"б\",\"абв\")", 2.0);
    assert_num("=FIND(\"b\",\"abc\")", 2.0);
    assert_err("=SEARCH(\"z\",\"abc\")", CellError::Value);
}

#[test]
fn dynamic_array_orientation_and_textsplit() {
    assert_text_array(
        "=TEXTSPLIT(\"a,b;c,d\",\",\",\";\")",
        &[&["a", "b"], &["c", "d"]],
    );
    assert_text_array("=TEXTSPLIT(\"a,b,c\",\",\")", &[&["a", "b", "c"]]);
    assert_array("=SORT({3,1,2},1,1)", &[&[1.0, 2.0, 3.0]]);
    assert_array("=SORT({3,1,2},1,-1)", &[&[3.0, 2.0, 1.0]]);
    assert_array("=SORT({3;1;2},1,1)", &[&[1.0], &[2.0], &[3.0]]);
    assert_array(
        "=UNIQUE({1,2;1,2;3,4})",
        &[&[1.0, 2.0], &[3.0, 4.0]],
    );
    assert_array("=UNIQUE({1;2;1},FALSE,TRUE)", &[&[2.0]]);
}
