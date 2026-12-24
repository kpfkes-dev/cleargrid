#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use engine_core::{parse_a1_ref, parse_error_code, CellCoord, CellError, CellValue, DateSystem, NamedRange};

use crate::security::{validate_xml_safety, xml_escape, xml_unescape, PackageError, ZipLimits};
use crate::zip_store::{read_zip_store, write_zip_store};

pub const CT_XLSX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
pub const CT_XLTX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Xlsx,
    Xltx,
}

pub fn content_type_for_ext(ext: &str) -> Result<&'static str, PackageError> {
    match ext.to_ascii_lowercase().trim_start_matches('.') {
        "xlsx" => Ok(CT_XLSX),
        "xltx" => Ok(CT_XLTX),
        other => Err(PackageError::UnsupportedExt(other.to_owned())),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellEntry {
    pub value: CellValue,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetModel {
    pub name: String,
    pub visibility: String,
    pub cells: BTreeMap<CellCoord, CellEntry>,
    pub merges: Vec<String>,
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u32>,
}

impl SheetModel {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visibility: "visible".to_owned(),
            cells: BTreeMap::new(),
            merges: Vec::new(),
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
        }
    }

    pub fn set_cell(&mut self, coord: CellCoord, value: CellValue, formula: Option<String>) {
        let canonical = formula.map(|f| f.strip_prefix('=').unwrap_or(&f).to_owned());
        self.cells.insert(
            coord,
            CellEntry {
                value,
                formula: canonical,
            },
        );
    }

    pub fn get_value(&self, coord: CellCoord) -> CellValue {
        self.cells
            .get(&coord)
            .map(|c| c.value.clone())
            .unwrap_or(CellValue::Empty)
    }

    pub fn get_formula(&self, coord: CellCoord) -> Option<&str> {
        self.cells.get(&coord).and_then(|c| c.formula.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkbookPackage {
    pub kind: PackageKind,
    pub date_system: DateSystem,
    pub sheets: Vec<SheetModel>,
    pub defined_names: Vec<NamedRange>,
    /// Unknown/unmodeled OOXML parts preserved byte-for-byte on round-trip.
    pub passthrough_parts: BTreeMap<String, Vec<u8>>,
}

impl WorkbookPackage {
    pub fn new(kind: PackageKind, date_system: DateSystem) -> Self {
        Self {
            kind,
            date_system,
            sheets: Vec::new(),
            defined_names: Vec::new(),
            passthrough_parts: BTreeMap::new(),
        }
    }
}

/// Formats a single OOXML `<c ...>...</c>` cell element.
pub fn format_cell_xml(coord_ref: &str, value: &CellValue, formula: Option<&str>) -> String {
    if let Some(raw_f) = formula {
        let clean_f = xml_escape(raw_f.strip_prefix('=').unwrap_or(raw_f));
        return match value {
            CellValue::Number(n) => {
                let norm = if *n == 0.0 { 0.0 } else { *n };
                format!("<c r=\"{coord_ref}\"><f>{clean_f}</f><v>{norm}</v></c>")
            }
            CellValue::Bool(b) => {
                let v = if *b { "1" } else { "0" };
                format!("<c r=\"{coord_ref}\" t=\"b\"><f>{clean_f}</f><v>{v}</v></c>")
            }
            CellValue::Error(e) => {
                format!("<c r=\"{coord_ref}\" t=\"e\"><f>{clean_f}</f><v>{}</v></c>", e.as_str())
            }
            CellValue::Text(s) => {
                format!("<c r=\"{coord_ref}\" t=\"str\"><f>{clean_f}</f><v>{}</v></c>", xml_escape(s))
            }
            _ => format!("<c r=\"{coord_ref}\"><f>{clean_f}</f></c>"),
        };
    }

    match value {
        CellValue::Number(n) => {
            let norm = if *n == 0.0 { 0.0 } else { *n };
            format!("<c r=\"{coord_ref}\"><v>{norm}</v></c>")
        }
        CellValue::Bool(b) => {
            let v = if *b { "1" } else { "0" };
            format!("<c r=\"{coord_ref}\" t=\"b\"><v>{v}</v></c>")
        }
        CellValue::Error(e) => {
            format!("<c r=\"{coord_ref}\" t=\"e\"><v>{}</v></c>", e.as_str())
        }
        CellValue::Text(s) => {
            format!(
                "<c r=\"{coord_ref}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                xml_escape(s)
            )
        }
        CellValue::Empty | CellValue::Array { .. } | CellValue::Image(_) => {
            format!("<c r=\"{coord_ref}\"/>")
        }
    }
}

/// Serializes a `WorkbookPackage` to a stored ECMA-376 ZIP package with lossless passthrough.
pub fn write_package(pkg: &WorkbookPackage) -> Result<Vec<u8>, PackageError> {
    let mut parts = pkg.passthrough_parts.clone();

    let main_ct = match pkg.kind {
        PackageKind::Xlsx => CT_XLSX,
        PackageKind::Xltx => CT_XLTX,
    };

    let mut ct_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    );
    ct_xml.push_str(&format!(
        "<Override PartName=\"/xl/workbook.xml\" ContentType=\"{main_ct}\"/>"
    ));
    for i in 0..pkg.sheets.len() {
        ct_xml.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
    }
    ct_xml.push_str("</Types>");
    parts.insert("[Content_Types].xml".to_owned(), ct_xml.into_bytes());

    parts.insert(
        "_rels/.rels".to_owned(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>".to_vec(),
    );

    let mut wb_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for i in 0..pkg.sheets.len() {
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
            i + 1,
            i + 1
        ));
    }
    wb_rels.push_str("</Relationships>");
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), wb_rels.into_bytes());

    let date1904 = if pkg.date_system == DateSystem::Date1904 { "1" } else { "0" };
    let mut wb_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<workbookPr date1904=\"{date1904}\"/><sheets>"
    );
    for (i, s) in pkg.sheets.iter().enumerate() {
        wb_xml.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{}\" state=\"{}\" r:id=\"rId{}\"/>",
            xml_escape(&s.name),
            i + 1,
            xml_escape(&s.visibility),
            i + 1
        ));
    }
    wb_xml.push_str("</sheets>");
    if !pkg.defined_names.is_empty() {
        wb_xml.push_str("<definedNames>");
        for nr in &pkg.defined_names {
            let scope_attr = match nr.scope_sheet {
                Some(idx) => format!(" localSheetId=\"{idx}\""),
                None => String::new(),
            };
            wb_xml.push_str(&format!(
                "<definedName name=\"{}\"{scope_attr}>{}</definedName>",
                xml_escape(&nr.name),
                xml_escape(&nr.refers_to)
            ));
        }
        wb_xml.push_str("</definedNames>");
    }
    wb_xml.push_str("</workbook>");
    parts.insert("xl/workbook.xml".to_owned(), wb_xml.into_bytes());

    for (i, s) in pkg.sheets.iter().enumerate() {
        let mut s_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
        );
        if !s.hidden_cols.is_empty() {
            s_xml.push_str("<cols>");
            for &c in &s.hidden_cols {
                s_xml.push_str(&format!("<col min=\"{c}\" max=\"{c}\" hidden=\"1\"/>"));
            }
            s_xml.push_str("</cols>");
        }
        s_xml.push_str("<sheetData>");

        let mut rows: BTreeMap<u32, Vec<(CellCoord, &CellEntry)>> = BTreeMap::new();
        for (&coord, entry) in &s.cells {
            rows.entry(coord.row).or_default().push((coord, entry));
        }
        for &hr in &s.hidden_rows {
            rows.entry(hr).or_default();
        }
        for (r, cells) in rows {
            let hidden_attr = if s.hidden_rows.contains(&r) {
                " hidden=\"1\""
            } else {
                ""
            };
            s_xml.push_str(&format!("<row r=\"{r}\"{hidden_attr}>"));
            for (coord, entry) in cells {
                s_xml.push_str(&format_cell_xml(
                    &coord.format_a1(),
                    &entry.value,
                    entry.formula.as_deref(),
                ));
            }
            s_xml.push_str("</row>");
        }
        s_xml.push_str("</sheetData>");
        if !s.merges.is_empty() {
            s_xml.push_str(&format!("<mergeCells count=\"{}\">", s.merges.len()));
            for m in &s.merges {
                s_xml.push_str(&format!("<mergeCell ref=\"{}\"/>", xml_escape(m)));
            }
            s_xml.push_str("</mergeCells>");
        }
        s_xml.push_str("</worksheet>");
        parts.insert(format!("xl/worksheets/sheet{}.xml", i + 1), s_xml.into_bytes());
    }

    write_zip_store(&parts)
}

