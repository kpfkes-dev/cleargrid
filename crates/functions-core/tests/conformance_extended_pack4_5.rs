use calc_graph::FunctionHandler;
use engine_core::{CellError, CellValue};
use functions_core::{eval_with_core_functions, CoreFunctions};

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
fn pack4_bessel_complex_bases_matrix_and_bonds() {
    assert_num("=BESSELY(2.5,1)", 0.145_918_138, 1e-3);
    assert_num("=BESSELK(1.5,1)", 0.277_387_804, 1e-3);

    assert_eq!(eval_with_core_functions("=IMDIV(\"4+2i\",\"1+i\")"), CellValue::Text("3-i".into()));
    assert_eq!(eval_with_core_functions("=IMPOWER(\"1+i\",2)"), CellValue::Text("2i".into()));
    assert_eq!(eval_with_core_functions("=IMEXP(\"0\")"), CellValue::Text("1".into()));
    assert_num("=IMREAL(IMSQRT(\"4\"))", 2.0, 1e-9);
    assert_num("=IMREAL(IMLN(\"1\"))", 0.0, 1e-9);
    assert_num("=IMREAL(IMCOS(\"0\"))", 1.0, 1e-9);

    assert_eq!(eval_with_core_functions("=BIN2OCT(\"1010\")"), CellValue::Text("12".into()));
    assert_eq!(eval_with_core_functions("=BIN2HEX(\"11111111\")"), CellValue::Text("FF".into()));
    assert_num("=OCT2DEC(\"17\")", 15.0, 1e-9);
    assert_eq!(eval_with_core_functions("=DEC2OCT(15)"), CellValue::Text("17".into()));
    assert_eq!(eval_with_core_functions("=HEX2BIN(\"A\")"), CellValue::Text("1010".into()));
    assert_eq!(eval_with_core_functions("=HEX2OCT(\"F\")"), CellValue::Text("17".into()));

    assert_num("=COMBIN(5,2)", 10.0, 1e-9);
    assert_num("=CEILING.MATH(4.2,1)", 5.0, 1e-9);
    assert_num("=FLOOR.MATH(4.8,1)", 4.0, 1e-9);
    assert_num("=MDETERM({1,2;3,4})", -2.0, 1e-9);
    assert_num("=SUMPRODUCT({1,2,3},{4,5,6})", 32.0, 1e-9);
    assert_eq!(eval_with_core_functions("=MUNIT(2)"), CellValue::Array {
        rows: 2,
        cols: 2,
        values: vec![
            CellValue::Number(1.0), CellValue::Number(0.0),
            CellValue::Number(0.0), CellValue::Number(1.0),
        ],
    });

    // Bond / Coupon / Financial (exact calendar check, 0-day tolerance)
    assert_num("=COUPNUM(DATE(2023,3,15),DATE(2024,12,31),2,0)", 4.0, 0.0);
    assert_num("=COUPPCD(DATE(2023,3,15),DATE(2024,12,31),2,1)", 44926.0, 0.0); // 2022-12-31
    assert_num("=COUPNCD(DATE(2023,3,15),DATE(2024,12,31),2,1)", 45107.0, 0.0); // 2023-06-30
    assert_num("=COUPDAYS(DATE(2023,3,15),DATE(2024,12,31),2,0)", 180.0, 0.0);
    assert_num("=COUPDAYS(DATE(2023,3,15),DATE(2024,12,31),2,1)", 181.0, 0.0);
    assert_num("=COUPDAYS(DATE(2023,3,15),DATE(2024,12,31),2,2)", 180.0, 0.0);
    assert_num("=COUPDAYS(DATE(2023,3,15),DATE(2024,12,31),2,3)", 182.5, 0.0);
    assert_num("=COUPDAYS(DATE(2023,3,15),DATE(2024,12,31),2,4)", 180.0, 0.0);
    assert_num("=COUPDAYBS(DATE(2023,3,15),DATE(2024,12,31),2,0)", 75.0, 0.0);
    assert_num("=COUPDAYBS(DATE(2023,3,15),DATE(2024,12,31),2,1)", 74.0, 0.0);
    assert_num("=COUPDAYBS(DATE(2023,3,15),DATE(2024,12,31),2,4)", 75.0, 0.0);
    assert_num("=COUPDAYSNC(DATE(2023,3,15),DATE(2024,12,31),2,0)", 105.0, 0.0);
    assert_num("=COUPDAYSNC(DATE(2023,3,15),DATE(2024,12,31),2,1)", 107.0, 0.0);
    assert_num("=COUPDAYSNC(DATE(2023,3,15),DATE(2024,12,31),2,4)", 105.0, 0.0);
    assert_eq!(eval_with_core_functions("=YEARFRAC(-1,10,0)"), CellValue::Error(CellError::Num));
    assert_eq!(eval_with_core_functions("=YEARFRAC(10,20,9)"), CellValue::Error(CellError::Num));
    assert_eq!(eval_with_core_functions("=COUPDAYS(-1,100,2,0)"), CellValue::Error(CellError::Num));
    assert_num("=DISC(44000,44180,98,100,2)", 0.04, 1e-6);
    assert_num("=PRICEDISC(44000,44180,0.04,100,2)", 98.0, 1e-6);
    assert_num("=TBILLEQ(44000,44090,0.05)", 0.051_336_19, 1e-5);
    assert_num("=PRICE(44000,45826,0.06,0.06,100,2,3)", 100.0, 1e-2);
    assert_num("=YIELD(44000,45826,0.06,100,100,2,3)", 0.06, 1e-3);
    assert_num("=DURATION(44000,45826,0.06,0.06,2,3)", 4.39, 0.1);
    assert_num("=XNPV(0.1,{-1000,1100},{44000,44365})", 0.0, 1e-6);
    assert_num("=XIRR({-1000,1100},{44000,44365})", 0.1, 1e-4);
    assert_num("=DATEVALUE(\"2020-01-01\")", 43831.0, 1.0);
    assert_num("=TIMEVALUE(\"12:00:00\")", 0.5, 1e-9);
    assert_eq!(eval_with_core_functions("=TEXT(0.1+0.2,\"General\")"), CellValue::Text("0.3".into()));
    assert_eq!(eval_with_core_functions("=TEXT(1234.567,\"#,##0.00\")"), CellValue::Text("1,234.57".into()));
    assert_eq!(eval_with_core_functions("=TEXT(0.125,\"0.00%\")"), CellValue::Text("12.50%".into()));
    assert_eq!(eval_with_core_functions("=TEXT(46380,\"yyyy-mm-dd\")"), CellValue::Text("2026-12-24".into()));
    assert_eq!(eval_with_core_functions("=TEXT(-5,\"[Green]0;[Red](0)\")"), CellValue::Text("(5)".into()));
    assert_eq!(eval_with_core_functions("=ISODD(3)"), CellValue::Bool(true));
    assert_eq!(eval_with_core_functions("=ISEVEN(4)"), CellValue::Bool(true));

    // Exact ECMA-376 DAYS360: US (NASD) 30U/360 and European 30E/360
    assert_num("=DAYS360(DATE(2023,1,31),DATE(2023,2,28),FALSE)", 28.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,2,28),DATE(2023,3,1),FALSE)", 1.0, 1e-9);
    assert_num("=DAYS360(DATE(2024,2,28),DATE(2024,3,1),FALSE)", 3.0, 1e-9);
    assert_num("=DAYS360(DATE(2024,2,29),DATE(2024,3,1),FALSE)", 1.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,2,28),DATE(2024,2,29),FALSE)", 360.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,1,15),DATE(2023,3,31),FALSE)", 76.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,1,15),DATE(2023,3,31),TRUE)", 75.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,1,31),DATE(2023,3,31),FALSE)", 60.0, 1e-9);
    assert_num("=DAYS360(DATE(2023,3,31),DATE(2023,2,28),TRUE)", -32.0, 1e-9);
    assert_num("=DAYS360(DATE(2024,2,29),DATE(2024,3,31),FALSE)", 30.0, 1e-9);
    assert_eq!(eval_with_core_functions("=DAYS360(-1,10)"), CellValue::Error(CellError::Num));

    // Additional bond / matrix coverage
    assert_num("=MDURATION(44000,45826,0.06,0.06,2,3)", 4.26, 0.1);
    assert_num("=INTRATE(44000,44180,98,100,2)", 0.0408163265, 1e-6);
    assert_num("=RECEIVED(44000,44180,98,0.04,2)", 100.0, 1e-6);
    assert_num("=ACCRINTM(DATE(2023,1,1),DATE(2023,7,1),0.06,1000,0)", 30.0, 1e-6);
    assert_eq!(eval_with_core_functions("=BESSELY(0,1)"), CellValue::Error(CellError::Num));
    assert_eq!(eval_with_core_functions("=BESSELK(-1,1)"), CellValue::Error(CellError::Num));
    assert_eq!(
        eval_with_core_functions("=MMULT({1,2;3,4},{2,0;1,2})"),
        CellValue::Array {
            rows: 2,
            cols: 2,
            values: vec![
                CellValue::Number(4.0), CellValue::Number(4.0),
                CellValue::Number(10.0), CellValue::Number(8.0),
            ],
        }
    );
    match eval_with_core_functions("=MINVERSE({1,2;3,4})") {
        CellValue::Array { rows: 2, cols: 2, values } => {
            let expected = [-2.0, 1.0, 1.5, -0.5];
            for (v, e) in values.iter().zip(expected) {
                match v {
                    CellValue::Number(n) => assert!((n - e).abs() < 1e-12, "MINVERSE: expected {e}, got {n}"),
                    other => panic!("MINVERSE: expected number {e}, got {other:?}"),
                }
            }
        }
        other => panic!("MINVERSE: expected 2x2 array, got {other:?}"),
    }
    assert_eq!(eval_with_core_functions("=MINVERSE({1,2;2,4})"), CellValue::Error(CellError::Num));
    assert_eq!(eval_with_core_functions("=MMULT({1,2},{1,2})"), CellValue::Error(CellError::Value));
}

