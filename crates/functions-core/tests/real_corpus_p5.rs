#![forbid(unsafe_code)]

use calc_graph::FunctionHandler;
use engine_core::{CellError, CellValue};
use functions_core::CoreFunctions;

fn call(name: &str, args: &[CellValue]) -> CellValue {
    CoreFunctions
        .call(name, args)
        .unwrap_or_else(|| panic!("missing function {name}"))
}

fn assert_near(got: CellValue, expected: f64, tol: f64, label: &str) {
    match got {
        CellValue::Number(v) => assert!(
            (v - expected).abs() <= tol,
            "{label}: got {v}, expected {expected} (tol {tol})"
        ),
        other => panic!("{label}: expected number {expected}, got {other:?}"),
    }
}

#[test]
fn text_respects_date1904_context() {
    assert_eq!(
        CoreFunctions
            .call_with_date_system(
                "TEXT",
                &[CellValue::number(17816.607951388887), CellValue::Text("ddd-mmm-yyy".into())],
                true,
            )
            .unwrap(),
        CellValue::Text("Sat-Oct-1952".into())
    );
}

#[test]
fn stats_2010_confidence_t_and_f_dist_trunc() {
    // 051: CONFIDENCE.T(0.13333333333333333, 6.6, 44) = 1.5223611251194489
    assert_near(
        call(
            "CONFIDENCE.T",
            &[
                CellValue::number(2.0 / 15.0),
                CellValue::number(6.6),
                CellValue::number(44.0),
            ],
        ),
        1.5223611251194489,
        1e-9,
        "CONFIDENCE.T",
    );
    // 051: F.DIST(2, 6.6, 8, 1) truncates df1=6, df2=8 -> 0.8208
    assert_near(
        call(
            "F.DIST",
            &[
                CellValue::number(2.0),
                CellValue::number(6.6),
                CellValue::number(8.0),
                CellValue::Bool(true),
            ],
        ),
        0.8208,
        1e-9,
        "F.DIST cum",
    );
    assert_near(
        call(
            "F.DIST",
            &[
                CellValue::number(2.0),
                CellValue::number(6.6),
                CellValue::number(8.0),
                CellValue::Bool(false),
            ],
        ),
        0.165888,
        1e-9,
        "F.DIST pdf",
    );
    // x == 0 edge cases
    assert_eq!(
        call(
            "F.DIST",
            &[
                CellValue::number(0.0),
                CellValue::number(1.0),
                CellValue::number(5.0),
                CellValue::Bool(false),
            ],
        ),
        CellValue::Error(CellError::Div0)
    );
    assert_eq!(
        call(
            "F.DIST",
            &[
                CellValue::number(0.0),
                CellValue::number(2.0),
                CellValue::number(5.0),
                CellValue::Bool(false),
            ],
        ),
        CellValue::number(1.0)
    );
}

#[test]
fn networkdays_intl_and_workday_intl_weekends_and_holidays() {
    // 051 B44: NETWORKDAYS.INTL(41709, 41733, "1001000") == 18
    assert_eq!(
        call(
            "NETWORKDAYS.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(41733.0),
                CellValue::Text("1001000".into()),
            ],
        ),
        CellValue::number(18.0)
    );
    // 051 B46: NETWORKDAYS.INTL(41709, 41733, 2, {41714,41733,41718,41640}) == 17
    let holidays = CellValue::array(
        4,
        1,
        vec![
            CellValue::number(41714.0),
            CellValue::number(41733.0),
            CellValue::number(41718.0),
            CellValue::number(41640.0),
        ],
    )
    .unwrap();
    assert_eq!(
        call(
            "NETWORKDAYS.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(41733.0),
                CellValue::number(2.0),
                holidays.clone(),
            ],
        ),
        CellValue::number(17.0)
    );
    // 051 B76..B79: WORKDAY.INTL
    assert_eq!(
        call("WORKDAY.INTL", &[CellValue::number(41709.0), CellValue::number(24.0)]),
        CellValue::number(41743.0)
    );
    assert_eq!(
        call(
            "WORKDAY.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(24.0),
                CellValue::Empty,
                holidays.clone(),
            ],
        ),
        CellValue::number(41745.0)
    );
    assert_eq!(
        call(
            "WORKDAY.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(24.0),
                CellValue::number(13.0),
                holidays.clone(),
            ],
        ),
        CellValue::number(41740.0)
    );
    assert_eq!(
        call(
            "WORKDAY.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(24.0),
                CellValue::Text("0101010".into()),
                holidays,
            ],
        ),
        CellValue::number(41754.0)
    );
    // Invalid weekend masks
    assert_eq!(
        call(
            "NETWORKDAYS.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(41733.0),
                CellValue::Text("1111111".into()),
            ],
        ),
        CellValue::Error(CellError::Value)
    );
    assert_eq!(
        call(
            "NETWORKDAYS.INTL",
            &[
                CellValue::number(41709.0),
                CellValue::number(41733.0),
                CellValue::number(99.0),
            ],
        ),
        CellValue::Error(CellError::Num)
    );
}

