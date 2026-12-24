#![forbid(unsafe_code)]

use engine_core::{parse_error_code, CellError, CellValue};
use xlsx_io::{validate_xml_safety, xml_unescape, PackageError};

#[derive(Debug, Clone, PartialEq)]
pub struct Xml2003Sheet {
    pub name: String,
    pub rows: Vec<Vec<CellValue>>,
}

/// Parses SpreadsheetML 2003 XML enforcing XXE/DTD rejection.
pub fn parse_spreadsheetml_2003(xml: &str) -> Result<Vec<Xml2003Sheet>, PackageError> {
    validate_xml_safety(xml)?;
    let mut sheets = Vec::new();
    let mut rest = xml;

    while let Some(ws_pos) = rest.find("<Worksheet ") {
        let open_end = rest[ws_pos..]
            .find('>')
            .ok_or_else(|| PackageError::CorruptXml("unclosed <Worksheet>".to_owned()))?;
        let tag = &rest[ws_pos..ws_pos + open_end + 1];
        let body_start = ws_pos + open_end + 1;
        let ws_end = rest[body_start..]
            .find("</Worksheet>")
            .ok_or_else(|| PackageError::CorruptXml("missing </Worksheet>".to_owned()))?;
        let ws_body = &rest[body_start..body_start + ws_end];
        let name = extract_attr(tag, "ss:Name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_else(|| format!("Sheet{}", sheets.len() + 1));

        let mut rows = Vec::new();
        let mut r_rest = ws_body;
        while let Some(r_pos) = r_rest.find("<Row") {
            let r_open_end = match r_rest[r_pos..].find('>') {
                Some(e) => e,
                None => break,
            };
            let r_body_start = r_pos + r_open_end + 1;
            let r_end = match r_rest[r_body_start..].find("</Row>") {
                Some(e) => e,
                None => break,
            };
            let r_body = &r_rest[r_body_start..r_body_start + r_end];

            let mut cells = Vec::new();
            let mut d_rest = r_body;
            while let Some(d_pos) = d_rest.find("<Data ") {
                let d_open_end = match d_rest[d_pos..].find('>') {
                    Some(e) => e,
                    None => break,
                };
                let d_tag = &d_rest[d_pos..d_pos + d_open_end + 1];
                let d_body_start = d_pos + d_open_end + 1;
                let d_end = match d_rest[d_body_start..].find("</Data>") {
                    Some(e) => e,
                    None => break,
                };
                let raw_val = xml_unescape(&d_rest[d_body_start..d_body_start + d_end]);
                let ss_type = extract_attr(d_tag, "ss:Type").unwrap_or_default();
                let cv = match ss_type.as_str() {
                    "Number" => raw_val
                        .trim()
                        .parse::<f64>()
                        .map(CellValue::number)
                        .unwrap_or(CellValue::Empty),
                    "Boolean" => {
                        CellValue::Bool(raw_val == "1" || raw_val.eq_ignore_ascii_case("true"))
                    }
                    "Error" => parse_error_code(&raw_val)
                        .map(CellValue::Error)
                        .unwrap_or(CellValue::Error(CellError::Value)),
                    "String" | "DateTime" => CellValue::Text(raw_val),
                    _ => CellValue::Text(raw_val),
                };
                cells.push(cv);
                d_rest = &d_rest[d_body_start + d_end + "</Data>".len()..];
            }

            rows.push(cells);
            r_rest = &r_rest[r_body_start + r_end + "</Row>".len()..];
        }

        sheets.push(Xml2003Sheet { name, rows });
        rest = &rest[body_start + ws_end + "</Worksheet>".len()..];
    }

    Ok(sheets)
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = tag.find(&needle)?;
    let rest = &tag[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}