/// Reads and validates a stored ECMA-376 ZIP package, preserving unknown parts verbatim.
pub fn read_package(bytes: &[u8], limits: &ZipLimits) -> Result<WorkbookPackage, PackageError> {
    let mut parts = read_zip_store(bytes, limits)?;

    let ct_raw = parts
        .remove("[Content_Types].xml")
        .ok_or_else(|| PackageError::CorruptXml("missing [Content_Types].xml".to_owned()))?;
    let ct_xml = std::str::from_utf8(&ct_raw)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 content types".to_owned()))?;
    validate_xml_safety(ct_xml)?;
    let kind = if ct_xml.contains(CT_XLTX) {
        PackageKind::Xltx
    } else {
        PackageKind::Xlsx
    };

    parts.remove("_rels/.rels");
    parts.remove("xl/_rels/workbook.xml.rels");

    let shared_strings: Vec<String> = if let Some(sst_raw) = parts.remove("xl/sharedStrings.xml") {
        let sst_xml = std::str::from_utf8(&sst_raw)
            .map_err(|_| PackageError::CorruptXml("invalid utf8 sharedStrings.xml".to_owned()))?;
        parse_shared_strings_xml(sst_xml)?
    } else {
        Vec::new()
    };

    let wb_raw = parts
        .remove("xl/workbook.xml")
        .ok_or_else(|| PackageError::CorruptXml("missing xl/workbook.xml".to_owned()))?;
    let wb_xml = std::str::from_utf8(&wb_raw)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 workbook.xml".to_owned()))?;
    validate_xml_safety(wb_xml)?;

    let date_system = if extract_attr(wb_xml, "date1904").as_deref() == Some("1") {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    };

    let mut pkg = WorkbookPackage::new(kind, date_system);

    // Parse sheets metadata.
    let mut sheet_idx = 0usize;
    let mut rest = wb_xml;
    while let Some(pos) = rest.find("<sheet ") {
        let tag_end = rest[pos..].find("/>").ok_or_else(|| PackageError::CorruptXml("unclosed <sheet>".to_owned()))?;
        let tag = &rest[pos..pos + tag_end + 2];
        let name = extract_attr(tag, "name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_else(|| format!("Sheet{}", sheet_idx + 1));
        let vis = extract_attr(tag, "state").unwrap_or_else(|| "visible".to_owned());
        sheet_idx += 1;

        let mut sheet = SheetModel::new(name);
        sheet.visibility = vis;

        let sheet_path = format!("xl/worksheets/sheet{sheet_idx}.xml");
        if let Some(s_bytes) = parts.remove(&sheet_path) {
            let s_xml = std::str::from_utf8(&s_bytes)
                .map_err(|_| PackageError::CorruptXml(format!("invalid utf8 {sheet_path}")))?;
            validate_xml_safety(s_xml)?;
            parse_sheet_xml(s_xml, &shared_strings, &mut sheet)?;
        }

        pkg.sheets.push(sheet);
        rest = &rest[pos + tag_end + 2..];
    }

    // Parse defined names.
    let mut nr_rest = wb_xml;
    while let Some(pos) = nr_rest.find("<definedName ") {
        let open_end = nr_rest[pos..].find('>').ok_or_else(|| PackageError::CorruptXml("unclosed <definedName>".to_owned()))?;
        let tag = &nr_rest[pos..pos + open_end + 1];
        let after = &nr_rest[pos + open_end + 1..];
        let close = after.find("</definedName>").ok_or_else(|| PackageError::CorruptXml("missing </definedName>".to_owned()))?;
        let refers_to = xml_unescape(&after[..close]);
        let name = extract_attr(tag, "name").map(|s| xml_unescape(&s)).unwrap_or_default();
        let scope_sheet = extract_attr(tag, "localSheetId").and_then(|s| s.parse::<usize>().ok());
        pkg.defined_names.push(NamedRange {
            name,
            scope_sheet,
            refers_to,
        });
        nr_rest = &after[close + "</definedName>".len()..];
    }

    // Remaining parts are preserved verbatim as passthrough (including xl/metadata.xml, charts, drawings).
    pkg.passthrough_parts = parts;
    Ok(pkg)
}

/// Parses `xl/sharedStrings.xml` supporting plain `<t>`, `xml:space="preserve"`, and rich-text `<r><t>` runs.
pub fn parse_shared_strings_xml(xml: &str) -> Result<Vec<String>, PackageError> {
    validate_xml_safety(xml)?;
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<si>") {
        let start = pos + 4;
        let end = rest[start..]
            .find("</si>")
            .ok_or_else(|| PackageError::CorruptXml("unclosed <si>".to_owned()))?;
        let si_body = &rest[start..start + end];
        let mut combined = String::new();
        let mut t_rest = si_body;
        while let Some(t_pos) = t_rest.find("<t") {
            let after_t = &t_rest[t_pos + 2..];
            let first = after_t.chars().next().unwrap_or(' ');
            if first != '>' && !first.is_ascii_whitespace() {
                t_rest = after_t;
                continue;
            }
            if let Some(gt) = after_t.find('>') {
                if after_t[..gt].ends_with('/') {
                    t_rest = &after_t[gt + 1..];
                    continue;
                }
                let t_body = &after_t[gt + 1..];
                if let Some(t_end) = t_body.find("</t>") {
                    combined.push_str(&xml_unescape(&t_body[..t_end]));
                    t_rest = &t_body[t_end + 4..];
                    continue;
                }
            }
            break;
        }
        out.push(combined);
        rest = &rest[start + end + 5..];
    }
    Ok(out)
}

