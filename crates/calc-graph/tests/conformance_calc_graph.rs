#![forbid(unsafe_code)]

use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellError, CellValue, MAX_COLS};

fn key(sheet: usize, row: u32, col: u32) -> CellKey {
    CellKey::new(sheet, CellCoord::new(row, col).unwrap())
}

#[test]
fn diamond_evaluates_each_node_once() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    let b1 = key(0, 1, 2);
    let c1 = key(0, 1, 3);
    let d1 = key(0, 1, 4);

    eng.set_value(a1, CellValue::number(10.0));
    eng.set_formula(b1, "=A1+1").unwrap();
    eng.set_formula(c1, "=A1*2").unwrap();
    eng.set_formula(d1, "=B1+C1").unwrap();

    let report = eng.recalculate();
    assert!(report.cycles.is_empty());
    assert_eq!(eng.get_value(d1), CellValue::Number(31.0));

    eng.reset_eval_counts();
    eng.set_value(a1, CellValue::number(5.0));
    let report = eng.recalculate();
    assert!(report.cycles.is_empty());
    assert_eq!(eng.get_value(d1), CellValue::Number(16.0));
    assert_eq!(eng.eval_count(b1), 1);
    assert_eq!(eng.eval_count(c1), 1);
    assert_eq!(eng.eval_count(d1), 1);
}

#[test]
fn deep_chain_2000_no_stack_overflow() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    eng.set_value(key(0, 1, 1), CellValue::number(1.0));
    for r in 2..=2000u32 {
        eng.set_formula(key(0, r, 1), format!("=A{}+1", r - 1))
            .unwrap();
    }
    let report = eng.recalculate();
    assert!(report.cycles.is_empty());
    assert_eq!(eng.get_value(key(0, 2000, 1)), CellValue::Number(2000.0));
}

#[test]
fn dynamic_ref_rewiring() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    let b1 = key(0, 1, 2);
    let c1 = key(0, 1, 3);
    eng.set_value(a1, CellValue::number(10.0));
    eng.set_value(b1, CellValue::number(99.0));
    eng.set_formula(c1, "=A1").unwrap();
    eng.recalculate();
    assert_eq!(eng.get_value(c1), CellValue::Number(10.0));
    assert!(eng.dependents(a1).contains(&c1));

    eng.set_formula(c1, "=B1").unwrap();
    eng.recalculate();
    assert_eq!(eng.get_value(c1), CellValue::Number(99.0));
    assert!(!eng.dependents(a1).contains(&c1));
    assert!(eng.dependents(b1).contains(&c1));
}

#[test]
fn cycle_detection_and_iterative_mode() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    let b1 = key(0, 1, 2);
    eng.set_formula(a1, "=B1+1").unwrap();
    eng.set_formula(b1, "=A1+1").unwrap();

    let report = eng.recalculate();
    assert_eq!(report.cycles.len(), 2);
    assert!(!report.diagnostics.is_empty());
    assert!(report.diagnostics[0].contains("circular reference"));
    assert_eq!(eng.last_cycles().len(), 2);

    let mut iter_eng = CalcEngine::new(CalcConfig {
        iterative: true,
        max_iter: 100,
        max_change: 1e-6,
    });
    iter_eng.add_sheet("Sheet1").unwrap();
    let x = key(0, 1, 1);
    iter_eng.set_formula(x, "=(A1+4)/2").unwrap();
    let r = iter_eng.recalculate();
    assert!(r.cycles.is_empty());
    match iter_eng.get_value(x) {
        CellValue::Number(v) => assert!((v - 4.0).abs() < 1e-4, "expected ~4.0, got {v}"),
        other => panic!("expected number, got {other:?}"),
    }
}

#[test]
fn volatility_tracking() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    let b1 = key(0, 1, 2);
    let c1 = key(0, 1, 3);
    eng.set_formula(a1, "=RAND()").unwrap();
    eng.set_formula(b1, "=A1").unwrap();
    eng.set_value(c1, CellValue::number(7.0));
    assert!(eng.is_volatile(a1));
    assert!(!eng.is_volatile(c1));
    eng.recalculate();
    eng.reset_eval_counts();
    eng.recalculate_volatile();
    assert_eq!(eng.eval_count(a1), 1);
    assert_eq!(eng.eval_count(b1), 1);
    assert_eq!(eng.eval_count(c1), 0);

    // RANDARRAY must also be tracked as volatile, and recalculate_volatile_with_handler
    // must forward the handler so volatile functions actually re-evaluate.
    let d1 = key(0, 1, 4);
    eng.set_formula(d1, "=RANDARRAY(1,1)").unwrap();
    assert!(eng.is_volatile(d1));

    struct CounterHandler(std::cell::Cell<f64>);
    impl calc_graph::FunctionHandler for CounterHandler {
        fn call(&self, name: &str, _args: &[CellValue]) -> Option<CellValue> {
            if name.eq_ignore_ascii_case("RAND") || name.eq_ignore_ascii_case("RANDARRAY") {
                let next = self.0.get() + 1.0;
                self.0.set(next);
                Some(CellValue::number(next))
            } else {
                None
            }
        }
    }
    let handler = CounterHandler(std::cell::Cell::new(0.0));
    eng.recalculate_volatile_with_handler(&handler);
    let first_a1 = eng.get_value(a1);
    let first_d1 = eng.get_value(d1);
    eng.recalculate_volatile_with_handler(&handler);
    assert_ne!(eng.get_value(a1), first_a1);
    assert_ne!(eng.get_value(d1), first_d1);
}

