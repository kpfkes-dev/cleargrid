#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};
use functions_core::eval_with_core_functions;

fn eval(f: &str) -> CellValue {
    eval_with_core_functions(f)
}

fn assert_num(f: &str, expected: f64) {
    match eval(f) {
        CellValue::Number(v) => assert!(
            (v - expected).abs() <= 1e-6 * expected.abs().max(1.0),
            "{f}: expected {expected}, got {v}"
        ),
        other => panic!("{f}: expected number {expected}, got {other:?}"),
    }
}

#[test]
fn math_and_stats_parity() {
    assert_num("=SUM(1,2,3,4)", 10.0);
    assert_num("=SUM({1,2;3,4})", 10.0);
    assert_eq!(eval("=SUM(1,#DIV/0!,3)"), CellValue::Error(CellError::Div0));
    assert_num("=PRODUCT(2,3,4)", 24.0);
    assert_num("=ROUND(2.5,0)", 3.0);
    assert_num("=ROUND(1234,-2)", 1200.0);
    assert_num("=INT(-3.1)", -4.0);
    assert_num("=TRUNC(-3.9)", -3.0);
    assert_num("=MOD(-3,2)", 1.0);
    assert_eq!(eval("=MOD(5,0)"), CellValue::Error(CellError::Div0));
    assert_eq!(eval("=SQRT(-4)"), CellValue::Error(CellError::Num));
    assert_num("=GCD(24,36,60)", 12.0);
    assert_num("=LCM(4,6)", 12.0);
    assert_num("=FACT(5)", 120.0);
    assert_num("=MEDIAN(1,3,5,7)", 4.0);
    assert_num("=AVERAGE(2,4,6,8)", 5.0);
    assert_eq!(
        eval("=AVERAGE(\"a\",\"b\")"),
        CellValue::Error(CellError::Value)
    );
    assert_num("=COUNT(1,\"x\",TRUE,2)", 3.0);
    assert_num("=COUNTIF({1,5,10,2},\">=5\")", 2.0);
    assert_num("=COUNTIF({\"apple\",\"apricot\",\"banana\"},\"ap*\")", 2.0);
    assert_num("=SUMIF({1,5,10,2},\">3\")", 15.0);
    assert_num("=STDEV.P(2,4,4,4,5,5,7,9)", 2.0);
    assert_num("=LARGE({10,40,20,30},2)", 30.0);
    assert_num("=SMALL({10,40,20,30},2)", 20.0);
}

#[test]
fn logical_text_and_info_parity() {
    assert_eq!(eval("=IF(1<2,\"yes\",\"no\")"), CellValue::Text("yes".into()));
    assert_eq!(eval("=IFERROR(1/0,\"fallback\")"), CellValue::Text("fallback".into()));
    assert_eq!(eval("=IFNA(#N/A,99)"), CellValue::Number(99.0));
    assert_eq!(eval("=IFNA(#DIV/0!,99)"), CellValue::Error(CellError::Div0));
    assert_eq!(eval("=AND(TRUE,1,2<3)"), CellValue::Bool(true));
    assert_eq!(eval("=XOR(TRUE,FALSE,TRUE)"), CellValue::Bool(false));
    assert_num("=LEN(\"ClearGrid\")", 9.0);
    assert_eq!(eval("=LEFT(\"ClearGrid\",5)"), CellValue::Text("Clear".into()));
    assert_eq!(eval("=RIGHT(\"ClearGrid\",4)"), CellValue::Text("Grid".into()));
    assert_eq!(eval("=MID(\"ClearGrid\",3,3)"), CellValue::Text("ear".into()));
    assert_eq!(eval("=TRIM(\"  a   b  \")"), CellValue::Text("a b".into()));
    assert_eq!(
        eval("=TEXTJOIN(\"-\",TRUE,\"a\",\"\",\"b\",\"c\")"),
        CellValue::Text("a-b-c".into())
    );
    assert_eq!(
        eval("=TEXTBEFORE(\"a-b-c\",\"-\",-1)"),
        CellValue::Text("a-b".into())
    );
    assert_eq!(
        eval("=TEXTAFTER(\"a-b-c\",\"-\",-1)"),
        CellValue::Text("c".into())
    );
    assert_eq!(
        eval("=SUBSTITUTE(\"a-b-c\",\"-\",\"_\",2)"),
        CellValue::Text("a-b_c".into())
    );
    assert_num("=ERROR.TYPE(#N/A)", 7.0);
    assert_eq!(eval("=ISERR(#N/A)"), CellValue::Bool(false));
    assert_eq!(eval("=ISERROR(#N/A)"), CellValue::Bool(true));
    assert_eq!(eval("=CHAR(-1)"), CellValue::Error(CellError::Value));
    assert_eq!(eval("=CHAR(0)"), CellValue::Error(CellError::Value));
    assert_eq!(eval("=CHAR(256)"), CellValue::Error(CellError::Value));
    assert_eq!(eval("=CHAR(65)"), CellValue::Text("A".into()));
    assert_eq!(eval("=UNICHAR(-1)"), CellValue::Error(CellError::Value));
    assert_eq!(eval("=UNICHAR(0)"), CellValue::Error(CellError::Value));
    assert_eq!(eval("=UNICHAR(65)"), CellValue::Text("A".into()));
}