fn parse_sheet_xml(xml: &str, shared_strings: &[String], sheet: &mut SheetModel) -> Result<(), PackageError> {
    // Hidden columns.
    let mut col_rest = xml;
    while let Some(pos) = col_rest.find("<col ") {
        let end = match col_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &col_rest[pos..pos + end + 2];
        if extract_attr(tag, "hidden").as_deref() == Some("1") {
            if let (Some(min_s), Some(max_s)) = (extract_attr(tag, "min"), extract_attr(tag, "max")) {
                if let (Ok(min_c), Ok(max_c)) = (min_s.parse::<u32>(), max_s.parse::<u32>()) {
                    for c in min_c..=max_c {
                        sheet.hidden_cols.push(c);
                    }
                }
            }
        }
        col_rest = &col_rest[pos + end + 2..];
    }

    // Hidden rows.
    let mut row_rest = xml;
    while let Some(pos) = row_rest.find("<row ") {
        let end = match row_rest[pos..].find('>') {
            Some(e) => e,
            None => break,
        };
        let tag = &row_rest[pos..pos + end + 1];
        if extract_attr(tag, "hidden").as_deref() == Some("1") {
            if let Some(r_s) = extract_attr(tag, "r") {
                if let Ok(r) = r_s.parse::<u32>() {
                    sheet.hidden_rows.push(r);
                }
            }
        }
        row_rest = &row_rest[pos + end + 1..];
    }

    // Merges.
    let mut m_rest = xml;
    while let Some(pos) = m_rest.find("<mergeCell ") {
        let end = match m_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &m_rest[pos..pos + end + 2];
        if let Some(r) = extract_attr(tag, "ref") {
            sheet.merges.push(r);
        }
        m_rest = &m_rest[pos + end + 2..];
    }

    // Cells.
    let mut c_rest = xml;
    while let Some(pos) = c_rest.find("<c ") {
        let open_end = c_rest[pos..].find('>').ok_or_else(|| PackageError::CorruptXml("unclosed <c>".to_owned()))?;
        let tag = &c_rest[pos..pos + open_end + 1];
        if tag.ends_with("/>") {
            c_rest = &c_rest[pos + open_end + 1..];
            continue;
        }
        let body_start = pos + open_end + 1;
        let close = c_rest[body_start..].find("</c>").ok_or_else(|| PackageError::CorruptXml("missing </c>".to_owned()))?;
        let body = &c_rest[body_start..body_start + close];

        if let Some(r_ref) = extract_attr(tag, "r") {
            if let Ok(a1) = parse_a1_ref(&r_ref) {
                let t_attr = extract_attr(tag, "t");
                let formula = extract_element(body, "f").map(|s| xml_unescape(&s));
                let val = match t_attr.as_deref() {
                    Some("b") => {
                        let v = extract_element(body, "v").unwrap_or_default();
                        CellValue::Bool(v == "1" || v.eq_ignore_ascii_case("true"))
                    }
                    Some("e") => {
                        let v = extract_element(body, "v").unwrap_or_default();
                        parse_error_code(&v)
                            .map(CellValue::Error)
                            .unwrap_or(CellValue::Error(CellError::Value))
                    }
                    Some("s") => {
                        let idx = extract_element(body, "v")
                            .and_then(|v| v.trim().parse::<usize>().ok());
                        match idx.and_then(|i| shared_strings.get(i)) {
                            Some(s) => CellValue::Text(s.clone()),
                            None => CellValue::Error(CellError::Ref),
                        }
                    }
                    Some("inlineStr") => {
                        let v = extract_element(body, "t").map(|s| xml_unescape(&s)).unwrap_or_default();
                        CellValue::Text(v)
                    }
                    Some("str") => {
                        let v = extract_element(body, "v").map(|s| xml_unescape(&s)).unwrap_or_default();
                        CellValue::Text(v)
                    }
                    _ => match extract_element(body, "v") {
                        Some(v) => v.parse::<f64>().map(CellValue::number).unwrap_or(CellValue::Empty),
                        None => CellValue::Empty,
                    },
                };
                sheet.cells.insert(a1.coord, CellEntry { value: val, formula });
            }
        }
        c_rest = &c_rest[body_start + close + 4..];
    }

    Ok(())
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = tag.find(&needle)?;
    let rest = &tag[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn extract_element(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after_open = &xml[start + open.len()..];
    let first_ch = after_open.chars().next()?;
    if first_ch != '>' && !first_ch.is_ascii_whitespace() {
        return None;
    }
    let gt = after_open.find('>')?;
    let body = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end = body.find(&close)?;
    Some(body[..end].to_owned())
}
