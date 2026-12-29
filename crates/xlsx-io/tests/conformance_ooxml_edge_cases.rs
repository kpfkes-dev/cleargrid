#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use engine_core::{CellCoord, CellError, CellValue, DateSystem};
use xlsx_io::{read_package, write_zip_deflate, ZipLimits};

fn build_xlsx(date1904: bool, sheet_xml: &str, extra_parts: &[(&str, &str)], extra_sheet_rels: &str) -> Vec<u8> {
    let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#
            .to_vec(),
    );
    parts.insert(
        "_rels/.rels".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#
            .to_vec(),
    );
    let d1904 = if date1904 { "1" } else { "0" };
    parts.insert(
        "xl/workbook.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<workbookPr date1904="{d1904}"/>
<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#
        )
        .into_bytes(),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#
            .to_vec(),
    );
    parts.insert("xl/worksheets/sheet1.xml".into(), sheet_xml.as_bytes().to_vec());
    if !extra_sheet_rels.is_empty() {
        parts.insert(
            "xl/worksheets/_rels/sheet1.xml.rels".into(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{extra_sheet_rels}</Relationships>"#
            )
            .into_bytes(),
        );
    }
    for (k, v) in extra_parts {
        parts.insert((*k).to_owned(), v.as_bytes().to_vec());
    }
    write_zip_deflate(&parts).expect("deflate fixture")
}

#[test]
fn ooxml_inline_str_error_bool_and_stale_dimension() {
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <dimension ref="A1"/>
  <sheetData>
    <row r="1">
      <c r="A1" t="inlineStr"><is><t xml:space="preserve">  plain &amp; ok  </t></is></c>
      <c r="B1" t="inlineStr"><is><r><rPr><b/></rPr><t>Rich </t></r><r><t>Text</t></r></is></c>
      <c r="C1" t="e"><v>#DIV/0!</v></c>
      <c r="D1" t="e"><v>#N/A</v></c>
    </row>
    <row r="5">
      <c r="A5" t="b"><v>1</v></c>
      <c r="B5" t="b"><v>0</v></c>
      <c r="C5"><v>60</v></c>
    </row>
  </sheetData>
</worksheet>"#;

    let bytes = build_xlsx(false, sheet_xml, &[], "");
    let pkg = read_package(&bytes, &ZipLimits::default()).expect("read package");
    let sh = &pkg.sheets[0];

    assert_eq!(
        sh.get_value(CellCoord::new(1, 1).unwrap()),
        CellValue::Text("  plain & ok  ".into())
    );
    assert_eq!(
        sh.get_value(CellCoord::new(1, 2).unwrap()),
        CellValue::Text("Rich Text".into())
    );
    assert_eq!(
        sh.get_value(CellCoord::new(1, 3).unwrap()),
        CellValue::Error(CellError::Div0)
    );
    assert_eq!(
        sh.get_value(CellCoord::new(1, 4).unwrap()),
        CellValue::Error(CellError::Na)
    );
    // Cells outside stale <dimension ref="A1"/> must still be loaded.
    assert_eq!(sh.get_value(CellCoord::new(5, 1).unwrap()), CellValue::Bool(true));
    assert_eq!(sh.get_value(CellCoord::new(5, 2).unwrap()), CellValue::Bool(false));
    assert_eq!(sh.get_value(CellCoord::new(5, 3).unwrap()), CellValue::number(60.0));
}

#[test]
fn ooxml_iso_date_and_serial_60_boundary_under_1900_and_1904() {
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="d"><v>1900-02-28</v></c>
      <c r="B1" t="d"><v>1900-02-29</v></c>
      <c r="C1" t="d"><v>1900-03-01</v></c>
      <c r="D1" t="d"><v>2020-01-15</v></c>
      <c r="E1" t="d"><v>2020-01-15T12:00:00Z</v></c>
    </row>
  </sheetData>
</worksheet>"#;

    let pkg_1900 = read_package(&build_xlsx(false, sheet_xml, &[], ""), &ZipLimits::default())
        .expect("read 1900");
    assert_eq!(pkg_1900.date_system, DateSystem::Date1900);
    let s0 = &pkg_1900.sheets[0];
    assert_eq!(s0.get_value(CellCoord::new(1, 1).unwrap()), CellValue::number(59.0));
    assert_eq!(s0.get_value(CellCoord::new(1, 2).unwrap()), CellValue::number(60.0));
    assert_eq!(s0.get_value(CellCoord::new(1, 3).unwrap()), CellValue::number(61.0));
    assert_eq!(s0.get_value(CellCoord::new(1, 4).unwrap()), CellValue::number(43_845.0));
    assert_eq!(s0.get_value(CellCoord::new(1, 5).unwrap()), CellValue::number(43_845.5));

    // Under Date1904, the calendar date 2020-01-15 maps to 43845 - 1462 = 42383
    // so decoding in the workbook's 1904 epoch yields the exact same date (2020-01-15).
    let pkg_1904 = read_package(&build_xlsx(true, sheet_xml, &[], ""), &ZipLimits::default())
        .expect("read 1904");
    assert_eq!(pkg_1904.date_system, DateSystem::Date1904);
    let s1 = &pkg_1904.sheets[0];
    assert_eq!(s1.get_value(CellCoord::new(1, 4).unwrap()), CellValue::number(42_383.0));
    assert_eq!(s1.get_value(CellCoord::new(1, 5).unwrap()), CellValue::number(42_383.5));
}

#[test]
fn ooxml_table_xml_metadata_is_parsed_and_preserved_verbatim() {
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheetData>
    <row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c><c r="B1" t="inlineStr"><is><t>Amount</t></is></c></row>
    <row r="2"><c r="A2" t="inlineStr"><is><t>X</t></is></c><c r="B2"><v>42</v></c></row>
    <row r="3"><c r="A3" t="inlineStr"><is><t>Total</t></is></c><c r="B3"><v>42</v></c></row>
  </sheetData>
  <tableParts count="1"><tablePart r:id="rIdTbl1"/></tableParts>
</worksheet>"#;
    let table_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" displayName="Sales" ref="A1:B3" headerRowCount="1" totalsRowCount="1">
  <tableColumns count="2">
    <tableColumn id="1" name="Item"/>
    <tableColumn id="2" name="Amount"/>
  </tableColumns>
</table>"#;
    let rels = r#"<Relationship Id="rIdTbl1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/>"#;

    let pkg = read_package(
        &build_xlsx(false, sheet_xml, &[("xl/tables/table1.xml", table_xml)], rels),
        &ZipLimits::default(),
    )
    .expect("read package with table");

    assert_eq!(pkg.sheets[0].tables.len(), 1);
    let t = &pkg.sheets[0].tables[0];
    assert_eq!(t.name, "Sales");
    assert_eq!(t.sheet, 0);
    assert_eq!(t.columns, vec!["Item", "Amount"]);
    assert_eq!(t.header_row_count, 1);
    assert_eq!(t.totals_row_count, 1);
    assert_eq!(t.range.start_row.get(), 1);
    assert_eq!(t.range.end_row.get(), 3);
    assert_eq!(t.range.start_col.get(), 1);
    assert_eq!(t.range.end_col.get(), 2);
    // Original XML part remains untouched in passthrough_parts.
    assert!(pkg.passthrough_parts.contains_key("xl/tables/table1.xml"));
}