#[test]
fn pack5_stats_distributions_arrays_and_sandbox() {
    assert_num("=SLOPE({3,5,7},{1,2,3})", 2.0, 1e-9);
    assert_num("=INTERCEPT({3,5,7},{1,2,3})", 1.0, 1e-9);
    assert_num("=RSQ({3,5,7},{1,2,3})", 1.0, 1e-9);
    assert_num("=CORREL({1,2,3},{2,4,6})", 1.0, 1e-9);
    assert_num("=FORECAST.LINEAR(4,{3,5,7},{1,2,3})", 9.0, 1e-9);
    assert_num("=GAMMA(5)", 24.0, 1e-6);
    assert_num("=CHISQ.DIST(5.991,2,TRUE)", 0.95, 1e-3);
    assert_num("=T.DIST(0,10,TRUE)", 0.5, 1e-6);
    assert_num("=T.INV.2T(0.05,1000)", 1.962, 1e-2);
    assert_num("=BETA.DIST(0.5,2,2,TRUE)", 0.5, 1e-6);
    assert_num("=F.DIST(1,5,5,TRUE)", 0.5, 1e-4);
    assert_num("=FORECAST(4,{3,5,7},{1,2,3})", 9.0, 1e-9);
    assert_num("=INDEX(LINEST({3,5,7},{1,2,3}),1,1)", 2.0, 1e-9);
    assert_num("=INDEX(LINEST({3,5,7},{1,2,3}),1,2)", 1.0, 1e-9);
    assert_num("=CONFIDENCE.NORM(0.05,2.5,100)", 0.49, 1e-2);
    assert_num("=NORMSDIST(0)", 0.5, 1e-6);
    assert_num("=NORMSINV(0.5)", 0.0, 1e-6);

    assert_eq!(eval_with_core_functions("=ADDRESS(2,3)"), CellValue::Text("$C$2".into()));
    assert_eq!(eval_with_core_functions("=CHOOSE(2,\"a\",\"b\",\"c\")"), CellValue::Text("b".into()));
    assert_eq!(eval_with_core_functions("=ENCODEURL(\"a b&c\")"), CellValue::Text("a%20b%26c".into()));
    assert_eq!(
        eval_with_core_functions("=FILTERXML(\"<r><i>42</i></r>\",\"//i\")"),
        CellValue::number(42.0)
    );
    // Network functions fail closed in sandbox.
    assert_eq!(
        eval_with_core_functions("=WEBSERVICE(\"https://example.com\")"),
        CellValue::Error(CellError::Calc)
    );
    assert_eq!(
        eval_with_core_functions("=IMPORTCSV(\"https://example.com/a.csv\")"),
        CellValue::Error(CellError::Calc)
    );

    // Array shaping
    assert_eq!(
        eval_with_core_functions("=WRAPROWS({1,2,3,4},2)"),
        CellValue::Array {
            rows: 2,
            cols: 2,
            values: vec![
                CellValue::Number(1.0), CellValue::Number(2.0),
                CellValue::Number(3.0), CellValue::Number(4.0),
            ],
        }
    );
    let f = CoreFunctions;
    assert_eq!(
        f.call("CHOOSEROWS", &[CellValue::Array {
            rows: 3,
            cols: 1,
            values: vec![CellValue::Number(10.0), CellValue::Number(20.0), CellValue::Number(30.0)],
        }, CellValue::Number(-1.0)]),
        Some(CellValue::Array { rows: 1, cols: 1, values: vec![CellValue::Number(30.0)] })
    );
}

