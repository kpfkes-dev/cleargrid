#![forbid(unsafe_code)]

use engine_core::{
    col_index_to_label, col_label_to_index, format_sheet_name, parse_a1_ref, parse_error_code,
    resolve_r1c1_ref, A1Ref, CellCoord, CellError, CellValue, Command, DateSystem, NamedRange,
    RangeRef, SheetRangeRef, Workbook, MAX_COLS, MAX_ROWS,
};

#[test]
fn bounds_and_column_conversion() {
    assert_eq!(MAX_ROWS, 1_048_576);
    assert_eq!(MAX_COLS, 16_384);
    assert_eq!(col_index_to_label(1).unwrap(), "A");
    assert_eq!(col_index_to_label(26).unwrap(), "Z");
    assert_eq!(col_index_to_label(27).unwrap(), "AA");
    assert_eq!(col_index_to_label(52).unwrap(), "AZ");
    assert_eq!(col_index_to_label(53).unwrap(), "BA");
    assert_eq!(col_index_to_label(702).unwrap(), "ZZ");
    assert_eq!(col_index_to_label(703).unwrap(), "AAA");
    assert_eq!(col_index_to_label(16_384).unwrap(), "XFD");
    assert_eq!(col_index_to_label(0), Err(CellError::Ref));
    assert_eq!(col_index_to_label(16_385), Err(CellError::Ref));

    assert_eq!(col_label_to_index("A").unwrap(), 1);
    assert_eq!(col_label_to_index("a").unwrap(), 1);
    assert_eq!(col_label_to_index("xFd").unwrap(), 16_384);
    assert_eq!(col_label_to_index("XFE"), Err(CellError::Ref));
    assert_eq!(col_label_to_index(""), Err(CellError::Ref));
}

#[test]
fn a1_and_r1c1_addressing() {
    assert_eq!(parse_a1_ref("A1").unwrap().format(), "A1");
    assert_eq!(parse_a1_ref("$C$42").unwrap().format(), "$C$42");
    assert_eq!(parse_a1_ref("$B7").unwrap().format(), "$B7");
    assert_eq!(parse_a1_ref("b$7").unwrap().format(), "B$7");
    assert_eq!(parse_a1_ref("xfd1048576").unwrap().format(), "XFD1048576");
    assert_eq!(parse_a1_ref("A0"), Err(CellError::Ref));
    assert_eq!(parse_a1_ref("A01"), Err(CellError::Ref));
    assert_eq!(parse_a1_ref("A1048577"), Err(CellError::Ref));
    assert_eq!(parse_a1_ref("XFE1"), Err(CellError::Ref));

    assert_eq!(
        resolve_r1c1_ref("R5C3", CellCoord::new(1, 1).unwrap()).unwrap().format(),
        "C5"
    );
    assert_eq!(
        resolve_r1c1_ref("RC", CellCoord::new(10, 4).unwrap()).unwrap().format(),
        "D10"
    );
    assert_eq!(
        resolve_r1c1_ref("R[2]C[3]", CellCoord::new(10, 4).unwrap()).unwrap().format(),
        "G12"
    );
    assert_eq!(
        resolve_r1c1_ref("R[-1]C[-2]", CellCoord::new(10, 4).unwrap()).unwrap().format(),
        "B9"
    );
    assert_eq!(
        resolve_r1c1_ref("R1C[2]", CellCoord::new(10, 4).unwrap()).unwrap().format(),
        "F1"
    );
    assert_eq!(
        resolve_r1c1_ref("R[-1]C", CellCoord::new(1, 1).unwrap()),
        Err(CellError::Ref)
    );
    assert_eq!(
        resolve_r1c1_ref("RC[-1]", CellCoord::new(1, 1).unwrap()),
        Err(CellError::Ref)
    );

    let r = RangeRef::new(
        A1Ref::new(5, 2, false, false).unwrap(),
        A1Ref::new(2, 1, false, false).unwrap(),
    );
    assert_eq!(r.normalized().format(), "A2:B5");
}

