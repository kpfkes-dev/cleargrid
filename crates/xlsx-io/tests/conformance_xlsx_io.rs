#![forbid(unsafe_code)]

use engine_core::{CellCoord, CellError, CellValue, DateSystem, NamedRange};
use xlsx_io::{
    check_zip_bomb, content_type_for_ext, crc32, format_cell_xml, read_package,
    validate_xml_safety, validate_zip_path, write_package, xml_escape, xml_unescape, PackageError,
    PackageKind, SheetModel, WorkbookPackage, ZipLimits,
};

#[test]
fn security_guards_path_xxe_and_zip_bomb() {
    assert!(matches!(
        validate_zip_path("../evil.xml"),
        Err(PackageError::PathTraversal(_))
    ));
    assert!(matches!(
        validate_zip_path("xl/../../secret"),
        Err(PackageError::PathTraversal(_))
    ));
    assert!(matches!(
        validate_zip_path("/etc/passwd"),
        Err(PackageError::PathTraversal(_))
    ));
    assert!(matches!(
        validate_zip_path("\\Windows\\win.ini"),
        Err(PackageError::PathTraversal(_))
    ));
    assert!(matches!(
        validate_zip_path("C:/evil.xml"),
        Err(PackageError::PathTraversal(_))
    ));
    assert!(validate_zip_path("xl/workbook.xml").is_ok());
    assert!(validate_zip_path("xl/worksheets/sheet1.xml").is_ok());
    assert!(validate_zip_path("[Content_Types].xml").is_ok());
    assert!(validate_zip_path("xl/custom..name.xml").is_ok());

    assert!(matches!(
        validate_xml_safety("<!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><x/>"),
        Err(PackageError::XxeForbidden)
    ));
    assert!(matches!(
        validate_xml_safety("<a/><!ENTITY x \"y\">"),
        Err(PackageError::XxeForbidden)
    ));
    assert!(matches!(
        validate_xml_safety("<!doctype html><x/>"),
        Err(PackageError::XxeForbidden)
    ));
    assert!(validate_xml_safety("<workbook/>").is_ok());
    assert!(validate_xml_safety("<t>DOCTYPE is mentioned in text</t>").is_ok());

    let limits = ZipLimits::default();
    assert!(check_zip_bomb(1000, 5000, 0, 0, &limits).is_ok());
    assert!(matches!(
        check_zip_bomb(100, 50_000, 0, 0, &limits),
        Err(PackageError::ZipBomb(_))
    ));
    assert!(matches!(
        check_zip_bomb(10_000_000, 100_000_000, 0, 0, &limits),
        Err(PackageError::ZipBomb(_))
    ));
    assert!(check_zip_bomb(0, 0, 0, 0, &limits).is_ok());
    assert!(matches!(
        check_zip_bomb(0, 100, 0, 0, &limits),
        Err(PackageError::ZipBomb(_))
    ));
}

#[test]
fn xml_helpers_crc_and_content_types() {
    assert_eq!(xml_escape("A & B"), "A &amp; B");
    assert_eq!(xml_escape("<tag>"), "&lt;tag&gt;");
    assert_eq!(xml_escape("\"hi\" 'yo'"), "&quot;hi&quot; &apos;yo&apos;");
    assert_eq!(xml_unescape("A &amp; B"), "A & B");
    assert_eq!(xml_unescape("&lt;tag&gt;"), "<tag>");
    assert_eq!(xml_unescape("&#65;&#66;"), "AB");
    assert_eq!(xml_unescape("&#x41;&#x20AC;"), "A€");

    assert_eq!(format!("{:08X}", crc32(b"")), "00000000");
    assert_eq!(format!("{:08X}", crc32(b"123456789")), "CBF43926");
    assert_eq!(format!("{:08X}", crc32(b"ClearGrid")), "B0303B9F");

    assert_eq!(
        content_type_for_ext("xlsx").unwrap(),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"
    );
    assert_eq!(
        content_type_for_ext("xltx").unwrap(),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml"
    );
    assert!(content_type_for_ext("bin").is_err());

    assert_eq!(
        format_cell_xml("A1", &CellValue::Number(42.5), None),
        "<c r=\"A1\"><v>42.5</v></c>"
    );
    assert_eq!(
        format_cell_xml("B1", &CellValue::Bool(true), None),
        "<c r=\"B1\" t=\"b\"><v>1</v></c>"
    );
    assert_eq!(
        format_cell_xml("C1", &CellValue::Error(CellError::Div0), None),
        "<c r=\"C1\" t=\"e\"><v>#DIV/0!</v></c>"
    );
    assert_eq!(
        format_cell_xml("D1", &CellValue::Text("  hi & bye".into()), None),
        "<c r=\"D1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">  hi &amp; bye</t></is></c>"
    );
    assert_eq!(
        format_cell_xml("E1", &CellValue::Number(15.0), Some("=SUM(A1:A5)")),
        "<c r=\"E1\"><f>SUM(A1:A5)</f><v>15</v></c>"
    );
}

