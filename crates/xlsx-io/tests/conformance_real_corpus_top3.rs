use std::collections::BTreeMap;

use engine_core::{CellCoord, CellValue, DateSystem};
use xlsx_io::{
    read_package, read_zip_store, write_package, write_zip_deflate, write_zip_store, xml_escape,
    CellEntry, PackageError, PackageKind, SheetCondRule, SheetModel, WorkbookPackage, ZipLimits,
};

fn base_ct() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#
}

fn base_root_rels() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
}

fn base_wb() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="2" r:id="rId1"/></sheets></workbook>"#
}

fn base_wb_rels() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
}

fn base_sheet1() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>42</v></c></row></sheetData></worksheet>"#
}

#[test]
fn utf8_bom_xml_parts_open_without_panic() {
    let bom = "\u{feff}";
    let mut parts = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".to_owned(),
        format!("{bom}{}", base_ct()).into_bytes(),
    );
    parts.insert(
        "_rels/.rels".to_owned(),
        format!("{bom}{}", base_root_rels()).into_bytes(),
    );
    parts.insert(
        "xl/workbook.xml".to_owned(),
        format!("{bom}{}", base_wb()).into_bytes(),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".to_owned(),
        format!("{bom}{}", base_wb_rels()).into_bytes(),
    );
    parts.insert(
        "xl/worksheets/sheet1.xml".to_owned(),
        format!("{bom}{}", base_sheet1()).into_bytes(),
    );
    parts.insert(
        "xl/styles.xml".to_owned(),
        format!(
            "{bom}<?xml version=\"1.0\" encoding=\"utf-8\"?><styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"1\"><fill><patternFill patternType=\"none\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>"
        )
        .into_bytes(),
    );

    let raw_zip = write_zip_store(&parts).unwrap();
    let pkg = read_package(&raw_zip, &ZipLimits::default()).unwrap();
    assert_eq!(pkg.sheets.len(), 1);
    let a1 = CellCoord::new(1, 1).unwrap();
    assert_eq!(pkg.sheets[0].cells.get(&a1).unwrap().value, CellValue::Number(42.0));

    let rt = write_package(&pkg).unwrap();
    let pkg2 = read_package(&rt, &ZipLimits::default()).unwrap();
    assert_eq!(pkg2.sheets[0].cells.get(&a1).unwrap().value, CellValue::Number(42.0));
}

#[test]
fn zip_backslash_entry_names_normalize_safely() {
    let mut parts = BTreeMap::new();
    parts.insert("[Content_Types].xml".to_owned(), base_ct().as_bytes().to_vec());
    parts.insert("_rels\\.rels".to_owned(), base_root_rels().as_bytes().to_vec());
    parts.insert("xl\\workbook.xml".to_owned(), base_wb().as_bytes().to_vec());
    parts.insert(
        "xl\\_rels\\workbook.xml.rels".to_owned(),
        base_wb_rels().as_bytes().to_vec(),
    );
    parts.insert(
        "xl\\worksheets\\sheet1.xml".to_owned(),
        base_sheet1().as_bytes().to_vec(),
    );

    let raw_zip = write_zip_deflate(&parts).unwrap();
    let pkg = read_package(&raw_zip, &ZipLimits::default()).unwrap();
    assert_eq!(pkg.sheets.len(), 1);
    let a1 = CellCoord::new(1, 1).unwrap();
    assert_eq!(pkg.sheets[0].cells.get(&a1).unwrap().value, CellValue::Number(42.0));

    for bad in ["xl\\..\\secret.xml", "\\xl\\workbook.xml", "C:\\Windows\\win.ini"] {
        let err = xlsx_io::validate_zip_path(bad).unwrap_err();
        assert!(matches!(err, PackageError::PathTraversal(_)), "expected PathTraversal for {bad}");
    }
}

