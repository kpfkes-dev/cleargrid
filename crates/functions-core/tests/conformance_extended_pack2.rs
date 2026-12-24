use engine_core::CellValue;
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
fn complex_engineering_and_math_pack2() {
    assert_eq!(eval_with_core_functions("=COMPLEX(3,4)"), CellValue::Text("3+4i".into()));
    assert_num("=IMREAL(\"3+4i\")", 3.0, 1e-9);
    assert_num("=IMAGINARY(\"3+4i\")", 4.0, 1e-9);
    assert_num("=IMABS(\"3+4i\")", 5.0, 1e-9);
    assert_eq!(eval_with_core_functions("=IMCONJUGATE(\"3+4i\")"), CellValue::Text("3-4i".into()));
    assert_eq!(eval_with_core_functions("=IMSUM(\"3+4i\",\"1-2i\")"), CellValue::Text("4+2i".into()));
    assert_eq!(eval_with_core_functions("=IMSUB(\"3+4i\",\"1+1i\")"), CellValue::Text("2+3i".into()));
    assert_eq!(eval_with_core_functions("=IMPRODUCT(\"1+2i\",\"3+4i\")"), CellValue::Text("-5+10i".into()));
    assert_num("=ERF(0)", 0.0, 1e-9);
    assert_num("=ERFC(0)", 1.0, 1e-9);
    assert_num("=DELTA(5,5)", 1.0, 1e-9);
    assert_num("=GESTEP(5,4)", 1.0, 1e-9);
    assert_num("=ARABIC(\"MCMLXXXIV\")", 1984.0, 1e-9);
    assert_eq!(eval_with_core_functions("=ROMAN(1984)"), CellValue::Text("MCMLXXXIV".into()));
    assert_num("=SUMX2MY2({2,3},{1,2})", 8.0, 1e-9);
    assert_num("=SUMXMY2({2,3},{1,1})", 5.0, 1e-9);
}

#[test]
fn financial_distributions_and_text_pack2() {
    assert_num("=DOLLARDE(1.02,16)", 1.125, 1e-9);
    assert_num("=DOLLARFR(1.125,16)", 1.02, 1e-9);
    assert_num("=FVSCHEDULE(100,{0.1,0.1})", 121.0, 1e-9);
    assert_num("=DDB(2400,300,10,1,2)", 480.0, 1e-9);
    assert_num("=LOGNORM.DIST(4,3.5,1.2,TRUE)", 0.039_083_55, 1e-5);
    assert_num("=WEIBULL.DIST(105,20,100,TRUE)", 0.929_581_4, 1e-5);
    assert_eq!(eval_with_core_functions("=REPT(\"ab\",3)"), CellValue::Text("ababab".into()));
    assert_eq!(eval_with_core_functions("=DOLLAR(12.345,2)"), CellValue::Text("$12.35".into()));
    assert_eq!(eval_with_core_functions("=FIXED(12.345,1)"), CellValue::Text("12.3".into()));
    assert_eq!(eval_with_core_functions("=VALUETOTEXT(\"hi\",1)"), CellValue::Text("\"hi\"".into()));
}
