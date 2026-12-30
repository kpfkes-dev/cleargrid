#![forbid(unsafe_code)]

use engine_core::CellValue;
use formatting_print_review::{
    can_edit_cell, compute_page_count, expand_header_footer, fallback_font, format_value,
    CellProtection, HeaderFooterContext, SheetProtection,
};

#[test]
fn number_format_engine_parity() {
    assert_eq!(format_value(&CellValue::Number(42.0), "General").text, "42");
    assert_eq!(format_value(&CellValue::Number(-0.0), "General").text, "0");
    assert_eq!(format_value(&CellValue::Number(3.1), "0.00").text, "3.10");
    assert_eq!(format_value(&CellValue::Number(3.146), "0.00").text, "3.15");
    assert_eq!(format_value(&CellValue::Number(7.0), "0000").text, "0007");
    assert_eq!(format_value(&CellValue::Number(1_234_567.0), "#,##0").text, "1,234,567");
    assert_eq!(format_value(&CellValue::Number(1_234.5), "#,##0.00").text, "1,234.50");
    assert_eq!(format_value(&CellValue::Number(-1_234.5), "#,##0.00").text, "-1,234.50");
    assert_eq!(format_value(&CellValue::Number(2_500_000.0), "#,##0,").text, "2,500");
    assert_eq!(format_value(&CellValue::Number(0.256), "0%").text, "26%");
    assert_eq!(format_value(&CellValue::Number(0.125), "0.00%").text, "12.50%");
    assert_eq!(format_value(&CellValue::Number(12_345.0), "0.00E+00").text, "1.23E+04");

    assert_eq!(format_value(&CellValue::Number(42.0), "#,##0;(#,##0);\"-\"").text, "42");
    assert_eq!(format_value(&CellValue::Number(-42.0), "#,##0;(#,##0);\"-\"").text, "(42)");
    assert_eq!(format_value(&CellValue::Number(0.0), "#,##0;(#,##0);\"-\"").text, "-");
    assert_eq!(format_value(&CellValue::Text("N/A".into()), "0;0;0;\"Val: \"@").text, "Val: N/A");

    let red = format_value(&CellValue::Number(-5.0), "[Green]0;[Red](0)");
    assert_eq!(red.color.as_deref(), Some("Red"));
    assert_eq!(red.text, "(5)");

    assert_eq!(format_value(&CellValue::Number(150.0), "[>100]\"BIG\";\"SMALL\"").text, "BIG");
    assert_eq!(format_value(&CellValue::Number(50.0), "[>100]\"BIG\";\"SMALL\"").text, "SMALL");
    assert_eq!(format_value(&CellValue::Number(99.5), "[$€-407]#,##0.00").text, "€99.50");
    assert_eq!(format_value(&CellValue::Number(1_234.5), "$#,##0.00").text, "$1,234.50");

    assert_eq!(format_value(&CellValue::Number(46_380.0), "yyyy-mm-dd").text, "2026-12-24");
    assert_eq!(format_value(&CellValue::Number(60.0), "yyyy-mm-dd").text, "1900-02-29");
    assert_eq!(format_value(&CellValue::Number(61.0), "dd/mm/yyyy").text, "01/03/1900");
    assert_eq!(format_value(&CellValue::Number(1.5), "[h]:mm:ss").text, "36:00:00");
    assert_eq!(format_value(&CellValue::Number(0.5), "hh:mm:ss").text, "12:00:00");
}

#[test]
fn general_format_uses_excel_15_significant_digits() {
    // Excel General displays at most 15 significant digits, hiding binary
    // floating point artifacts such as 0.1 + 0.2 = 0.30000000000000004.
    let sum = 0.1_f64 + 0.2_f64;
    assert_eq!(format_value(&CellValue::Number(sum), "General").text, "0.3");
    assert_eq!(format_value(&CellValue::Number(sum), "").text, "0.3");
    assert_eq!(format_value(&CellValue::Number(1.0 / 3.0), "General").text, "0.333333333333333");
    assert_eq!(format_value(&CellValue::Number(123456789012345.0), "General").text, "123456789012345");
    assert_eq!(format_value(&CellValue::Number(0.000_000_000_123), "General").text, "1.23E-10");
}

#[test]
fn fonts_print_headers_and_protection() {
    assert_eq!(fallback_font("Calibri"), "Carlito");
    assert_eq!(fallback_font("calibri"), "Carlito");
    assert_eq!(fallback_font("Cambria"), "Caladea");
    assert_eq!(fallback_font("Arial"), "Liberation Sans");
    assert_eq!(fallback_font("Times New Roman"), "Liberation Serif");
    assert_eq!(fallback_font("Courier New"), "Liberation Mono");
    assert_eq!(fallback_font("Inter"), "Inter");

    let ctx = HeaderFooterContext {
        page: 2,
        total_pages: 5,
        filename: "budget.xlsx",
        sheet_name: "Q1",
        date_str: "2026-12-24",
    };
    assert_eq!(expand_header_footer("Page &P of &N", &ctx), "Page 2 of 5");
    assert_eq!(expand_header_footer("&F - &A (&D)", &ctx), "budget.xlsx - Q1 (2026-12-24)");
    assert_eq!(expand_header_footer("R&&D", &ctx), "R&D");

    assert_eq!(compute_page_count(100, 10, 40, 5, &[], &[]), 6);

    let prot_on = SheetProtection { enabled: true, ..SheetProtection::default() };
    let prot_off = SheetProtection::default();
    assert!(!can_edit_cell(&prot_on, &CellProtection { locked: true, hidden: false }));
    assert!(can_edit_cell(&prot_on, &CellProtection { locked: false, hidden: false }));
    assert!(can_edit_cell(&prot_off, &CellProtection { locked: true, hidden: false }));
}

#[test]
fn general_numfmt_does_not_overflow_f64_max_to_inf() {
    let fmt = format_value(&CellValue::Number(f64::MAX), "General").text;
    assert_eq!(fmt, "1.79769313486232E+308");
    let neg_fmt = format_value(&CellValue::Number(-f64::MAX), "General").text;
    assert_eq!(neg_fmt, "-1.79769313486232E+308");
}