#[test]
fn dynamic_array_spill_conflict_and_unblock() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    let b1 = key(0, 1, 2);
    let a2 = key(0, 2, 1);
    let b2 = key(0, 2, 2);
    eng.set_value(b1, CellValue::number(999.0));
    eng.set_formula(a1, "={1,2;3,4}").unwrap();
    eng.recalculate();
    assert_eq!(eng.get_value(a1), CellValue::Error(CellError::Spill));
    assert_eq!(eng.get_value(b1), CellValue::Number(999.0));

    eng.set_value(b1, CellValue::Empty);
    eng.recalculate();
    assert_eq!(eng.get_value(a1), CellValue::Number(1.0));
    assert_eq!(eng.get_value(b1), CellValue::Number(2.0));
    assert_eq!(eng.get_value(a2), CellValue::Number(3.0));
    assert_eq!(eng.get_value(b2), CellValue::Number(4.0));

    // Bounds overflow emits #SPILL!
    let edge = key(0, 1, MAX_COLS);
    eng.set_formula(edge, "={1,2}").unwrap();
    eng.recalculate();
    assert_eq!(eng.get_value(edge), CellValue::Error(CellError::Spill));
}

#[test]
fn sum_whole_column_range_without_cache() {
    struct SumHandler;
    impl calc_graph::FunctionHandler for SumHandler {
        fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
            if !name.eq_ignore_ascii_case("SUM") {
                return None;
            }
            let mut total = 0.0;
            fn acc(v: &CellValue, total: &mut f64) {
                match v {
                    CellValue::Number(n) => *total += *n,
                    CellValue::Array { values, .. } => {
                        for item in values {
                            acc(item, total);
                        }
                    }
                    _ => {}
                }
            }
            for a in args {
                acc(a, &mut total);
            }
            Some(CellValue::number(total))
        }
    }

    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    eng.set_value(key(0, 1, 1), CellValue::number(10.0));
    eng.set_value(key(0, 2, 1), CellValue::number(25.0));
    eng.set_value(key(0, 3, 1), CellValue::Text("label".to_owned()));
    eng.set_formula(key(0, 4, 1), "=A1+A2").unwrap();
    eng.set_formula(key(0, 1, 2), "=SUM(A:A)").unwrap();
    let report = eng.recalculate_with_handler(&SumHandler);
    assert!(report.cycles.is_empty());
    assert_eq!(eng.get_value(key(0, 1, 2)), CellValue::Number(70.0));

    // Also works with explicit `$A:$A` and across sheets.
    eng.add_sheet("Data").unwrap();
    eng.set_value(key(1, 1, 1), CellValue::number(5.0));
    eng.set_value(key(1, 100, 1), CellValue::number(15.0));
    eng.set_formula(key(0, 2, 2), "=SUM(Data!$A:$A)").unwrap();
    eng.recalculate_with_handler(&SumHandler);
    assert_eq!(eng.get_value(key(0, 2, 2)), CellValue::Number(20.0));
}

#[test]
fn whole_column_self_cycle_is_reported() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    eng.set_value(key(0, 2, 1), CellValue::number(5.0));
    eng.set_formula(a1, "=SUM(A:A)").unwrap();
    let report = eng.recalculate();
    assert!(
        !report.cycles.is_empty(),
        "expected self-cycle for =SUM(A:A) in A1"
    );
    assert!(report.cycles.contains(&a1));
}

#[test]
fn spill_operator_expands_full_dynamic_array_range() {
    struct SumHandler;
    impl calc_graph::FunctionHandler for SumHandler {
        fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
            if !name.eq_ignore_ascii_case("SUM") {
                return None;
            }
            let mut total = 0.0;
            fn acc(v: &CellValue, total: &mut f64) {
                match v {
                    CellValue::Number(n) => *total += *n,
                    CellValue::Array { values, .. } => {
                        for item in values {
                            acc(item, total);
                        }
                    }
                    _ => {}
                }
            }
            for a in args {
                acc(a, &mut total);
            }
            Some(CellValue::number(total))
        }
    }

    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    let d1 = key(0, 1, 4);
    let f1 = key(0, 1, 6);
    eng.set_formula(d1, "={1,2;3,4}").unwrap();
    eng.set_formula(f1, "=SUM(D1#)").unwrap();
    let report = eng.recalculate_with_handler(&SumHandler);
    assert!(report.cycles.is_empty());
    assert_eq!(eng.get_value(f1), CellValue::Number(10.0));
}

