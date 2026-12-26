#![forbid(unsafe_code)]

//! Phase 1 calc-graph evaluator tests: broadcasting operators and Unicode compare.

use calc_graph::eval_standalone_formula;
use engine_core::CellValue;

#[test]
fn operator_array_broadcast_and_unary() {
    match eval_standalone_formula("={1,2,3}*2") {
        CellValue::Array { rows, cols, values } => {
            assert_eq!((rows, cols), (1, 3));
            let got: Vec<_> = values
                .iter()
                .map(|v| match v {
                    CellValue::Number(n) => *n,
                    other => panic!("expected number, got {other:?}"),
                })
                .collect();
            assert_eq!(got, vec![2.0, 4.0, 6.0]);
        }
        other => panic!("expected array, got {other:?}"),
    }
    match eval_standalone_formula("=-{1,2,3}") {
        CellValue::Array { rows, cols, values } => {
            assert_eq!((rows, cols), (1, 3));
            assert_eq!(
                values,
                vec![
                    CellValue::Number(-1.0),
                    CellValue::Number(-2.0),
                    CellValue::Number(-3.0)
                ]
            );
        }
        other => panic!("expected array, got {other:?}"),
    }
    match eval_standalone_formula("={1,2;3,4}^2") {
        CellValue::Array { rows, cols, values } => {
            assert_eq!((rows, cols), (2, 2));
            assert_eq!(
                values,
                vec![
                    CellValue::Number(1.0),
                    CellValue::Number(4.0),
                    CellValue::Number(9.0),
                    CellValue::Number(16.0)
                ]
            );
        }
        other => panic!("expected array, got {other:?}"),
    }
}

#[test]
fn unicode_text_comparison() {
    assert_eq!(
        eval_standalone_formula("=\"Ä\"=\"ä\""),
        CellValue::Bool(true)
    );
    assert_eq!(
        eval_standalone_formula("=\"ПРИВЕТ\"=\"привет\""),
        CellValue::Bool(true)
    );
    assert_eq!(
        eval_standalone_formula("=\"ПРИВЕТ\"<\"я\""),
        CellValue::Bool(true)
    );
}