#[test]
fn date_financial_engineering_and_arrays() {
    assert_num("=DATE(1900,2,29)", 60.0);
    assert_num("=DATE(1900,3,1)", 61.0);
    assert_num("=YEAR(DATE(2026,12,24))", 2026.0);
    assert_num("=MONTH(DATE(2026,12,24))", 12.0);
    assert_num("=DAY(DATE(2026,12,24))", 24.0);
    assert_num("=DAY(EOMONTH(DATE(2024,2,10),0))", 29.0);
    assert_num("=ROUND(PMT(0.05/12,120,10000),2)", -106.07);
    assert_num("=ROUND(NPV(0.1,100,100,100),2)", 248.69);
    assert_num("=SLN(30000,7500,10)", 2250.0);
    assert_num("=BITAND(13,11)", 9.0);
    assert_eq!(eval("=DEC2HEX(255)"), CellValue::Text("FF".into()));
    assert_num("=HEX2DEC(\"FF\")", 255.0);
    assert_num("=BIN2DEC(\"1010\")", 10.0);
    assert_num("=CONVERT(1,\"km\",\"m\")", 1000.0);
    assert_num("=MATCH(\"b\",{\"a\",\"b\",\"c\"},0)", 2.0);
    assert_num("=INDEX({10,20;30,40},2,1)", 30.0);
    assert_num("=XLOOKUP(\"b\",{\"a\",\"b\",\"c\"},{10,20,30})", 20.0);
    assert_num("=SUBTOTAL(9,1,2,3,4)", 10.0);

    match eval("=SEQUENCE(2,2,1,1)") {
        CellValue::Array { rows: 2, cols: 2, values } => {
            assert_eq!(values[0], CellValue::Number(1.0));
            assert_eq!(values[3], CellValue::Number(4.0));
        }
        other => panic!("expected 2x2 array, got {other:?}"),
    }

    // Regression #7: IFERROR / IFNA operate element-wise over arrays.
    assert_eq!(
        eval("=IFERROR({1,#N/A},99)"),
        CellValue::array(1, 2, vec![CellValue::Number(1.0), CellValue::Number(99.0)]).unwrap()
    );
    assert_eq!(
        eval("=IFNA({1,#N/A,#DIV/0!},99)"),
        CellValue::array(
            1,
            3,
            vec![
                CellValue::Number(1.0),
                CellValue::Number(99.0),
                CellValue::Error(CellError::Div0),
            ],
        )
        .unwrap()
    );
}
