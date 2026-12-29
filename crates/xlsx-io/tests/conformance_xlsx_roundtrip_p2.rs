#![forbid(unsafe_code)]

use engine_core::{CellCoord, CellRange1, CellValue, Col1, DateSystem, Row1};
use xlsx_io::{
    read_package, write_package, PackageKind, SheetChartSpec, SheetComment, SheetCondRule,
    SheetModel, WorkbookPackage, ZipLimits,
};

#[test]
fn roundtrip_comments_cf_charts_col_widths_freeze_and_autofilter() {
    let mut sh = SheetModel::new("Sales");
    sh.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Text("Region".to_owned()), None);
    sh.set_cell(CellCoord::new(1, 2).unwrap(), CellValue::Text("Total".to_owned()), None);
    sh.set_cell(CellCoord::new(2, 1).unwrap(), CellValue::Text("North".to_owned()), None);
    sh.set_cell(CellCoord::new(2, 2).unwrap(), CellValue::number(150.0), None);
    sh.set_cell(CellCoord::new(3, 1).unwrap(), CellValue::Text("South".to_owned()), None);
    sh.set_cell(CellCoord::new(3, 2).unwrap(), CellValue::number(80.0), None);
    sh.set_cell(
        CellCoord::new(4, 2).unwrap(),
        CellValue::number(230.0),
        Some("SUM(B2:B3)".to_owned()),
    );

    sh.col_widths.insert(1, 18.5);
    sh.col_widths.insert(2, 14.0);
    sh.freeze_rows = 1;
    sh.freeze_cols = 1;
    sh.auto_filter = Some("A1:B3".to_owned());
    sh.comments.push(SheetComment {
        cell: "B2".to_owned(),
        author: "ClearGrid".to_owned(),
        text: "Top region".to_owned(),
    });
    sh.cond_rules.push(SheetCondRule {
        sqref: "B2:B3".to_owned(),
        operator: "greaterThan".to_owned(),
        value: "100".to_owned(),
        preset: "green".to_owned(),
    });
    sh.cond_rules.push(SheetCondRule {
        sqref: "B2:B3".to_owned(),
        operator: "lessThan".to_owned(),
        value: "90".to_owned(),
        preset: "red".to_owned(),
    });
    sh.charts.push(SheetChartSpec {
        title: "Regional Sales".to_owned(),
        chart_type: 0,
        range: CellRange1::new(
            Row1::new(2).unwrap(),
            Col1::new(2).unwrap(),
            Row1::new(3).unwrap(),
            Col1::new(2).unwrap(),
        ),
        pos_x: 300.0,
        pos_y: 40.0,
        width: 320.0,
        height: 200.0,
    });

    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    pkg.sheets.push(sh);

    let bytes = write_package(&pkg).expect("write_package");
    let out = read_package(&bytes, &ZipLimits::default()).expect("read_package");
    assert_eq!(out.sheets.len(), 1);
    let r = &out.sheets[0];

    assert_eq!(r.name, "Sales");
    assert_eq!(r.get_formula(CellCoord::new(4, 2).unwrap()), Some("SUM(B2:B3)"));
    assert_eq!(r.get_value(CellCoord::new(4, 2).unwrap()), CellValue::number(230.0));
    assert_eq!(r.freeze_rows, 1);
    assert_eq!(r.freeze_cols, 1);
    assert_eq!(r.auto_filter.as_deref(), Some("A1:B3"));
    assert!((r.col_widths[&1] - 18.5).abs() < 0.05);
    assert_eq!(r.comments.len(), 1);
    assert_eq!(r.comments[0].cell, "B2");
    assert_eq!(r.comments[0].text, "Top region");
    assert_eq!(r.cond_rules.len(), 2);
    assert_eq!(r.cond_rules[0].preset, "green");
    assert_eq!(r.cond_rules[1].preset, "red");
    assert_eq!(r.charts.len(), 1);
    assert_eq!(r.charts[0].title, "Regional Sales");
    assert_eq!(r.charts[0].chart_type, 0);
    assert_eq!(
        (
            r.charts[0].range.start_row.get(),
            r.charts[0].range.start_col.get(),
            r.charts[0].range.end_row.get(),
            r.charts[0].range.end_col.get(),
        ),
        (2, 2, 3, 2)
    );

    if let Ok(export_path) = std::env::var("CLEARGRID_EXCEL_SMOKE_OUT") {
        std::fs::write(&export_path, &bytes).expect("write smoke xlsx");
    }
}