#[test]
fn xml_escape_strips_illegal_xml10_control_chars() {
    let raw = "a\x00b\x01c\x08d\te\nf\x0bg\x0ch\ri\x0ej\x1fk<&>\"'";
    let escaped = xml_escape(raw);
    assert_eq!(escaped, "abcd\te\nfgh\rijk&lt;&amp;&gt;&quot;&apos;");
    assert!(!escaped.bytes().any(|b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')));

    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    let mut sheet = SheetModel::new("S1".to_owned());
    sheet.cells.insert(
        CellCoord::new(1, 1).unwrap(),
        CellEntry {
            value: CellValue::Text("ok\x00\x01\x0b\x1f!".to_owned()),
            formula: Some("CHAR(-1)".to_owned()),
        },
    );
    pkg.sheets.push(sheet);

    let saved = write_package(&pkg).unwrap();
    let entries = read_zip_store(&saved, &ZipLimits::default()).unwrap();
    let sheet_xml = std::str::from_utf8(entries.get("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(sheet_xml.contains("<v>ok!</v>"), "unexpected sheet XML: {sheet_xml}");
    assert!(!sheet_xml.contains('\0'));
}

#[test]
fn stale_calc_chain_is_stripped_on_round_trip_and_direct_write() {
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/calcChain.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml"/></Types>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain" Target="calcChain.xml"/></Relationships>"#;
    let calc_chain = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><calcChain xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><c r="A1" i="2"/></calcChain>"#;

    let mut parts = BTreeMap::new();
    parts.insert("[Content_Types].xml".to_owned(), ct.as_bytes().to_vec());
    parts.insert("_rels/.rels".to_owned(), base_root_rels().as_bytes().to_vec());
    parts.insert("xl/workbook.xml".to_owned(), base_wb().as_bytes().to_vec());
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), wb_rels.as_bytes().to_vec());
    parts.insert("xl/worksheets/sheet1.xml".to_owned(), base_sheet1().as_bytes().to_vec());
    parts.insert("xl/calcChain.xml".to_owned(), calc_chain.as_bytes().to_vec());

    let raw_zip = write_zip_deflate(&parts).unwrap();
    let mut pkg = read_package(&raw_zip, &ZipLimits::default()).unwrap();
    assert!(!pkg.passthrough_parts.contains_key("xl/calcChain.xml"));

    // Also inject stale calcChain directly before write_package to verify write-side guard.
    pkg.passthrough_parts
        .insert("xl/calcChain.xml".to_owned(), calc_chain.as_bytes().to_vec());
    pkg.extra_workbook_rels.push(
        r#"<Relationship Id="rId99" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain" Target="calcChain.xml"/>"#
            .to_owned(),
    );

    let saved = write_package(&pkg).unwrap();
    let out = read_zip_store(&saved, &ZipLimits::default()).unwrap();
    assert!(!out.contains_key("xl/calcChain.xml"));
    let out_rels = std::str::from_utf8(out.get("xl/_rels/workbook.xml.rels").unwrap()).unwrap();
    assert!(!out_rels.contains("calcChain"), "calcChain rel leaked: {out_rels}");
    let out_ct = std::str::from_utf8(out.get("[Content_Types].xml").unwrap()).unwrap();
    assert!(!out_ct.contains("calcChain"), "calcChain override leaked: {out_ct}");
}

#[test]
fn styles_preserve_dxfs_table_styles_and_sanitized_cell_styles() {
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision">"#,
        r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
        r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
        r#"<borders count="1"><border/></borders>"#,
        r#"<cellStyleXfs count="2">"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>"#,
        r#"<xf numFmtId="165" fontId="99" fillId="42" borderId="7"/>"#,
        r#"</cellStyleXfs>"#,
        r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
        r#"<cellStyles count="2">"#,
        r#"<cellStyle name="Normal" xfId="0" builtinId="0"/>"#,
        r#"<cellStyle name="Currency" xfId="1" builtinId="4" xr:uid="{00000000-0005-0000-0000-000001000000}"/>"#,
        r#"</cellStyles>"#,
        r#"<dxfs count="2">"#,
        r#"<dxf><font><b/><color rgb="FF112233"/></font></dxf>"#,
        r#"<dxf><fill><patternFill patternType="solid"><bgColor rgb="FFEEEEEE"/></patternFill></fill></dxf>"#,
        r#"</dxfs>"#,
        r#"<tableStyles count="0" defaultTableStyle="TableStyleMedium2" defaultPivotStyle="PivotStyleLight16"/>"#,
        r#"</styleSheet>"#,
    );

    let mut parts = BTreeMap::new();
    parts.insert("[Content_Types].xml".to_owned(), ct.as_bytes().to_vec());
    parts.insert("_rels/.rels".to_owned(), base_root_rels().as_bytes().to_vec());
    parts.insert("xl/workbook.xml".to_owned(), base_wb().as_bytes().to_vec());
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), wb_rels.as_bytes().to_vec());
    parts.insert("xl/styles.xml".to_owned(), styles.as_bytes().to_vec());
    parts.insert("xl/worksheets/sheet1.xml".to_owned(), base_sheet1().as_bytes().to_vec());

    let raw_zip = write_zip_deflate(&parts).unwrap();
    let mut pkg = read_package(&raw_zip, &ZipLimits::default()).unwrap();

    // Case A: no cell_styles and no cond_rules -> preserved styles must still be emitted.
    let saved_a = write_package(&pkg).unwrap();
    let out_a = read_zip_store(&saved_a, &ZipLimits::default()).unwrap();
    let st_a = std::str::from_utf8(out_a.get("xl/styles.xml").unwrap()).unwrap();
    assert!(st_a.contains(r#"<dxfs count="2">"#), "missing dxfs: {st_a}");
    assert!(st_a.contains("FF112233"), "original dxf lost: {st_a}");
    assert!(
        st_a.contains(r#"defaultTableStyle="TableStyleMedium2""#),
        "missing tableStyles: {st_a}"
    );
    assert!(st_a.contains(r#"name="Currency""#), "missing cellStyles: {st_a}");
    assert!(
        st_a.contains(r#"xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision""#),
        "missing xmlns:xr needed by preserved cellStyles: {st_a}"
    );
    assert!(
        st_a.contains(r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>"#),
        "out-of-bounds cellStyleXfs indices were not sanitized: {st_a}"
    );
    assert!(!st_a.contains(r#"fontId="99""#), "dangling fontId leaked: {st_a}");
    assert!(!st_a.contains(r#"numFmtId="165""#), "dangling numFmtId leaked: {st_a}");

    // Case B: adding a new CF rule appends its <dxf> after the 2 original <dxf>s.
    pkg.sheets[0].cond_rules.push(SheetCondRule {
        sqref: "A1:A5".to_owned(),
        operator: "greaterThan".to_owned(),
        value: "10".to_owned(),
        preset: "green".to_owned(),
    });
    let saved_b = write_package(&pkg).unwrap();
    let out_b = read_zip_store(&saved_b, &ZipLimits::default()).unwrap();
    let st_b = std::str::from_utf8(out_b.get("xl/styles.xml").unwrap()).unwrap();
    let sh_b = std::str::from_utf8(out_b.get("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(st_b.contains(r#"<dxfs count="3">"#), "expected 2 orig + 1 new dxf: {st_b}");
    assert!(sh_b.contains(r#"dxfId="2""#), "new CF rule should start at index 2: {sh_b}");
    assert!(
        st_b.find("</dxfs>").unwrap() < st_b.find("<tableStyles").unwrap(),
        "tableStyles must follow dxfs per ECMA-376: {st_b}"
    );
}

#[test]
fn spreadsheetml_x_namespace_prefix_reads_and_round_trips() {
    let bom = "\u{feff}";
    let ct = r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/><Override PartName="/xl/worksheets/sheet.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let wb = r#"<?xml version="1.0" encoding="utf-8"?><x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheets><x:sheet name="Prefixed" sheetId="1" r:id="R1" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"/></x:sheets></x:workbook>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="utf-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="R1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="/xl/worksheets/sheet.xml"/><Relationship Id="R2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="/xl/styles.xml"/><Relationship Id="R3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="/xl/sharedStrings.xml"/></Relationships>"#;
    let styles = r#"<?xml version="1.0" encoding="utf-8"?><x:styleSheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:fonts count="1"><x:font><x:sz val="11"/><x:name val="Calibri"/></x:font></x:fonts><x:fills count="1"><x:fill><x:patternFill patternType="none"/></x:fill></x:fills><x:borders count="1"><x:border/></x:borders><x:cellStyleXfs count="1"><x:xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></x:cellStyleXfs><x:cellXfs count="1"><x:xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></x:cellXfs><x:cellStyles count="1"><x:cellStyle name="Normal" xfId="0" builtinId="0"/></x:cellStyles><x:dxfs count="1"><x:dxf><x:font><x:b/></x:font></x:dxf></x:dxfs></x:styleSheet>"#;
    let sst = r#"<?xml version="1.0" encoding="utf-8"?><x:sst count="1" uniqueCount="1" xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:si><x:t>Hello Prefix</x:t></x:si></x:sst>"#;
    let sheet = r#"<?xml version="1.0" encoding="utf-8"?><x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row r="1"><x:c r="A1" t="s"><x:v>0</x:v></x:c><x:c r="B1"><x:v>123</x:v></x:c></x:row></x:sheetData><x:mergeCells count="1"><x:mergeCell ref="C1:D1"/></x:mergeCells></x:worksheet>"#;

    let mut parts = BTreeMap::new();
    parts.insert("[Content_Types].xml".to_owned(), format!("{bom}{ct}").into_bytes());
    parts.insert("_rels/.rels".to_owned(), format!("{bom}{}", base_root_rels()).into_bytes());
    parts.insert("xl/workbook.xml".to_owned(), format!("{bom}{wb}").into_bytes());
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), format!("{bom}{wb_rels}").into_bytes());
    parts.insert("xl/styles.xml".to_owned(), format!("{bom}{styles}").into_bytes());
    parts.insert("xl/sharedStrings.xml".to_owned(), format!("{bom}{sst}").into_bytes());
    parts.insert("xl/worksheets/sheet.xml".to_owned(), format!("{bom}{sheet}").into_bytes());

    let raw_zip = write_zip_deflate(&parts).unwrap();
    let pkg = read_package(&raw_zip, &ZipLimits::default()).unwrap();
    assert_eq!(pkg.sheets.len(), 1);
    assert_eq!(pkg.sheets[0].name, "Prefixed");
    let a1 = CellCoord::new(1, 1).unwrap();
    let b1 = CellCoord::new(1, 2).unwrap();
    assert_eq!(pkg.sheets[0].cells.get(&a1).unwrap().value, CellValue::Text("Hello Prefix".to_owned()));
    assert_eq!(pkg.sheets[0].cells.get(&b1).unwrap().value, CellValue::Number(123.0));
    assert_eq!(pkg.sheets[0].merges, vec!["C1:D1".to_owned()]);

    let saved = write_package(&pkg).unwrap();
    let out = read_zip_store(&saved, &ZipLimits::default()).unwrap();
    let out_wb = std::str::from_utf8(out.get("xl/workbook.xml").unwrap()).unwrap();
    assert!(out_wb.contains(r#"name="Prefixed""#), "sheet missing after round-trip: {out_wb}");
    let out_st = std::str::from_utf8(out.get("xl/styles.xml").unwrap()).unwrap();
    assert!(out_st.contains(r#"<dxfs count="1">"#), "dxf lost after x: strip: {out_st}");
    assert!(!out_st.contains("<x:"), "x: prefix leaked into output styles: {out_st}");
}