#[test]
fn aggregate_modes_and_error_ignoring() {
    let data = CellValue::array(
        5,
        1,
        vec![
            CellValue::number(10.0),
            CellValue::Error(CellError::Div0),
            CellValue::number(20.0),
            CellValue::number(30.0),
            CellValue::number(20.0),
        ],
    )
    .unwrap();
    // Option 0 propagates error
    assert_eq!(
        call("AGGREGATE", &[CellValue::number(1.0), CellValue::number(0.0), data.clone()]),
        CellValue::Error(CellError::Div0)
    );
    // Option 2 ignores error: avg = (10+20+30+20)/4 = 20
    assert_eq!(
        call("AGGREGATE", &[CellValue::number(1.0), CellValue::number(2.0), data.clone()]),
        CellValue::number(20.0)
    );
    // MODE.SNGL (13)
    assert_eq!(
        call("AGGREGATE", &[CellValue::number(13.0), CellValue::number(2.0), data.clone()]),
        CellValue::number(20.0)
    );
    // MODE.SNGL (13) uses exact IEEE-754 equality (2.8/0.1 != 28.0)
    let mode_data = CellValue::array(
        4,
        1,
        vec![
            CellValue::number(2.8 / 0.1),
            CellValue::number(28.0),
            CellValue::number(77.0),
            CellValue::number(77.0),
        ],
    )
    .unwrap();
    assert_eq!(
        call("AGGREGATE", &[CellValue::number(13.0), CellValue::number(2.0), mode_data]),
        CellValue::number(77.0)
    );
    // LARGE (14) with k=2 -> 20
    assert_eq!(
        call(
            "AGGREGATE",
            &[CellValue::number(14.0), CellValue::number(2.0), data.clone(), CellValue::number(2.0)]
        ),
        CellValue::number(20.0)
    );
    // PERCENTILE.INC (16) k=0.5 -> 20
    assert_eq!(
        call(
            "AGGREGATE",
            &[CellValue::number(16.0), CellValue::number(2.0), data, CellValue::number(0.5)]
        ),
        CellValue::number(20.0)
    );
}

#[test]
fn matrix_functions_reject_empty_and_non_numeric_cells() {
    let with_empty = CellValue::array(
        2,
        2,
        vec![
            CellValue::number(1.0),
            CellValue::Empty,
            CellValue::number(3.0),
            CellValue::number(4.0),
        ],
    )
    .unwrap();
    let with_text = CellValue::array(
        2,
        2,
        vec![
            CellValue::number(1.0),
            CellValue::Text("x".into()),
            CellValue::number(3.0),
            CellValue::number(4.0),
        ],
    )
    .unwrap();
    let valid = CellValue::array(
        2,
        2,
        vec![
            CellValue::number(1.0),
            CellValue::number(2.0),
            CellValue::number(3.0),
            CellValue::number(4.0),
        ],
    )
    .unwrap();

    assert_eq!(call("MDETERM", std::slice::from_ref(&with_empty)), CellValue::Error(CellError::Value));
    assert_eq!(call("MDETERM", std::slice::from_ref(&with_text)), CellValue::Error(CellError::Value));
    assert_eq!(call("MINVERSE", std::slice::from_ref(&with_empty)), CellValue::Error(CellError::Value));
    assert_eq!(call("MINVERSE", std::slice::from_ref(&with_text)), CellValue::Error(CellError::Value));
    assert_eq!(call("MMULT", &[with_empty, valid.clone()]), CellValue::Error(CellError::Value));
    assert_eq!(call("MMULT", &[valid, with_text]), CellValue::Error(CellError::Value));
}

#[test]
fn average_direct_text_and_vlookup_precedence() {
    // 008: AVERAGE("a", "b") -> #VALUE!
    assert_eq!(
        call("AVERAGE", &[CellValue::Text("a".into()), CellValue::Text("b".into())]),
        CellValue::Error(CellError::Value)
    );
    // Text inside a range is ignored
    let rng = CellValue::array(1, 3, vec![CellValue::number(10.0), CellValue::Text("a".into()), CellValue::number(20.0)]).unwrap();
    assert_eq!(call("AVERAGE", &[rng]), CellValue::number(15.0));

    // 008: VLOOKUP(B1, B1, B1, 3) with B1 empty -> #N/A
    assert_eq!(
        call(
            "VLOOKUP",
            &[
                CellValue::Empty,
                CellValue::Empty,
                CellValue::Empty,
                CellValue::number(3.0),
            ],
        ),
        CellValue::Error(CellError::Na)
    );
    let tbl = CellValue::array(1, 2, vec![CellValue::number(1.0), CellValue::number(42.0)]).unwrap();
    assert_eq!(
        call(
            "VLOOKUP",
            &[CellValue::number(1.0), tbl.clone(), CellValue::number(0.0), CellValue::Bool(false)]
        ),
        CellValue::Error(CellError::Value)
    );
    assert_eq!(
        call(
            "VLOOKUP",
            &[CellValue::number(1.0), tbl, CellValue::number(5.0), CellValue::Bool(false)]
        ),
        CellValue::Error(CellError::Ref)
    );
}
