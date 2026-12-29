#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use engine_core::CellCoord;
use xlsx_io::{read_package, read_zip_store, write_package, write_zip_deflate, ZipLimits};

fn rels_xml(body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>"
    )
    .into_bytes()
}

#[test]
fn chartsheet_and_non_chart_drawing_round_trip_verbatim() {
    let cs_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><chartsheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetViews><sheetView workbookViewId="0"/></sheetViews><drawing r:id="rId2"/></chartsheet>"#;
    let cs_rels = rels_xml(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/printerSettings" Target="../printerSettings/printerSettings1.bin"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing2.xml"/>"#,
    );
    let non_chart_drawing = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="1200000" cy="400000"/><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="2" name="Banner"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>"#;
    let non_chart_drawing_rels = rels_xml(
        r##"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#'Summary'!A1"/>"##,
    );
    let cs_drawing = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="8000000" cy="5000000"/><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="7" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="8000000" cy="5000000"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#;
    let cs_drawing_rels = rels_xml(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/>"#,
    );
    let cs_chart = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Series1</c:v></c:tx><c:val><c:numRef><c:f>Data!$A$1:$A$2</c:f></c:numRef></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;
    let printer_bin = b"\x01\x02\x03\x04PRINTER";

    let ws_chart_drawing = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><xdr:twoCellAnchor><xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>8</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>12</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="WsChart"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1800000"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rIdC1"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#;
    let ws_chart_drawing_rels = rels_xml(
        r#"<Relationship Id="rIdC1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart99.xml"/>"#,
    );
    let ws_chart = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Summary Chart</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:lineChart><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Trend</c:v></c:tx><c:val><c:numRef><c:f>Data!$A$1:$A$2</c:f></c:numRef></c:val></c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>"#;

    let mut parts = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".to_owned(),
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Default Extension="bin" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.printerSettings"/>"#,
            r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
            r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            r#"<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            r#"<Override PartName="/xl/chartsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml"/>"#,
            r#"<Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
            r#"<Override PartName="/xl/drawings/drawing2.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
            r#"<Override PartName="/xl/drawings/drawing99.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
            r#"<Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#,
            r#"<Override PartName="/xl/charts/chart99.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#,
            r#"</Types>"#,
        )
        .as_bytes()
        .to_vec(),
    );
    parts.insert(
        "_rels/.rels".to_owned(),
        rels_xml(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#),
    );
    parts.insert(
        "xl/workbook.xml".to_owned(),
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheets>"#,
            r#"<sheet name="Data" sheetId="1" r:id="rId1"/>"#,
            r#"<sheet name="ChartTab" sheetId="2" r:id="rId2"/>"#,
            r#"<sheet name="Summary" sheetId="3" r:id="rId3"/>"#,
            r#"</sheets>"#,
            r#"</workbook>"#,
        )
        .as_bytes()
        .to_vec(),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".to_owned(),
        rels_xml(concat!(
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet1.xml"/>"#,
            r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>"#,
        )),
    );
    parts.insert(
        "xl/worksheets/sheet1.xml".to_owned(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>10</v></c></row><row r="2"><c r="A2"><v>20</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>"#.to_vec(),
    );
    parts.insert(
        "xl/worksheets/_rels/sheet1.xml.rels".to_owned(),
        rels_xml(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>"#),
    );
    parts.insert(
        "xl/worksheets/sheet2.xml".to_owned(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>99</v></c></row></sheetData><drawing r:id="rId5"/></worksheet>"#.to_vec(),
    );
    parts.insert(
        "xl/worksheets/_rels/sheet2.xml.rels".to_owned(),
        rels_xml(r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing99.xml"/>"#),
    );
    parts.insert("xl/chartsheets/sheet1.xml".to_owned(), cs_xml.to_vec());
    parts.insert("xl/chartsheets/_rels/sheet1.xml.rels".to_owned(), cs_rels.clone());
    parts.insert("xl/drawings/drawing1.xml".to_owned(), non_chart_drawing.to_vec());
    parts.insert(
        "xl/drawings/_rels/drawing1.xml.rels".to_owned(),
        non_chart_drawing_rels.clone(),
    );
    parts.insert("xl/drawings/drawing2.xml".to_owned(), cs_drawing.to_vec());
    parts.insert("xl/drawings/_rels/drawing2.xml.rels".to_owned(), cs_drawing_rels.clone());
    parts.insert("xl/drawings/drawing99.xml".to_owned(), ws_chart_drawing.to_vec());
    parts.insert(
        "xl/drawings/_rels/drawing99.xml.rels".to_owned(),
        ws_chart_drawing_rels,
    );
    parts.insert("xl/charts/chart1.xml".to_owned(), cs_chart.to_vec());
    parts.insert("xl/charts/chart99.xml".to_owned(), ws_chart.to_vec());
    parts.insert(
        "xl/printerSettings/printerSettings1.bin".to_owned(),
        printer_bin.to_vec(),
    );

    let input_zip = write_zip_deflate(&parts).expect("write input zip");
    let pkg = read_package(&input_zip, &ZipLimits::default()).expect("read_package");

    // Only the two worksheets are modeled in pkg.sheets; the chartsheet is preserved verbatim.
    assert_eq!(pkg.sheets.len(), 2);
    assert_eq!(pkg.sheets[0].name, "Data");
    assert_eq!(pkg.sheets[1].name, "Summary");
    assert_eq!(pkg.sheets[1].charts.len(), 1);
    assert_eq!(pkg.passthrough_sheet_tags.len(), 1);
    assert_eq!(pkg.passthrough_sheet_tags[0].0, 1);

    let saved = write_package(&pkg).expect("write_package");
    let out = read_zip_store(&saved, &ZipLimits::default()).expect("read output zip");

    // Byte-for-byte preservation of chartsheet, non-chart drawing, their _rels, and linked parts.
    assert_eq!(out.get("xl/chartsheets/sheet1.xml").unwrap().as_slice(), cs_xml);
    assert_eq!(
        out.get("xl/chartsheets/_rels/sheet1.xml.rels").unwrap().as_slice(),
        cs_rels.as_slice()
    );
    assert_eq!(
        out.get("xl/drawings/drawing1.xml").unwrap().as_slice(),
        non_chart_drawing
    );
    assert_eq!(
        out.get("xl/drawings/_rels/drawing1.xml.rels").unwrap().as_slice(),
        non_chart_drawing_rels.as_slice()
    );
    assert_eq!(out.get("xl/drawings/drawing2.xml").unwrap().as_slice(), cs_drawing);
    assert_eq!(
        out.get("xl/drawings/_rels/drawing2.xml.rels").unwrap().as_slice(),
        cs_drawing_rels.as_slice()
    );
    assert_eq!(out.get("xl/charts/chart1.xml").unwrap().as_slice(), cs_chart);
    assert_eq!(
        out.get("xl/printerSettings/printerSettings1.bin").unwrap().as_slice(),
        printer_bin
    );

    // Non-chart worksheet drawing link and relationship survive on sheet1.
    let s1 = std::str::from_utf8(out.get("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let s1_rels =
        std::str::from_utf8(out.get("xl/worksheets/_rels/sheet1.xml.rels").unwrap()).unwrap();
    assert!(s1.contains(r#"<drawing r:id="rId1"/>"#), "sheet1 lost drawing ref: {s1}");
    assert!(
        s1_rels.contains(r#"Target="../drawings/drawing1.xml""#),
        "sheet1.xml.rels lost drawing rel: {s1_rels}"
    );

    // Workbook preserves tab order and non-colliding sheetIds with chartsheet r:id intact.
    let wb = std::str::from_utf8(out.get("xl/workbook.xml").unwrap()).unwrap();
    let data_pos = wb.find(r#"name="Data""#).expect("Data tab");
    let chart_pos = wb.find(r#"name="ChartTab""#).expect("ChartTab tab");
    let summary_pos = wb.find(r#"name="Summary""#).expect("Summary tab");
    assert!(data_pos < chart_pos && chart_pos < summary_pos, "tab order broken: {wb}");
    assert!(
        wb.contains(r#"r:id="rId2""#) && wb.contains(r#"sheetId="3""#),
        "chartsheet sheetId collided or r:id changed: {wb}"
    );
    let wb_rels = std::str::from_utf8(out.get("xl/_rels/workbook.xml.rels").unwrap()).unwrap();
    assert!(
        wb_rels.contains(r#"Id="rId2""#) && wb_rels.contains(r#"Target="chartsheets/sheet1.xml""#),
        "chartsheet rel missing: {wb_rels}"
    );

    // Content Types keep preserved overrides and drop stale consumed ones without duplicates.
    let ct = std::str::from_utf8(out.get("[Content_Types].xml").unwrap()).unwrap();
    assert_eq!(ct.matches("/xl/drawings/drawing1.xml").count(), 1, "drawing1 CT: {ct}");
    assert_eq!(ct.matches("/xl/drawings/drawing2.xml").count(), 1, "drawing2 CT: {ct}");
    assert_eq!(ct.matches("/xl/chartsheets/sheet1.xml").count(), 1, "chartsheet CT: {ct}");
    assert_eq!(ct.matches("/xl/charts/chart1.xml").count(), 1, "chart1 CT: {ct}");
    assert!(!ct.contains("/xl/drawings/drawing99.xml"), "stale drawing99 CT leaked: {ct}");
    assert!(!ct.contains("/xl/charts/chart99.xml"), "stale chart99 CT leaked: {ct}");

    // Modeled worksheet chart was emitted under non-colliding paths (drawing3.xml / chart2.xml).
    assert!(out.contains_key("xl/drawings/drawing3.xml"));
    assert!(out.contains_key("xl/charts/chart2.xml"));

    // Second round-trip remains intact.
    let pkg2 = read_package(&saved, &ZipLimits::default()).expect("second read_package");
    assert_eq!(pkg2.sheets.len(), 2);
    assert_eq!(pkg2.passthrough_sheet_tags.len(), 1);
    assert_eq!(
        pkg2.sheets[0].get_value(CellCoord::new(1, 1).unwrap()),
        engine_core::CellValue::Number(10.0)
    );
    let saved2 = write_package(&pkg2).expect("second write_package");
    let out2 = read_zip_store(&saved2, &ZipLimits::default()).expect("read second output zip");
    assert_eq!(out2.get("xl/chartsheets/sheet1.xml").unwrap().as_slice(), cs_xml);
    assert_eq!(
        out2.get("xl/drawings/drawing1.xml").unwrap().as_slice(),
        non_chart_drawing
    );
    assert_eq!(
        out2.get("xl/drawings/_rels/drawing1.xml.rels").unwrap().as_slice(),
        non_chart_drawing_rels.as_slice()
    );
}