#[test]
fn nested_let_lambda_and_eta_groupby() {
    assert_num("=1+LET(x,2,x*3)", 7.0, 1e-9);
    assert_num("=10+LAMBDA(x,x*2)(4)", 18.0, 1e-9);
    assert_num("=LET(a,2,b,LET(c,3,c+1),a*b)", 8.0, 1e-9);

    // Eta-reduced and LAMBDA-wrapped GROUPBY aggregation
    assert_eq!(
        eval_with_core_functions("=GROUPBY({\"A\";\"B\";\"A\"},{10;5;20},SUM)"),
        CellValue::Array {
            rows: 3,
            cols: 2,
            values: vec![
                CellValue::Text("A".into()), CellValue::Number(30.0),
                CellValue::Text("B".into()), CellValue::Number(5.0),
                CellValue::Text("Total".into()), CellValue::Number(35.0),
            ],
        }
    );
    assert_eq!(
        eval_with_core_functions("=GROUPBY({\"A\";\"B\";\"A\"},{10;5;20},LAMBDA(x,AVERAGE(x)))"),
        CellValue::Array {
            rows: 3,
            cols: 2,
            values: vec![
                CellValue::Text("A".into()), CellValue::Number(15.0),
                CellValue::Text("B".into()), CellValue::Number(5.0),
                CellValue::Text("Total".into()), CellValue::Number(35.0 / 3.0),
            ],
        }
    );
    assert_eq!(
        eval_with_core_functions("=PIVOTBY({\"A\";\"B\";\"A\"},{\"X\";\"X\";\"Y\"},{10;5;20},SUM)"),
        CellValue::Array {
            rows: 4,
            cols: 4,
            values: vec![
                CellValue::Text("".into()), CellValue::Text("X".into()), CellValue::Text("Y".into()), CellValue::Text("Total".into()),
                CellValue::Text("A".into()), CellValue::Number(10.0), CellValue::Number(20.0), CellValue::Number(30.0),
                CellValue::Text("B".into()), CellValue::Number(5.0), CellValue::Text("".into()), CellValue::Number(5.0),
                CellValue::Text("Total".into()), CellValue::Number(15.0), CellValue::Number(20.0), CellValue::Number(35.0),
            ],
        }
    );

    // Real LAMBDA higher-order array functions
    assert_eq!(
        eval_with_core_functions("=MAP({1,2,3},LAMBDA(x,x*2))"),
        CellValue::Array {
            rows: 1,
            cols: 3,
            values: vec![CellValue::Number(2.0), CellValue::Number(4.0), CellValue::Number(6.0)],
        }
    );
    assert_num("=REDUCE(0,{1,2,3,4},LAMBDA(a,b,a+b))", 10.0, 0.0);
    assert_eq!(
        eval_with_core_functions("=SCAN(0,{1,2,3},LAMBDA(a,b,a+b))"),
        CellValue::Array {
            rows: 1,
            cols: 3,
            values: vec![CellValue::Number(1.0), CellValue::Number(3.0), CellValue::Number(6.0)],
        }
    );
    assert_eq!(
        eval_with_core_functions("=BYROW({1,2;3,4},LAMBDA(r,SUM(r)))"),
        CellValue::Array {
            rows: 2,
            cols: 1,
            values: vec![CellValue::Number(3.0), CellValue::Number(7.0)],
        }
    );
    assert_eq!(
        eval_with_core_functions("=BYCOL({1,2;3,4},LAMBDA(c,SUM(c)))"),
        CellValue::Array {
            rows: 1,
            cols: 2,
            values: vec![CellValue::Number(4.0), CellValue::Number(6.0)],
        }
    );
    assert_eq!(
        eval_with_core_functions("=MAKEARRAY(2,2,LAMBDA(r,c,r*10+c))"),
        CellValue::Array {
            rows: 2,
            cols: 2,
            values: vec![
                CellValue::Number(11.0), CellValue::Number(12.0),
                CellValue::Number(21.0), CellValue::Number(22.0),
            ],
        }
    );
}