#[test]
fn indirect_r1c1_offset_range_and_empty_cell_ref_parity() {
    let mut eng = CalcEngine::new(CalcConfig::default());
    eng.add_sheet("Sheet1").unwrap();
    eng.set_value(key(0, 1, 1), CellValue::number(11.0));
    eng.set_value(key(0, 1, 2), CellValue::number(22.0));
    eng.set_value(key(0, 2, 1), CellValue::number(33.0));
    eng.set_value(key(0, 2, 2), CellValue::number(44.0));

    // Regression #9: INDIRECT("R1C1", FALSE) resolves R1C1.
    let c1 = key(0, 1, 3);
    eng.set_formula(c1, "=INDIRECT(\"R1C1\",FALSE)").unwrap();

    // Regression #10: OFFSET accepts a range as its first argument.
    let d1 = key(0, 1, 4);
    eng.set_formula(d1, "=OFFSET(A1:B2,0,0)").unwrap();

    // Regression #11: formula referencing an empty cell evaluates to 0 (matches Studio & Excel).
    let f1 = key(0, 1, 6);
    eng.set_formula(f1, "=Z99").unwrap();

    eng.recalculate();
    assert_eq!(eng.get_value(c1), CellValue::Number(11.0));
    assert_eq!(eng.get_value(d1), CellValue::Number(11.0));
    assert_eq!(eng.get_value(key(0, 1, 5)), CellValue::Number(22.0));
    assert_eq!(eng.get_value(key(0, 2, 4)), CellValue::Number(33.0));
    assert_eq!(eng.get_value(key(0, 2, 5)), CellValue::Number(44.0));
    assert_eq!(eng.get_value(f1), CellValue::Number(0.0));
}

