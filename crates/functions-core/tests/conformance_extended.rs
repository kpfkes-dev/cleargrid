use engine_core::{CellError, CellValue};
use functions_core::eval_with_core_functions;

fn assert_num(formula: &str, expected: f64, eps: f64) {
    match eval_with_core_functions(formula) {
        CellValue::Number(v) => assert!(
            (v - expected).abs() <= eps * expected.abs().max(1.0),
            "{formula}: expected {expected}, got {v}"
        ),
        other => panic!("{formula}: expected number {expected}, got {other:?}"),
    }
}

#[test]
fn extended_math_trig_and_distributions() {
    assert_num("=DEGREES(3.141592653589793)", 180.0, 1e-9);
    assert_num("=RADIANS(180)", std::f64::consts::PI, 1e-9);
    assert_num("=FACTDOUBLE(7)", 105.0, 1e-9);
    assert_num("=MULTINOMIAL(2,3,4)", 1260.0, 1e-9);
    assert_num("=PERMUT(5,2)", 20.0, 1e-9);
    assert_num("=COMBINA(4,2)", 10.0, 1e-9);
    assert_num("=MROUND(10,3)", 9.0, 1e-9);
    assert_num("=QUOTIENT(7,2)", 3.0, 1e-9);
    assert_num("=EVEN(3)", 4.0, 1e-9);
    assert_num("=ODD(2)", 3.0, 1e-9);
    assert_num("=SUMSQ(3,4)", 25.0, 1e-9);
    assert_num("=GEOMEAN(2,8)", 4.0, 1e-9);
    assert_num("=HARMEAN(4,6)", 4.8, 1e-9);
    assert_num("=NORM.S.DIST(0,TRUE)", 0.5, 1e-6);
    assert_num("=NORM.S.INV(0.5)", 0.0, 1e-6);
    assert_num("=NORM.DIST(10,10,2,TRUE)", 0.5, 1e-6);
    assert_num("=NORM.INV(0.975,0,1)", 1.959_963_98, 1e-5);
    assert_num("=EXPON.DIST(1,1,TRUE)", 1.0 - (-1.0_f64).exp(), 1e-9);
    assert_num("=POISSON.DIST(2,3,FALSE)", 0.224_041_8, 1e-5);
    assert_num("=BINOM.DIST(2,5,0.5,FALSE)", 0.3125, 1e-6);
    assert_num("=BESSELJ(1.9,2)", 0.329_925_7, 1e-5);
    assert_num("=BESSELI(1.5,1)", 0.981_666_4, 1e-5);
    assert_num("=CONVERT(100,\"C\",\"F\")", 212.0, 1e-9);
    assert_num("=CONVERT(1,\"mi\",\"km\")", 1.609_344, 1e-9);
}

#[test]
fn extended_text_info_and_financial() {
    assert_eq!(eval_with_core_functions("=EXACT(\"Abc\",\"Abc\")"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=EXACT(\"Abc\",\"abc\")"), CellValue::Bool(false));
    assert_eq!(
        eval_with_core_functions("=TEXTBEFORE(\"a-b-c\",\"-\")"),
        CellValue::Text("a".into())
    );
    assert_eq!(
        eval_with_core_functions("=TEXTAFTER(\"a-b-c\",\"-\")"),
        CellValue::Text("b-c".into())
    );
    assert_eq!(eval_with_core_functions("=BASE(255,16,4)"), CellValue::Text("00FF".into()));
    assert_num("=DECIMAL(\"FF\",16)", 255.0, 1e-9);
    assert_num("=ERROR.TYPE(#DIV/0!)", 2.0, 1e-9);
    assert_eq!(eval_with_core_functions("=ERROR.TYPE(42)"), CellValue::Error(CellError::Na));
    assert_num("=EFFECT(0.0525,4)", 0.053_542_67, 1e-6);
    assert_num("=NOMINAL(0.05354267,4)", 0.0525, 1e-5);
    assert_num("=SLN(30000,7500,10)", 2250.0, 1e-9);
    assert_num("=SYD(30000,7500,10,1)", 4_090.909_090_9, 1e-5);
}