#[test]
fn live_sheet_context_and_runtime_clock_rng() {
    use calc_graph::{eval_expr, EvalContext};
    use engine_core::CellCoord;
    use formula_parser::parse_formula;
    use functions_core::helpers::set_deterministic_mode;

    struct LiveCtx {
        cur: CellCoord,
    }
    impl EvalContext for LiveCtx {
        fn active_sheet(&self) -> usize { 0 }
        fn find_sheet(&self, name: &str) -> Option<usize> {
            if name.eq_ignore_ascii_case("Sheet1") { Some(0) } else { None }
        }
        fn current_cell(&self) -> Option<CellCoord> { Some(self.cur) }
        fn get_cell(&self, _sheet: usize, coord: CellCoord) -> CellValue {
            match (coord.row.get(), coord.col.get()) {
                (1, 1) => CellValue::Number(10.0),
                (2, 3) => CellValue::Number(42.0),
                _ => CellValue::Empty,
            }
        }
        fn get_cell_formula(&self, _sheet: usize, coord: CellCoord) -> Option<String> {
            if coord.row.get() == 2 && coord.col.get() == 3 { Some("=A1+32".into()) } else { None }
        }
        fn call_function(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
            CoreFunctions.call(name, args)
        }
    }

    let ctx = LiveCtx { cur: CellCoord::new(5, 3).unwrap() };
    let eval = |f: &str| eval_expr(&parse_formula(f).unwrap(), &ctx);

    assert_eq!(eval("=ROW()"), CellValue::Number(5.0));
    assert_eq!(eval("=COLUMN()"), CellValue::Number(3.0));
    assert_eq!(eval("=ROW(C2)"), CellValue::Number(2.0));
    assert_eq!(eval("=COLUMN(C2)"), CellValue::Number(3.0));
    assert_eq!(eval("=ISREF(A1)"), CellValue::Bool(true));
    assert_eq!(eval("=ISREF(5)"), CellValue::Bool(false));
    assert_eq!(eval("=ISFORMULA(C2)"), CellValue::Bool(true));
    assert_eq!(eval("=ISFORMULA(A1)"), CellValue::Bool(false));
    assert_eq!(eval("=FORMULATEXT(C2)"), CellValue::Text("=A1+32".into()));
    assert_eq!(eval("=FORMULATEXT(A1)"), CellValue::Error(CellError::Na));
    assert_eq!(eval("=INDIRECT(\"C2\")"), CellValue::Number(42.0));
    assert_eq!(eval("=INDIRECT(\"Sheet1!A1\")"), CellValue::Number(10.0));
    assert_eq!(eval("=OFFSET(A1,1,2)"), CellValue::Number(42.0));
    assert_eq!(eval("=OFFSET(A1,-1,0)"), CellValue::Error(CellError::Ref));

    // Deterministic mode for tests/oracle
    set_deterministic_mode(true);
    assert_eq!(eval_with_core_functions("=TODAY()"), CellValue::Number(46_380.0));
    assert_eq!(eval_with_core_functions("=RAND()"), CellValue::Number(0.5));

    // Runtime mode uses real system clock and PRNG
    set_deterministic_mode(false);
    match eval_with_core_functions("=TODAY()") {
        CellValue::Number(d) => assert!(d > 45_000.0 && d < 60_000.0, "unexpected TODAY()={d}"),
        other => panic!("expected number from TODAY(), got {other:?}"),
    }
    let r1 = match eval_with_core_functions("=RAND()") {
        CellValue::Number(n) => n,
        other => panic!("expected number from RAND(), got {other:?}"),
    };
    let r2 = match eval_with_core_functions("=RAND()") {
        CellValue::Number(n) => n,
        other => panic!("expected number from RAND(), got {other:?}"),
    };
    assert!((0.0..1.0).contains(&r1) && (0.0..1.0).contains(&r2));
    assert!((r1 - r2).abs() > 0.0, "runtime RAND() must advance PRNG");
}

