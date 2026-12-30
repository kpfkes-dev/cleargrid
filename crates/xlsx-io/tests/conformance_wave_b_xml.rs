use std::collections::BTreeMap;

use engine_core::{CellCoord, CellValue};
use xlsx_io::{read_package, write_zip_store, ZipLimits};

fn build_minimal_xlsx(sheet_xml: &str, shared_strings_xml: Option<&str>) -> Vec<u8> {
    let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".to_owned(),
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
        "_rels/.rels".to_owned(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#
            .to_vec(),
    );
    parts.insert(
        "xl/workbook.xml".to_owned(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#
            .to_vec(),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".to_owned(),
        if shared_strings_xml.is_some() {
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"#
                .to_vec()
        } else {
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#
                .to_vec()
        },
    );
    parts.insert("xl/worksheets/sheet1.xml".to_owned(), sheet_xml.as_bytes().to_vec());
    if let Some(sst) = shared_strings_xml {
        parts.insert("xl/sharedStrings.xml".to_owned(), sst.as_bytes().to_vec());
    }
    write_zip_store(&parts).unwrap()
}

#[test]
fn xml_comments_are_ignored_before_parsing_cells() {
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <!-- <row r="1"><c r="A1"><v>999</v></c></row> -->
    <row r="1">
      <!-- <c r="A1"><v>111</v></c> -->
      <c r="A1"><v>42</v></c>
      <!-- <c r="B1"><v>222</v></c> -->
    </row>
  </sheetData>
</worksheet>"#;
    let bytes = build_minimal_xlsx(sheet_xml, None);
    let pkg = read_package(&bytes, &ZipLimits::default()).unwrap();
    let sheet = &pkg.sheets[0];
    assert_eq!(sheet.get_value(CellCoord::new(1, 1).unwrap()), CellValue::number(42.0));
    assert_eq!(sheet.get_value(CellCoord::new(1, 2).unwrap()), CellValue::Empty);
    assert_eq!(sheet.cells.len(), 1);
}

#[test]
fn missing_cell_r_attr_autonumbers_sequentially_per_row() {
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row>
      <c><v>10</v></c>
      <c><v>20</v></c>
      <c r="D1"><v>40</v></c>
      <c><v>50</v></c>
    </row>
    <row>
      <c><v>100</v></c>
      <c t="inlineStr"><is><t>hello</t></is></c>
    </row>
  </sheetData>
</worksheet>"#;
    let bytes = build_minimal_xlsx(sheet_xml, None);
    let pkg = read_package(&bytes, &ZipLimits::default()).unwrap();
    let sheet = &pkg.sheets[0];
    assert_eq!(sheet.get_value(CellCoord::new(1, 1).unwrap()), CellValue::number(10.0));
    assert_eq!(sheet.get_value(CellCoord::new(1, 2).unwrap()), CellValue::number(20.0));
    assert_eq!(sheet.get_value(CellCoord::new(1, 3).unwrap()), CellValue::Empty);
    assert_eq!(sheet.get_value(CellCoord::new(1, 4).unwrap()), CellValue::number(40.0));
    assert_eq!(sheet.get_value(CellCoord::new(1, 5).unwrap()), CellValue::number(50.0));
    assert_eq!(sheet.get_value(CellCoord::new(2, 1).unwrap()), CellValue::number(100.0));
    assert_eq!(
        sheet.get_value(CellCoord::new(2, 2).unwrap()),
        CellValue::Text("hello".into())
    );
}

#[test]
fn cdata_is_unwrapped_inside_cell_text_and_shared_strings() {
    let sst_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">
  <si><t><![CDATA[SST <tag> & &amp; </t>ok]]></t></si>
</sst>"#;
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="inlineStr"><is><t><![CDATA[A & B <C>]]></t></is></c>
      <c r="B1" t="str"><f>"x"</f><v><![CDATA[val </c> & &lt;raw&gt;]]></v></c>
      <c r="C1" t="s"><v>0</v></c>
      <c r="D1" t="inlineStr"><is><t>pre &amp; <![CDATA[<mid>]]> post</t></is></c>
    </row>
  </sheetData>
</worksheet>"#;
    let bytes = build_minimal_xlsx(sheet_xml, Some(sst_xml));
    let pkg = read_package(&bytes, &ZipLimits::default()).unwrap();
    let sheet = &pkg.sheets[0];
    assert_eq!(
        sheet.get_value(CellCoord::new(1, 1).unwrap()),
        CellValue::Text("A & B <C>".into())
    );
    assert_eq!(
        sheet.get_value(CellCoord::new(1, 2).unwrap()),
        CellValue::Text("val </c> & &lt;raw&gt;".into())
    );
    assert_eq!(
        sheet.get_value(CellCoord::new(1, 3).unwrap()),
        CellValue::Text("SST <tag> & &amp; </t>ok".into())
    );
    assert_eq!(
        sheet.get_value(CellCoord::new(1, 4).unwrap()),
        CellValue::Text("pre & <mid> post".into())
    );
}

#[test]
fn rejects_out_of_bounds_cols_excess_cell_xfs_invalid_styles_utf8_and_dup_cells() {
    use std::collections::BTreeMap;
    use xlsx_io::write_zip_store;

    // Regression #2: <col min="1" max="200000"> must fail instead of expanding 200k entries.
    let bad_col_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cols><col min="1" max="200000" width="10"/></cols>
  <sheetData/>
</worksheet>"#;
    let bytes = build_minimal_xlsx(bad_col_xml, None);
    assert!(read_package(&bytes, &ZipLimits::default()).is_err());

    // Regression #18: duplicate <c r="A1"> in the same <row> must return an error.
    let dup_cell_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1"><v>1</v></c>
      <c r="A1"><v>2</v></c>
    </row>
  </sheetData>
</worksheet>"#;
    let bytes = build_minimal_xlsx(dup_cell_xml, None);
    assert!(read_package(&bytes, &ZipLimits::default()).is_err());

    // Regression #3: declared cellXfs count above limit (65_536) must fail.
    let mut parts = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".to_owned(),
        br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_vec(),
    );
    parts.insert(
        "_rels/.rels".to_owned(),
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_vec(),
    );
    parts.insert(
        "xl/workbook.xml".to_owned(),
        br#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S1" sheetId="1" r:id="rId1"/></sheets></workbook>"#.to_vec(),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".to_owned(),
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_vec(),
    );
    parts.insert(
        "xl/worksheets/sheet1.xml".to_owned(),
        br#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#.to_vec(),
    );
    let mut bad_xfs_parts = parts.clone();
    bad_xfs_parts.insert(
        "xl/styles.xml".to_owned(),
        br#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="100000"/></styleSheet>"#.to_vec(),
    );
    let bad_xfs_zip = write_zip_store(&bad_xfs_parts).unwrap();
    assert!(read_package(&bad_xfs_zip, &ZipLimits::default()).is_err());

    // Regression #16: invalid UTF-8 in xl/styles.xml must return CorruptXml instead of dropping styles.
    let mut bad_utf8_parts = parts;
    bad_utf8_parts.insert("xl/styles.xml".to_owned(), vec![0xFF, 0xFE, 0x80, 0x81]);
    let bad_utf8_zip = write_zip_store(&bad_utf8_parts).unwrap();
    assert!(read_package(&bad_utf8_zip, &ZipLimits::default()).is_err());
}
