#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use engine_core::{parse_a1_ref, CellRange1, CellValue, Col1, DateSystem, Row1};
use xlsx_io::{
    read_package, read_zip_store, write_package, write_zip_store, ChartAnchor, ChartSeriesSpec,
    PackageKind, SheetChartSpec, SheetModel, WorkbookPackage, ZipLimits,
};

fn z(xml: &str) -> Vec<u8> {
    xml.as_bytes().to_vec()
}

fn rels(body: &str) -> Vec<u8> {
    z(&format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>"
    ))
}

fn fixture_rels_driven_package() -> Vec<u8> {
    let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    parts.insert(
        "[Content_Types].xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/customSheet.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
<Override PartName="/xl/comments/commentsA.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/>
<Override PartName="/xl/drawings/drawingA.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>
<Override PartName="/xl/charts/chartA.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>
<Override PartName="/xl/charts/chartB.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>
<Override PartName="/xl/tables/table1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/>
<Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
</Types>"#),
    );
    parts.insert(
        "_rels/.rels".into(),
        rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#),
    );
    parts.insert(
        "xl/workbook.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheets><sheet name="Data" sheetId="7" r:id="rId9"/></sheets>
<customWorkbookTag foo="bar"/>
</workbook>"#),
    );
    parts.insert(
        "xl/_rels/workbook.xml.rels".into(),
        rels(
            r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/customSheet.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
        ),
    );
    parts.insert(
        "xl/theme/theme1.xml".into(),
        z(r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office"/>"#),
    );
    parts.insert(
        "xl/styles.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<numFmts count="1"><numFmt numFmtId="164" formatCode="0.000"/></numFmts>
<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>
<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
<cellXfs count="6">
<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
<xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="10" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="4" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="9" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
</cellXfs>
<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>"#),
    );
    parts.insert(
        "xl/sharedStrings.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2">
<si><t>Plain</t></si>
<si><r><rPr><b/></rPr><t>Bold</t></r><r><t xml:space="preserve"> Tail</t></r></si>
</sst>"#),
    );
    parts.insert(
        "xl/worksheets/customSheet.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheetProtection sheet="1" objects="1" scenarios="1"/>
<sheetData>
<row r="1" ht="30" customHeight="1">
<c r="A1" t="s"><v>0</v></c>
<c r="B1" t="s" s="3"><v>1</v></c>
<c r="C1" s="1"><v>46380</v></c>
<c r="D1" s="2"><v>0.125</v></c>
<c r="E1" s="4"><v>1234.5</v></c>
<c r="F1"><f t="shared" ref="F1:F2" si="0">A1&amp;"!"</f><v>0</v></c>
<c r="G1" s="5"><v>7</v></c>
</row>
<row r="2">
<c r="A2"><v>42</v></c>
<c r="F2"><f t="shared" si="0"/><v>84</v></c>
</row>
<row r="3">
<c r="A3"><f t="array" ref="A3:A4">B1:B2</f><v>0</v></c>
</row>
</sheetData>
<dataValidations count="1"><dataValidation type="list" sqref="A1"><formula1>"Yes,No"</formula1></dataValidation></dataValidations>
<hyperlinks><hyperlink ref="A1" r:id="rId5"/></hyperlinks>
<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>
<customWorksheetTag flag="yes"><nested/></customWorksheetTag>
<tableParts count="1"><tablePart r:id="rId4"/></tableParts>
</worksheet>"#),
    );
    parts.insert(
        "xl/worksheets/_rels/customSheet.xml.rels".into(),
        rels(
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/commentsA.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing" Target="../drawings/vmlA.vml"/>
<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawingA.xml"/>
<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/>
<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/>"#,
        ),
    );
    parts.insert(
        "xl/comments/commentsA.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><authors><author>Reviewer</author></authors><commentList><comment ref="B1" authorId="0"><text><r><t>Check</t></r></text></comment></commentList></comments>"#),
    );
    parts.insert("xl/drawings/vmlA.vml".into(), z("<xml/>"));
    parts.insert(
        "xl/drawings/drawingA.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<xdr:oneCellAnchor>
<xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>
<xdr:ext cx="3810000" cy="1905000"/>
<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="3810000" cy="1905000"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rIdChart1"/></a:graphicData></a:graphic></xdr:graphicFrame>
<xdr:clientData/>
</xdr:oneCellAnchor>
<xdr:absoluteAnchor>
<xdr:pos x="1905000" y="952500"/>
<xdr:ext cx="2857500" cy="1428750"/>
<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="Chart 2"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="2857500" cy="1428750"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rIdChart2"/></a:graphicData></a:graphic></xdr:graphicFrame>
<xdr:clientData/>
</xdr:absoluteAnchor>
</xdr:wsDr>"#),
    );
    parts.insert(
        "xl/drawings/_rels/drawingA.xml.rels".into(),
        rels(
            r#"<Relationship Id="rIdChart1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chartA.xml"/>
<Relationship Id="rIdChart2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chartB.xml"/>"#,
        ),
    );
    parts.insert(
        "xl/charts/chartA.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Two Series</a:t></a:r></a:p></c:rich></c:tx></c:title>
<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>
<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Plan</c:v></c:tx><c:val><c:numRef><c:f>Data!$B$1:$B$2</c:f></c:numRef></c:val></c:ser>
<c:ser><c:idx val="1"/><c:order val="1"/><c:tx><c:v>Actual</c:v></c:tx><c:val><c:numRef><c:f>Data!$C$1:$C$2</c:f></c:numRef></c:val></c:ser>
</c:barChart></c:plotArea></c:chart></c:chartSpace>"#),
    );
    parts.insert(
        "xl/charts/chartB.xml".into(),
        z(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>One Series</a:t></a:r></a:p></c:rich></c:tx></c:title>
<c:plotArea><c:lineChart><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Trend</c:v></c:tx><c:val><c:numRef><c:f>Data!$D$1:$D$3</c:f></c:numRef></c:val></c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>"#),
    );
    parts.insert(
        "xl/tables/table1.xml".into(),
        z(r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:B2"/>"#),
    );
    write_zip_store(&parts).expect("fixture zip")
}

#[test]
fn relationship_driven_loading_and_lossless_xml_roundtrip() {
    let bytes = fixture_rels_driven_package();
    let pkg = read_package(&bytes, &ZipLimits::default()).expect("read fixture");

    assert_eq!(pkg.kind, PackageKind::Xlsx);
    assert_eq!(pkg.date_system, DateSystem::Date1900);
    assert_eq!(pkg.sheets.len(), 1);
    assert!(pkg.extra_content_types.iter().any(|ct| ct.contains("/xl/tables/table1.xml")));
    assert!(pkg.extra_workbook_rels.iter().any(|rel| rel.contains("relationships/theme")));
    assert!(pkg.extra_workbook_xml.iter().any(|x| x.contains("customWorkbookTag")));
    assert!(pkg.passthrough_parts.contains_key("xl/tables/table1.xml"));
    assert!(pkg.passthrough_parts.contains_key("xl/theme/theme1.xml"));

    let sh = &pkg.sheets[0];
    assert_eq!(sh.name, "Data");
    let a1 = parse_a1_ref("A1").unwrap().coord;
    let b1 = parse_a1_ref("B1").unwrap().coord;
    let c1 = parse_a1_ref("C1").unwrap().coord;
    let d1 = parse_a1_ref("D1").unwrap().coord;
    let e1 = parse_a1_ref("E1").unwrap().coord;
    let f1 = parse_a1_ref("F1").unwrap().coord;
    let f2 = parse_a1_ref("F2").unwrap().coord;
    let g1 = parse_a1_ref("G1").unwrap().coord;
    let a3 = parse_a1_ref("A3").unwrap().coord;

    assert_eq!(sh.get_value(a1), CellValue::Text("Plain".into()));
    assert_eq!(sh.get_value(b1), CellValue::Text("Bold Tail".into()));
    assert_eq!(sh.get_value(c1), CellValue::number(46_380.0));
    assert_eq!(sh.cell_styles[&c1].num_fmt, "mm-dd-yy");
    assert_eq!(sh.cell_styles[&d1].num_fmt, "0.00%");
    assert_eq!(sh.cell_styles[&b1].num_fmt, "#,##0.00");
    assert_eq!(sh.cell_styles[&e1].num_fmt, "0.000");
    assert_eq!(sh.cell_styles[&g1].num_fmt, "0%");
    assert_eq!(sh.comments.len(), 1);
    assert_eq!(sh.comments[0].cell, "B1");
    assert_eq!(sh.comments[0].author, "Reviewer");
    assert_eq!(sh.comments[0].text, "Check");
    assert_eq!(sh.row_heights.get(&1), Some(&30.0));
    assert!(sh.sheet_protection_xml.as_deref().unwrap_or("").contains("sheetProtection"));
    assert!(sh.data_validations_xml.as_deref().unwrap_or("").contains("dataValidation"));
    assert!(sh.hyperlinks_xml.as_deref().unwrap_or("").contains("hyperlink"));
    assert!(sh.table_parts_xml.as_deref().unwrap_or("").contains("tableParts"));
    assert!(sh.extra_sheet_xml.iter().any(|x| x.contains("pageMargins")));
    assert!(sh.extra_sheet_xml.iter().any(|x| x.contains("customWorksheetTag")));
    assert!(sh.extra_sheet_rels.iter().any(|r| r.contains("relationships/table")));
    assert!(sh.extra_sheet_rels.iter().any(|r| r.contains("relationships/hyperlink")));
    assert!(sh.rich_strings.get(&b1).unwrap().contains("<rPr><b/></rPr>"));
    assert!(sh.formula_xml.get(&f1).unwrap().contains("t=\"shared\""));
    assert!(sh.formula_xml.get(&f2).unwrap().contains("t=\"shared\""));
    assert!(sh.formula_xml.get(&a3).unwrap().contains("t=\"array\""));
    assert_eq!(sh.get_formula(f1), Some("A1&\"!\""));
    assert_eq!(sh.get_formula(f2), None);

    assert_eq!(sh.charts.len(), 2);
    assert_eq!(sh.charts[0].title, "Two Series");
    assert_eq!(sh.charts[1].title, "One Series");
    assert_eq!(sh.chart_anchors.get(&0), Some(&ChartAnchor::OneCell));
    assert_eq!(sh.chart_anchors.get(&1), Some(&ChartAnchor::Absolute));
    assert_eq!(sh.chart_series[&0].len(), 2);
    assert_eq!(sh.chart_series[&0][0].title, "Plan");
    assert_eq!(sh.chart_series[&0][1].title, "Actual");
    assert_eq!(
        (
            sh.chart_series[&0][1].range.start_row.get(),
            sh.chart_series[&0][1].range.start_col.get(),
            sh.chart_series[&0][1].range.end_row.get(),
            sh.chart_series[&0][1].range.end_col.get(),
        ),
        (1, 3, 2, 3)
    );
    assert_eq!(sh.chart_series[&1][0].title, "Trend");

    let rewritten = write_package(&pkg).expect("write rewritten");
    let out = read_package(&rewritten, &ZipLimits::default()).expect("read rewritten");
    let r = &out.sheets[0];
    assert_eq!(r.name, "Data");
    assert_eq!(r.get_value(a1), CellValue::Text("Plain".into()));
    assert_eq!(r.get_value(b1), CellValue::Text("Bold Tail".into()));
    assert_eq!(r.cell_styles[&c1].num_fmt, "mm-dd-yy");
    assert_eq!(r.cell_styles[&d1].num_fmt, "0.00%");
    assert_eq!(r.cell_styles[&b1].num_fmt, "#,##0.00");
    assert_eq!(r.cell_styles[&e1].num_fmt, "0.000");
    assert_eq!(r.cell_styles[&g1].num_fmt, "0%");
    assert_eq!(r.comments.len(), 1);
    assert_eq!(r.row_heights.get(&1), Some(&30.0));
    assert!(r.sheet_protection_xml.as_deref().unwrap_or("").contains("sheetProtection"));
    assert!(r.data_validations_xml.as_deref().unwrap_or("").contains("dataValidation"));
    assert!(r.hyperlinks_xml.as_deref().unwrap_or("").contains("hyperlink"));
    assert!(r.table_parts_xml.as_deref().unwrap_or("").contains("tableParts"));
    assert!(r.extra_sheet_xml.iter().any(|x| x.contains("pageMargins")));
    assert!(r.extra_sheet_xml.iter().any(|x| x.contains("customWorksheetTag")));
    assert!(r.extra_sheet_rels.iter().any(|rel| rel.contains("relationships/table")));
    assert!(r.extra_sheet_rels.iter().any(|rel| rel.contains("relationships/hyperlink")));
    assert!(r.rich_strings.get(&b1).unwrap().contains("<rPr><b/></rPr>"));
    assert!(r.formula_xml.get(&f1).unwrap().contains("t=\"shared\""));
    assert!(r.formula_xml.get(&f2).unwrap().contains("t=\"shared\""));
    assert!(r.formula_xml.get(&a3).unwrap().contains("t=\"array\""));
    assert_eq!(r.chart_series[&0].len(), 2);
    assert_eq!(r.chart_series[&0][1].title, "Actual");
    assert_eq!(r.chart_anchors.get(&0), Some(&ChartAnchor::OneCell));
    assert_eq!(r.chart_anchors.get(&1), Some(&ChartAnchor::Absolute));
    assert!(out.extra_content_types.iter().any(|ct| ct.contains("/xl/tables/table1.xml")));
    assert!(out.extra_workbook_rels.iter().any(|rel| rel.contains("relationships/theme")));
    assert!(out.extra_workbook_xml.iter().any(|x| x.contains("customWorkbookTag")));
    assert_eq!(
        out.passthrough_parts.get("xl/tables/table1.xml").map(Vec::as_slice),
        Some(&z(r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:B2"/>"#)[..])
    );

    let parts = read_zip_store(&rewritten, &ZipLimits::default()).expect("unzip");
    let styles = String::from_utf8(parts["xl/styles.xml"].clone()).unwrap();
    assert!(styles.contains("numFmtId=\"14\""), "{styles}");
    assert!(styles.contains("numFmtId=\"10\""), "{styles}");
    assert!(styles.contains("numFmtId=\"4\""), "{styles}");
    assert!(styles.contains("numFmtId=\"9\""), "{styles}");
    assert!(styles.contains("numFmtId=\"164\" formatCode=\"0.000\""), "{styles}");
    let chart_a = String::from_utf8(parts["xl/charts/chart1.xml"].clone()).unwrap();
    assert_eq!(chart_a.matches("<c:ser>").count(), 2, "{chart_a}");
    assert!(chart_a.contains("'Data'!$B$1:$B$2"), "{chart_a}");
    assert!(chart_a.contains("'Data'!$C$1:$C$2"), "{chart_a}");
    let drawing = String::from_utf8(parts["xl/drawings/drawing1.xml"].clone()).unwrap();
    assert!(drawing.contains("oneCellAnchor"), "{drawing}");
    assert!(drawing.contains("absoluteAnchor"), "{drawing}");
    let sheet_rels = String::from_utf8(parts["xl/worksheets/_rels/sheet1.xml.rels"].clone()).unwrap();
    assert!(sheet_rels.contains("relationships/table"), "{sheet_rels}");
    assert!(sheet_rels.contains("relationships/hyperlink"), "{sheet_rels}");
}

#[test]
fn direct_writer_uses_builtin_numfmt_ids_and_multi_series_anchors() {
    let mut sh = SheetModel::new("Sheet1");
    let c1 = parse_a1_ref("A1").unwrap().coord;
    let c2 = parse_a1_ref("A2").unwrap().coord;
    let c3 = parse_a1_ref("A3").unwrap().coord;
    let c4 = parse_a1_ref("A4").unwrap().coord;
    sh.set_cell(c1, CellValue::number(46_380.0), None);
    sh.set_cell(c2, CellValue::number(0.125), None);
    sh.set_cell(c3, CellValue::number(1_234.5), None);
    sh.set_cell(c4, CellValue::number(7.0), None);
    let mut st = xlsx_io::CellStyleSpec::default();
    st.num_fmt = "mm-dd-yy".into();
    sh.cell_styles.insert(c1, st);
    let mut st = xlsx_io::CellStyleSpec::default();
    st.num_fmt = "0.00%".into();
    sh.cell_styles.insert(c2, st);
    let mut st = xlsx_io::CellStyleSpec::default();
    st.num_fmt = "#,##0.00".into();
    sh.cell_styles.insert(c3, st);
    let mut st = xlsx_io::CellStyleSpec::default();
    st.num_fmt = "0.000".into();
    sh.cell_styles.insert(c4, st);

    sh.charts.push(SheetChartSpec {
        title: "Multi".into(),
        chart_type: 1,
        range: CellRange1::new(
            Row1::new(1).unwrap(),
            Col1::new(2).unwrap(),
            Row1::new(3).unwrap(),
            Col1::new(2).unwrap(),
        ),
        pos_x: 74.0,
        pos_y: 40.0,
        width: 400.0,
        height: 200.0,
    });
    sh.chart_series.insert(
        0,
        vec![
            ChartSeriesSpec {
                title: "First".into(),
                range: CellRange1::new(
                    Row1::new(1).unwrap(),
                    Col1::new(2).unwrap(),
                    Row1::new(3).unwrap(),
                    Col1::new(2).unwrap(),
                ),
            },
            ChartSeriesSpec {
                title: "Second".into(),
                range: CellRange1::new(
                    Row1::new(1).unwrap(),
                    Col1::new(3).unwrap(),
                    Row1::new(3).unwrap(),
                    Col1::new(3).unwrap(),
                ),
            },
        ],
    );
    sh.chart_anchors.insert(0, ChartAnchor::OneCell);
    sh.charts.push(SheetChartSpec {
        title: "Abs".into(),
        chart_type: 0,
        range: CellRange1::new(
            Row1::new(1).unwrap(),
            Col1::new(2).unwrap(),
            Row1::new(3).unwrap(),
            Col1::new(2).unwrap(),
        ),
        pos_x: 200.0,
        pos_y: 100.0,
        width: 300.0,
        height: 150.0,
    });
    sh.chart_anchors.insert(1, ChartAnchor::Absolute);

    let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
    pkg.sheets.push(sh);
    let bytes = write_package(&pkg).expect("write");
    let parts = read_zip_store(&bytes, &ZipLimits::default()).expect("unzip");
    let styles = String::from_utf8(parts["xl/styles.xml"].clone()).unwrap();
    assert!(!styles.contains("formatCode=\"mm-dd-yy\""), "{styles}");
    assert!(!styles.contains("formatCode=\"0.00%\""), "{styles}");
    assert!(styles.contains("numFmtId=\"14\""), "{styles}");
    assert!(styles.contains("numFmtId=\"10\""), "{styles}");
    assert!(styles.contains("numFmtId=\"4\""), "{styles}");
    assert!(styles.contains("numFmtId=\"164\" formatCode=\"0.000\""), "{styles}");
    let chart1 = String::from_utf8(parts["xl/charts/chart1.xml"].clone()).unwrap();
    assert_eq!(chart1.matches("<c:ser>").count(), 2, "{chart1}");
    let drawing = String::from_utf8(parts["xl/drawings/drawing1.xml"].clone()).unwrap();
    assert!(drawing.contains("oneCellAnchor"), "{drawing}");
    assert!(drawing.contains("absoluteAnchor"), "{drawing}");

    let loaded = read_package(&bytes, &ZipLimits::default()).expect("read");
    let out = &loaded.sheets[0];
    assert_eq!(out.cell_styles[&c1].num_fmt, "mm-dd-yy");
    assert_eq!(out.cell_styles[&c2].num_fmt, "0.00%");
    assert_eq!(out.cell_styles[&c3].num_fmt, "#,##0.00");
    assert_eq!(out.cell_styles[&c4].num_fmt, "0.000");
    assert_eq!(out.chart_series[&0].len(), 2);
    assert_eq!(out.chart_series[&0][1].title, "Second");
    assert_eq!(out.chart_anchors.get(&0), Some(&ChartAnchor::OneCell));
    assert_eq!(out.chart_anchors.get(&1), Some(&ChartAnchor::Absolute));
}
