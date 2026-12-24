use std::time::Instant;

use analytics_solver::{goal_seek, solve_lp_simplex};
use calc_graph::eval_standalone_formula;
use engine_core::{parse_error_code, CellValue};
use formula_parser::parse_formula;
use functions_core::eval_with_core_functions;
use legacy_formats::{decode_xlsb_id, infer_csv_value, parse_csv_line};
use ui_grid::AxisLayout;
use xlsx_io::{check_zip_bomb, inflate_raw, validate_xml_safety, validate_zip_path, ZipLimits};

#[test]
fn stress_100k_csv_parse_and_type_inference() {
    let row = "12345,\"Acme, Corp\",true,98765.4321,2026-12-24\n";
    let mut csv = String::with_capacity(row.len() * 100_000);
    for _ in 0..100_000 {
        csv.push_str(row);
    }

    let t0 = Instant::now();
    let mut parsed_rows = 0usize;
    let mut parsed_fields = 0usize;
    for line in csv.lines() {
        let fields = parse_csv_line(line, ',');
        parsed_fields += fields.len();
        for f in &fields {
            let _ = infer_csv_value(f);
        }
        parsed_rows += 1;
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[bench] 100k-row CSV parse+infer: {elapsed_ms:.2} ms ({parsed_rows} rows, {parsed_fields} fields)");

    assert_eq!(parsed_rows, 100_000);
    assert_eq!(parsed_fields, 500_000);
    // In debug builds allow generous headroom; release mode targets < 500 ms.
    if cfg!(not(debug_assertions)) {
        assert!(elapsed_ms < 500.0, "100k CSV exceeded 500ms budget: {elapsed_ms:.2}ms");
    }
}

#[test]
fn fuzz_adversarial_inputs_never_panic() {
    let bad_formulas = [
        "",
        "=",
        "=((((((((((",
        "=))))))))))",
        "=\"unclosed string",
        "=1/0",
        "=9999999999999999999999999999^999",
        "=SUM(A1:A1048576",
        "=UNKNOWN_FN(1,2,3)",
        "=+ - * / ^ &",
        "=1 + #REF! + #DIV/0!",
        "={1,2;3}",
        "={}",
        "=A1:B2:C3:D4",
        "=1e308*1e308",
    ];
    for f in bad_formulas {
        let _ = parse_formula(f);
        let _ = eval_standalone_formula(f);
        let _ = eval_with_core_functions(f);
    }

    // All 9 canonical error codes round-trip
    let codes = [
        "#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!",
    ];
    for c in codes {
        assert_eq!(parse_error_code(c).map(|e| e.as_str()), Some(c));
    }

    // IEEE-754 invariants
    assert_eq!(CellValue::number(-0.0), CellValue::Number(0.0));
    assert!(matches!(CellValue::number(f64::NAN), CellValue::Error(_)));
    assert!(matches!(CellValue::number(f64::INFINITY), CellValue::Error(_)));
    assert!(matches!(CellValue::number(f64::NEG_INFINITY), CellValue::Error(_)));

    // Security guards & corrupt DEFLATE
    assert!(validate_zip_path("../etc/passwd").is_err());
    assert!(validate_zip_path("xl/../../evil.xml").is_err());
    assert!(validate_xml_safety("<!DOCTYPE foo [<!ENTITY x SYSTEM \"file:///etc/passwd\">]>").is_err());
    assert!(check_zip_bomb(10, 100_000_000, 0, 0, &ZipLimits::default()).is_err());
    assert!(inflate_raw(&[], 1024).is_err());
    assert!(inflate_raw(&[0xFF, 0xFF, 0xFF, 0xFF], 1024).is_err());
    assert!(inflate_raw(&[0x00, 0x05, 0x00, 0x00, 0x00], 1024).is_err());

    // Malformed XLSB VLQ & CSV
    let _ = decode_xlsb_id(&[]);
    let _ = decode_xlsb_id(&[0xFF, 0xFF, 0xFF, 0xFF]);
    let _ = parse_csv_line("\"unclosed,\"quote", ',');

    // Degenerate solver & goal seek
    assert!(goal_seek(|_| f64::NAN, 0.0, 1.0, 1e-7, 20).is_err());
    assert!(goal_seek(|_| 42.0, 0.0, 1.0, 1e-7, 20).is_err());
    assert!(solve_lp_simplex(&[1.0], &[vec![1.0, 2.0]], &[1.0]).is_err());
    assert!(solve_lp_simplex(&[1.0], &[], &[]).is_err());
}

#[test]
fn stress_million_row_virtual_viewport() {
    let mut rows = AxisLayout::new(1_048_576, 20);
    for i in (1..=5000).step_by(10) {
        rows.set_size(i, if i % 20 == 0 { 0 } else { 32 });
    }
    let t0 = Instant::now();
    let mut hits = 0usize;
    for s in (0..20_000_000u64).step_by(20_000) {
        if rows.visible_range(s, 800).is_some() {
            hits += 1;
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[bench] 1,000 viewport queries over 1M rows w/ 500 overrides: {elapsed_ms:.2} ms ({hits} hits)");
    assert_eq!(hits, 1000);
}
