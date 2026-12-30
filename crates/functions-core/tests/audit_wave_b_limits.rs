use engine_core::{CellError, CellValue};
use functions_core::{eval_with_core_functions, CoreFunctions};
use calc_graph::FunctionHandler;

#[test]
fn randarray_and_makearray_reject_dos_sizes_without_oom() {
    // RANDARRAY with huge rows/cols/product must return #NUM!
    assert_eq!(
        eval_with_core_functions("=RANDARRAY(1000000,1000000)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=RANDARRAY(1000,1000)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=RANDARRAY(0,5)"),
        CellValue::Error(CellError::Value)
    );
    // Normal RANDARRAY still works.
    match eval_with_core_functions("=RANDARRAY(2,3,1,10,TRUE)") {
        CellValue::Array { rows, cols, values } => {
            assert_eq!((rows, cols, values.len()), (2, 3, 6));
        }
        other => panic!("expected 2x3 array, got {other:?}"),
    }

    // MAKEARRAY with huge rows/cols/product must return #NUM!
    assert_eq!(
        eval_with_core_functions("=MAKEARRAY(1000000,1000000,LAMBDA(r,c,r+c))"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=MAKEARRAY(600,600,LAMBDA(r,c,r+c))"),
        CellValue::Error(CellError::Num)
    );
    // Normal MAKEARRAY still works.
    assert_eq!(
        eval_with_core_functions("=MAKEARRAY(2,2,LAMBDA(r,c,r*10+c))"),
        CellValue::Array {
            rows: 2,
            cols: 2,
            values: vec![
                CellValue::number(11.0),
                CellValue::number(12.0),
                CellValue::number(21.0),
                CellValue::number(22.0),
            ],
        }
    );
}

#[test]
fn workday_uses_o1_math_and_bounds_check() {
    // Must return immediately with #NUM!, never hang in a day loop.
    assert_eq!(
        eval_with_core_functions("=WORKDAY(1,1E12)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=WORKDAY(1,-1E12)"),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        eval_with_core_functions("=WORKDAY(1,2500000)"),
        CellValue::Error(CellError::Num)
    );
    // All-weekend mask must not loop forever.
    assert_eq!(
        CoreFunctions.call(
            "WORKDAY.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(5.0),
                CellValue::Text("1111111".into()),
            ],
        ),
        Some(CellValue::Error(CellError::Value))
    );
    // Exact positive, zero, negative, and holiday cases.
    assert_eq!(
        eval_with_core_functions("=WORKDAY(41709,0)"),
        CellValue::number(41709.0)
    );
    assert_eq!(
        eval_with_core_functions("=WORKDAY(41709,24)"),
        CellValue::number(41743.0)
    );
    // Inverse: going back 24 workdays from 41743 (Fri) lands on 41709 (Tue).
    assert_eq!(
        eval_with_core_functions("=WORKDAY(41743,-24)"),
        CellValue::number(41709.0)
    );
    // Holiday on Mon 2014-03-17 (41715) shifts WORKDAY(41712 Fri, 1) to Tue 41716.
    assert_eq!(
        CoreFunctions.call(
            "WORKDAY",
            &[
                CellValue::number(41712.0),
                CellValue::number(1.0),
                CellValue::number(41715.0),
            ],
        ),
        Some(CellValue::number(41716.0))
    );
    // Negative direction with holiday on Fri 41712: WORKDAY(41715 Mon, -1, 41712) -> Thu 41711.
    assert_eq!(
        CoreFunctions.call(
            "WORKDAY",
            &[
                CellValue::number(41715.0),
                CellValue::number(-1.0),
                CellValue::number(41712.0),
            ],
        ),
        Some(CellValue::number(41711.0))
    );

    // Regression #6: extreme holiday serials (f64::MAX) must return #NUM! without panic
    // in both 1900 and 1904 date systems for WORKDAY and WORKDAY.INTL.
    use calc_graph::FunctionHandler;
    for date_1904 in [false, true] {
        assert_eq!(
            CoreFunctions.call_with_date_system(
                "WORKDAY",
                &[
                    CellValue::number(41712.0),
                    CellValue::number(1.0),
                    CellValue::number(f64::MAX),
                ],
                date_1904,
            ),
            Some(CellValue::Error(CellError::Num))
        );
        assert_eq!(
            CoreFunctions.call_with_date_system(
                "WORKDAY.INTL",
                &[
                    CellValue::number(41712.0),
                    CellValue::number(1.0),
                    CellValue::number(1.0),
                    CellValue::number(f64::MAX),
                ],
                date_1904,
            ),
            Some(CellValue::Error(CellError::Num))
        );
    }
}

#[test]
fn rept_enforces_excel_32767_char_limit() {
    assert_eq!(
        eval_with_core_functions("=REPT(\"a\",32767)"),
        CellValue::Text("a".repeat(32_767))
    );
    assert_eq!(
        eval_with_core_functions("=REPT(\"a\",32768)"),
        CellValue::Error(CellError::Value)
    );
    assert_eq!(
        eval_with_core_functions("=REPT(\"ab\",16384)"),
        CellValue::Error(CellError::Value)
    );
    assert_eq!(
        eval_with_core_functions("=REPT(\"a\",1E12)"),
        CellValue::Error(CellError::Value)
    );
    // Empty text or zero repetitions return "" immediately without overflow.
    assert_eq!(
        eval_with_core_functions("=REPT(\"\",1E12)"),
        CellValue::Text(String::new())
    );
    assert_eq!(
        eval_with_core_functions("=REPT(\"abc\",0)"),
        CellValue::Text(String::new())
    );
    // Multi-byte UTF-8 (Cyrillic, 2 bytes / 1 UTF-16 unit) allows 20,000 chars.
    assert_eq!(
        eval_with_core_functions("=REPT(\"я\",20000)"),
        CellValue::Text("я".repeat(20_000))
    );
    assert_eq!(
        eval_with_core_functions("=REPT(\"я\",32768)"),
        CellValue::Error(CellError::Value)
    );
}

#[test]
fn isodd_and_iseven_handle_large_negatives_without_overflow_panic() {
    assert_eq!(eval_with_core_functions("=ISODD(-1E+20)"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=ISEVEN(-1E+20)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISODD(-9223372036854775808)"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=ISEVEN(-9223372036854775808)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISODD(-3.9)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISEVEN(-2.9)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISODD(-0.5)"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=ISEVEN(-0.5)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISODD(1E+20)"), CellValue::Bool(false));
    assert_eq!(eval_with_core_functions("=ISEVEN(1E+20)"), CellValue::Bool(true));
}
