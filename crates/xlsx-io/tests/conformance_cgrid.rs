use engine_core::{CellCoord, CellError, CellValue, DateSystem, NamedRange};
use xlsx_io::{
    diff_cgrid, export_cgrid, import_cgrid, CgridDiffLine, CgridError, PackageKind, SavedSqlQuery,
    SheetComment, SheetModel, WorkbookPackage,
};

fn sample_pkg() -> WorkbookPackage {
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    pkg.defined_names.push(NamedRange::workbook("TaxRate", "=0.2"));
    pkg.sql_queries.push(SavedSqlQuery {
        name: "Top Sales".to_owned(),
        target_sheet: "SQL Out".to_owned(),
        query: "SELECT region, SUM(qty) AS total\nFROM Sales\nGROUP BY region".to_owned(),
    });
    let mut sh = SheetModel::new("Sheet1");
    sh.merges.push("C1:D1".to_owned());
    sh.hidden_rows.push(5);
    sh.set_cell(CellCoord::new(1, 2).unwrap(), CellValue::Number(20.0), Some("=A1*2".to_owned()));
    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::Text("hello\nworld\\ok".to_owned()), None);
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Number(10.0), None);
    sh.set_cell(CellCoord::new(3, 1).unwrap(), CellValue::Bool(true), None);
    sh.set_cell(CellCoord::new(4, 1).unwrap(), CellValue::Error(CellError::Div0), None);
    // Regression #9: preserve trailing spaces in text values across round-trip.
    sh.set_cell(
        CellCoord::new(5, 1).unwrap(),
        CellValue::Text("trailing   ".to_owned()),
        None,
    );
    // Regression #10: serialize and restore SheetModel.comments.
    sh.comments.push(SheetComment {
        cell: "A1".to_owned(),
        author: "Reviewer".to_owned(),
        text: "Check value\tnow ".to_owned(),
    });
    pkg.sheets.push(sh);
    pkg
}

#[test]
fn cgrid_canonical_round_trip_and_git_diff() {
    let pkg = sample_pkg();
    let text1 = export_cgrid(&pkg);
    assert!(text1.starts_with("# ClearGrid .cgrid v1\n"));
    assert!(text1.contains("name workbook TaxRate =0.2\n"));
    assert!(text1.contains("query\tTop Sales\tSQL Out\tSELECT region, SUM(qty) AS total\\nFROM Sales\\nGROUP BY region\n"));
    assert!(text1.contains("A1 n 10\nB1 f A1*2\nB1 v n 20\nA2 s hello\\nworld\\\\ok\n"));
    assert!(!text1.contains('\r')); // strictly LF

    let restored = import_cgrid(&text1).unwrap();
    assert_eq!(restored, pkg);
    assert_eq!(export_cgrid(&restored), text1); // byte-identical determinism

    // Single cell edit produces minimal 2-line diff (Removed + Added).
    let mut pkg2 = restored;
    pkg2.sheets[0].set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Number(42.0), None);
    let text2 = export_cgrid(&pkg2);
    let diff = diff_cgrid(&text1, &text2);
    assert_eq!(
        diff,
        vec![
            CgridDiffLine::Removed("A1 n 10".to_owned()),
            CgridDiffLine::Added("A1 n 42".to_owned()),
        ]
    );
}

#[test]
fn cgrid_rejects_bad_header_and_corrupt_lines() {
    assert_eq!(import_cgrid("not cgrid"), Err(CgridError::BadHeader));
    assert!(matches!(
        import_cgrid("# ClearGrid .cgrid v1\n[sheet:S]\nBADREF n 1\n"),
        Err(CgridError::InvalidLine { .. })
    ));
}

#[test]
fn cgrid_strips_leading_utf8_bom() {
    let pkg = sample_pkg();
    let with_bom = format!("\u{feff}{}", export_cgrid(&pkg));
    let restored = import_cgrid(&with_bom).unwrap();
    assert_eq!(restored, pkg);
}

#[test]
fn diff_cgrid_tracks_duplicate_lines_accurately() {
    let before = "dup\ndup\nkeep\n";
    let after = "dup\nkeep\nnew\nnew\n";
    let diff = diff_cgrid(before, after);
    assert_eq!(
        diff,
        vec![
            CgridDiffLine::Removed("dup".to_owned()),
            CgridDiffLine::Added("new".to_owned()),
            CgridDiffLine::Added("new".to_owned()),
        ]
    );
}