#[test]
fn ifs_wildcards_and_mismatched_range_sizes() {
    // Regression #5: wildcard criteria (*, ?, ~*, ~?, ~~) in COUNTIFS/SUMIFS/AVERAGEIFS.
    let texts = CellValue::array(
        2,
        1,
        vec![CellValue::Text("alpha".into()), CellValue::Text("beta".into())],
    )
    .unwrap();
    assert_eq!(
        CoreFunctions.call("COUNTIFS", &[texts, CellValue::Text("a*".into())]),
        Some(CellValue::Number(1.0))
    );
    let star_texts = CellValue::array(
        2,
        1,
        vec![CellValue::Text("a*".into()), CellValue::Text("abc".into())],
    )
    .unwrap();
    let vals = CellValue::array(2, 1, vec![CellValue::Number(10.0), CellValue::Number(20.0)]).unwrap();
    assert_eq!(
        CoreFunctions.call("COUNTIFS", &[star_texts.clone(), CellValue::Text("a~*".into())]),
        Some(CellValue::Number(1.0))
    );
    assert_eq!(
        CoreFunctions.call("SUMIFS", &[vals.clone(), star_texts.clone(), CellValue::Text("a~*".into())]),
        Some(CellValue::Number(10.0))
    );
    assert_eq!(
        CoreFunctions.call("AVERAGEIFS", &[vals.clone(), star_texts, CellValue::Text("a*".into())]),
        Some(CellValue::Number(15.0))
    );

    // Regression #6: mismatched range shapes return #VALUE!
    let short = CellValue::array(1, 1, vec![CellValue::Number(1.0)]).unwrap();
    assert_eq!(
        CoreFunctions.call("SUMIFS", &[vals.clone(), short.clone(), CellValue::Number(1.0)]),
        Some(CellValue::Error(CellError::Value))
    );
    assert_eq!(
        CoreFunctions.call("AVERAGEIFS", &[vals.clone(), short.clone(), CellValue::Number(1.0)]),
        Some(CellValue::Error(CellError::Value))
    );
    assert_eq!(
        CoreFunctions.call("COUNTIFS", &[vals, CellValue::Number(1.0), short, CellValue::Number(1.0)]),
        Some(CellValue::Error(CellError::Value))
    );
}