#[test]
fn lossless_package_round_trip_with_passthrough_and_metadata() {
    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1904);
    pkg.defined_names
        .push(NamedRange::workbook("TaxRate", "Sheet1!$A$1"));

    let mut s1 = SheetModel::new("Summary");
    s1.set_cell(CellCoord::new(1, 1).unwrap(), CellValue::Number(0.2), None);
    s1.set_cell(
        CellCoord::new(2, 1).unwrap(),
        CellValue::Text("  leading & trailing  ".into()),
        None,
    );
    s1.set_cell(CellCoord::new(3, 1).unwrap(), CellValue::Bool(true), None);
    s1.set_cell(
        CellCoord::new(4, 1).unwrap(),
        CellValue::Error(CellError::Spill),
        None,
    );
    s1.set_cell(
        CellCoord::new(5, 1).unwrap(),
        CellValue::Number(10.5),
        Some("=SUM(A1,10.3)".into()),
    );
    s1.merges.push("B1:C2".into());
    s1.hidden_rows.push(7);
    s1.hidden_cols.push(3);
    pkg.sheets.push(s1);

    let metadata_xml = b"<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cm/></metadata>".to_vec();
    let custom_chart = b"<c:chartSpace><c:title/></c:chartSpace>".to_vec();
    pkg.passthrough_parts
        .insert("xl/metadata.xml".into(), metadata_xml.clone());
    pkg.passthrough_parts
        .insert("xl/charts/chart1.xml".into(), custom_chart.clone());

    let bytes = write_package(&pkg).expect("write package");
    let loaded = read_package(&bytes, &ZipLimits::default()).expect("read package");

    assert_eq!(loaded.kind, PackageKind::Xlsx);
    assert_eq!(loaded.date_system, DateSystem::Date1904);
    assert_eq!(loaded.defined_names.len(), 1);
    assert_eq!(loaded.defined_names[0].name, "TaxRate");
    assert_eq!(loaded.sheets.len(), 1);

    let ls = &loaded.sheets[0];
    assert_eq!(ls.name, "Summary");
    assert_eq!(ls.merges, vec!["B1:C2".to_owned()]);
    assert_eq!(ls.hidden_rows, vec![7]);
    assert_eq!(ls.hidden_cols, vec![3]);
    assert_eq!(
        ls.get_value(CellCoord::new(2, 1).unwrap()),
        CellValue::Text("  leading & trailing  ".into())
    );
    assert_eq!(
        ls.get_value(CellCoord::new(4, 1).unwrap()),
        CellValue::Error(CellError::Spill)
    );
    assert_eq!(
        ls.get_formula(CellCoord::new(5, 1).unwrap()),
        Some("SUM(A1,10.3)")
    );
    assert_eq!(
        ls.get_value(CellCoord::new(5, 1).unwrap()),
        CellValue::Number(10.5)
    );
    assert_eq!(
        loaded.passthrough_parts.get("xl/metadata.xml"),
        Some(&metadata_xml)
    );
    assert_eq!(
        loaded.passthrough_parts.get("xl/charts/chart1.xml"),
        Some(&custom_chart)
    );
}

#[test]
fn zip_bomb_exact_ratio_and_lying_stored_uncompressed_size() {
    use std::collections::BTreeMap;
    use xlsx_io::{read_zip_store, write_zip_store};
    // Regression #17: 7201 / 24 with max_compression_ratio=300 must fail (exact multiply).
    let limits = ZipLimits {
        max_compression_ratio: 300,
        ..ZipLimits::default()
    };
    assert!(check_zip_bomb(24, 7200, 0, 0, &limits).is_ok());
    assert!(matches!(
        check_zip_bomb(24, 7201, 0, 0, &limits),
        Err(PackageError::ZipBomb(_))
    ));

    // Regression #1: stored entry (100 bytes) lying with uncompressed_size=0 in header
    // must be rejected when max_entry_uncompressed_bytes=10.
    let payload = vec![b'A'; 100];
    let mut map = BTreeMap::new();
    map.insert("x.xml".to_owned(), payload.clone());
    let mut zip = write_zip_store(&map).unwrap();
    // Overwrite uncompressed_size (offset 22 in local header, and in CD header at offset 24 after CD sig).
    zip[22..26].copy_from_slice(&0u32.to_le_bytes());
    let cd_sig = [0x50u8, 0x4B, 0x01, 0x02];
    let cd_pos = zip.windows(4).position(|w| w == cd_sig).unwrap();
    zip[cd_pos + 24..cd_pos + 28].copy_from_slice(&0u32.to_le_bytes());

    let strict = ZipLimits {
        max_entry_uncompressed_bytes: 10,
        max_total_uncompressed_bytes: 10,
        ..ZipLimits::default()
    };
    assert!(matches!(
        read_zip_store(&zip, &strict),
        Err(PackageError::ZipBomb(_))
    ));
}