#[test]
fn sheet_name_escaping_and_3d_ranges() {
    assert_eq!(format_sheet_name("Sales Q1"), "'Sales Q1'");
    assert_eq!(format_sheet_name("Q1 '26"), "'Q1 ''26'");
    assert_eq!(format_sheet_name("Sheet1"), "Sheet1");
    assert_eq!(format_sheet_name("A1"), "'A1'");
    assert_eq!(format_sheet_name("2026"), "'2026'");
    assert_eq!(format_sheet_name("TRUE"), "'TRUE'");

    let mut wb = Workbook::new(DateSystem::Date1900);
    wb.add_sheet("Sheet1").unwrap();
    wb.add_sheet("Sheet2").unwrap();
    wb.add_sheet("Sheet3").unwrap();
    assert!(wb.add_sheet("sheet1").is_err());

    let span = wb
        .resolve_3d_sheets(&SheetRangeRef::new("sheet3", "SHEET1"))
        .unwrap();
    assert_eq!(span, vec![0, 1, 2]);
    assert_eq!(
        wb.resolve_3d_sheets(&SheetRangeRef::new("Sheet1", "Missing")),
        Err(CellError::Ref)
    );
}

#[test]
fn error_codes_and_number_normalization() {
    let cases = [
        ("#NULL!", CellError::Null),
        ("#div/0!", CellError::Div0),
        ("#VALUE!", CellError::Value),
        ("#REF!", CellError::Ref),
        ("#NAME?", CellError::Name),
        ("#NUM!", CellError::Num),
        ("#n/a", CellError::Na),
        ("#SPILL!", CellError::Spill),
        ("#CALC!", CellError::Calc),
    ];
    for (raw, expected) in cases {
        assert_eq!(parse_error_code(raw), Some(expected));
        assert_eq!(expected.as_str(), raw.to_ascii_uppercase());
    }
    assert_eq!(parse_error_code("#UNKNOWN!"), None);

    match CellValue::number(-0.0) {
        CellValue::Number(v) => assert!(v == 0.0 && v.is_sign_positive()),
        other => panic!("expected +0.0, got {other:?}"),
    }
    assert_eq!(CellValue::number(f64::NAN), CellValue::Error(CellError::Num));
    assert_eq!(
        CellValue::number(f64::INFINITY),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        CellValue::number(f64::NEG_INFINITY),
        CellValue::Error(CellError::Num)
    );
    assert_eq!(
        CellValue::number(f64::from_bits(1)),
        CellValue::Number(0.0)
    );
}

#[test]
fn named_ranges_and_command_undo() {
    let mut wb = Workbook::new(DateSystem::Date1900);
    let s1 = wb.add_sheet("Sheet1").unwrap();
    let s2 = wb.add_sheet("Sheet2").unwrap();

    wb.define_name(NamedRange::workbook("TaxRate", "Sheet1!$A$1"))
        .unwrap();
    wb.define_name(NamedRange::sheet("taxrate", s2, "Sheet2!$B$1"))
        .unwrap();
    assert!(wb.define_name(NamedRange::workbook("A1", "Sheet1!$A$1")).is_err());
    assert!(wb.define_name(NamedRange::workbook("TRUE", "Sheet1!$A$1")).is_err());

    assert_eq!(
        wb.resolve_name("TAXRATE", s1).unwrap().refers_to,
        "Sheet1!$A$1"
    );
    assert_eq!(
        wb.resolve_name("TAXRATE", s2).unwrap().refers_to,
        "Sheet2!$B$1"
    );

    let max_cell = CellCoord::new(MAX_ROWS, MAX_COLS).unwrap();
    let undo = wb
        .apply_command(Command::SetCell {
            sheet: s1,
            coord: max_cell,
            value: CellValue::number(42.5),
        })
        .unwrap();
    assert_eq!(wb.sheet(s1).unwrap().tile_count(), 1);
    assert_eq!(wb.sheet(s1).unwrap().get(max_cell), CellValue::Number(42.5));

    wb.apply_command(undo).unwrap();
    assert_eq!(wb.sheet(s1).unwrap().tile_count(), 0);
    assert_eq!(wb.sheet(s1).unwrap().get(max_cell), CellValue::Empty);
}