#[test]
fn wave4_row_col_arrays_isref_indirect_and_whole_row_refs() {
    use engine_core::{CellRange1, Col1, NamedRange, Row1, TableDef};

    struct SumHandler;
    impl calc_graph::FunctionHandler for SumHandler {
        fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
            if !name.eq_ignore_ascii_case("SUM") {
                return None;
            }
            let mut total = 0.0;
            fn acc(v: &CellValue, total: &mut f64) {
                match v {
                    CellValue::Number(n) => *total += *n,
                    CellValue::Array { values, .. } => {
                        for item in values {
                            acc(item, total);
                        }
                    }
                    _ => {}
                }
            }
            for a in args {
                acc(a, &mut total);
            }
            Some(CellValue::number(total))
        }
    }

    let mut eng = CalcEngine::new(CalcConfig::default());
    let s0 = eng.add_sheet("Sheet1").unwrap();
    let s_bang = eng.add_sheet("Sales!Q1").unwrap();
    eng.set_value(key(s0, 1, 1), CellValue::number(10.0));
    eng.set_value(key(s0, 1, 2), CellValue::number(20.0));
    eng.set_value(key(s0, 1, 3), CellValue::number(30.0));
    eng.set_value(key(s0, 2, 1), CellValue::number(40.0));
    eng.set_value(key(s_bang, 1, 1), CellValue::number(77.0));

    eng.define_name(NamedRange {
        name: "MyRange".into(),
        scope_sheet: None,
        refers_to: "=Sheet1!$A$1:$A$3".into(),
    })
    .unwrap();
    eng.define_name(NamedRange {
        name: "TaxRate".into(),
        scope_sheet: None,
        refers_to: "=0.2".into(),
    })
    .unwrap();
    eng.register_table(TableDef {
        name: "Tbl".into(),
        sheet: s0,
        range: CellRange1::new(
            Row1::new(1).unwrap(),
            Col1::new(1).unwrap(),
            Row1::new(2).unwrap(),
            Col1::new(2).unwrap(),
        ),
        columns: vec!["A".into(), "B".into()],
        header_row_count: 1,
        totals_row_count: 0,
    });

    // ROW(A1:A5) spills [1;2;3;4;5] into E2:E6; COLUMN(A1:C1) spills [1,2,3] into G2:I2.
    eng.set_formula(key(s0, 2, 5), "=ROW(A1:A5)").unwrap();
    eng.set_formula(key(s0, 2, 7), "=COLUMN(A1:C1)").unwrap();

    // Put summary/check formulas in column K (row >= 3) so row 1 and column A stay clean.
    eng.set_formula(key(s0, 3, 11), "=SUM(1:1)").unwrap();
    eng.set_formula(key(s0, 4, 11), "=SUM($1:$1)").unwrap();
    eng.set_formula(key(s0, 5, 11), "=SUM(Sheet1!1:1)").unwrap();

    // INDIRECT with quoted sheet containing '!', whole-row, whole-col, named range, structured ref
    eng.set_formula(key(s0, 6, 11), "=INDIRECT(\"'Sales!Q1'!A1\")").unwrap();
    eng.set_formula(key(s0, 7, 11), "=SUM(INDIRECT(\"1:1\"))").unwrap();
    eng.set_formula(key(s0, 8, 11), "=SUM(INDIRECT(\"A:A\"))").unwrap();
    eng.set_formula(key(s0, 9, 11), "=SUM(INDIRECT(\"MyRange\"))").unwrap();
    eng.set_formula(key(s0, 10, 11), "=SUM(INDIRECT(\"Tbl[A]\"))").unwrap();

    // ISREF for named ranges, INDIRECT, OFFSET, non-refs
    eng.set_formula(key(s0, 11, 11), "=ISREF(MyRange)").unwrap();
    eng.set_formula(key(s0, 12, 11), "=ISREF(TaxRate)").unwrap();
    eng.set_formula(key(s0, 13, 11), "=ISREF(INDIRECT(\"A1\"))").unwrap();
    eng.set_formula(key(s0, 14, 11), "=ISREF(INDIRECT(\"bad ref!!\"))").unwrap();
    eng.set_formula(key(s0, 15, 11), "=ISREF(OFFSET(A1,1,0))").unwrap();
    eng.set_formula(key(s0, 16, 11), "=ISREF(OFFSET(A1,-1,0))").unwrap();

    let r = eng.recalculate_with_handler(&SumHandler);
    assert!(r.cycles.is_empty());

    // ROW(A1:A5) = [1;2;3;4;5]
    for i in 1..=5u32 {
        assert_eq!(eng.get_value(key(s0, i + 1, 5)), CellValue::Number(f64::from(i)));
    }
    // COLUMN(A1:C1) = [1,2,3]
    for j in 1..=3u32 {
        assert_eq!(eng.get_value(key(s0, 2, 6 + j)), CellValue::Number(f64::from(j)));
    }
    // Whole-row sums: row 1 has A1=10 + B1=20 + C1=30 = 60
    assert_eq!(eng.get_value(key(s0, 3, 11)), CellValue::Number(60.0));
    assert_eq!(eng.get_value(key(s0, 4, 11)), CellValue::Number(60.0));
    assert_eq!(eng.get_value(key(s0, 5, 11)), CellValue::Number(60.0));
    // INDIRECT("'Sales!Q1'!A1")
    assert_eq!(eng.get_value(key(s0, 6, 11)), CellValue::Number(77.0));
    // SUM(INDIRECT("1:1")) = 60
    assert_eq!(eng.get_value(key(s0, 7, 11)), CellValue::Number(60.0));
    // SUM(INDIRECT("A:A")) = A1(10) + A2(40) = 50
    assert_eq!(eng.get_value(key(s0, 8, 11)), CellValue::Number(50.0));
    // SUM(INDIRECT("MyRange")) = A1(10) + A2(40) = 50
    assert_eq!(eng.get_value(key(s0, 9, 11)), CellValue::Number(50.0));
    // SUM(INDIRECT("Tbl[A]")) = A2(40)
    assert_eq!(eng.get_value(key(s0, 10, 11)), CellValue::Number(40.0));
    // ISREF assertions
    assert_eq!(eng.get_value(key(s0, 11, 11)), CellValue::Bool(true));
    assert_eq!(eng.get_value(key(s0, 12, 11)), CellValue::Bool(false));
    assert_eq!(eng.get_value(key(s0, 13, 11)), CellValue::Bool(true));
    assert_eq!(eng.get_value(key(s0, 14, 11)), CellValue::Bool(false));
    assert_eq!(eng.get_value(key(s0, 15, 11)), CellValue::Bool(true));
    assert_eq!(eng.get_value(key(s0, 16, 11)), CellValue::Bool(false));

    // Whole-row self-cycle is detected when iterative == false.
    let mut cyc = CalcEngine::new(CalcConfig::default());
    cyc.add_sheet("Sheet1").unwrap();
    let a1 = key(0, 1, 1);
    cyc.set_formula(a1, "=SUM(1:1)").unwrap();
    let cyc_report = cyc.recalculate();
    assert!(cyc_report.cycles.contains(&a1));
    assert!(!cyc_report.diagnostics.is_empty());
}
