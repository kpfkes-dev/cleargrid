#![forbid(unsafe_code)]

//! Relationship-driven OOXML package read/write with lossless preservation of
//! worksheet structures and multi-series chart definitions.

use std::collections::{BTreeMap, BTreeSet};

use engine_core::{
    col_index_to_label, parse_a1_ref, parse_error_code, CellCoord, CellError, CellRange1,
    CellValue, Col1, DateSystem, NamedRange, Row1, TableDef,
};

use crate::ooxml::{
    CellEntry, CellStyleSpec, ChartAnchor, ChartSeriesSpec, PackageKind, SheetChartSpec,
    SheetComment, SheetCondRule, SheetModel, WorkbookPackage, CT_XLSX, CT_XLTX,
};
use crate::security::{validate_xml_safety, xml_escape, xml_unescape, PackageError, ZipLimits};
use crate::zip_store::{read_zip_store, write_zip_deflate};

const BUILTIN_NUMFMTS: [Option<&str>; 50] = [
    Some("General"),
    Some("0"),
    Some("0.00"),
    Some("#,##0"),
    Some("#,##0.00"),
    Some("\"$\"#,##0_);(\"$\"#,##0)"),
    Some("\"$\"#,##0_);[Red](\"$\"#,##0)"),
    Some("\"$\"#,##0.00_);(\"$\"#,##0.00)"),
    Some("\"$\"#,##0.00_);[Red](\"$\"#,##0.00)"),
    Some("0%"),
    Some("0.00%"),
    Some("0.00E+00"),
    Some("# ?/?"),
    Some("# ??/??"),
    Some("mm-dd-yy"),
    Some("d-mmm-yy"),
    Some("d-mmm"),
    Some("mmm-yy"),
    Some("h:mm AM/PM"),
    Some("h:mm:ss AM/PM"),
    Some("h:mm"),
    Some("h:mm:ss"),
    Some("m/d/yy h:mm"),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some("#,##0 ;(#,##0)"),
    Some("#,##0 ;[Red](#,##0)"),
    Some("#,##0.00;(#,##0.00)"),
    Some("#,##0.00;[Red](#,##0.00)"),
    Some("_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)"),
    Some("_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)"),
    Some("_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)"),
    Some("_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)"),
    Some("mm:ss"),
    Some("[h]:mm:ss"),
    Some("mmss.0"),
    Some("##0.0E+0"),
    Some("@"),
];

pub(crate) fn builtin_numfmt_code(id: u32) -> Option<&'static str> {
    BUILTIN_NUMFMTS.get(id as usize).copied().flatten()
}

pub(crate) fn builtin_numfmt_id(code: &str) -> Option<u32> {
    let key = numfmt_builtin_key(code);
    BUILTIN_NUMFMTS
        .iter()
        .enumerate()
        .find_map(|(i, c)| {
            c.map(|s| numfmt_builtin_key(s) == key)
                .unwrap_or(false)
                .then_some(i as u32)
        })
}

/// Canonical comparison key for matching built-in format codes. Excel often
/// saves built-ins with escaped separators (for example `mm\-dd\-yy`), and
/// the ECMA-376 built-in table stores them without escapes. Backslash
/// escapes are insignificant for equivalence and format letters are
/// case-insensitive.
fn numfmt_builtin_key(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_ascii_lowercase()
}

#[derive(Debug, Clone)]
struct Rel {
    id: String,
    rel_type: String,
    target: String,
    raw: String,
}

struct SharedStringEntry {
    text: String,
    raw: String,
    rich: bool,
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut search = 0usize;
    while let Some(off) = tag[search..].find(name) {
        let i = search + off;
        let after = i + name.len();
        let prev_ok = i == 0 || matches!(bytes[i - 1], b' ' | b'\t' | b'\r' | b'\n' | b'<');
        if prev_ok {
            let mut j = after;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let val_start = j + 1;
                    if let Some(end) = tag[val_start..].find(q as char) {
                        return Some(tag[val_start..val_start + end].to_owned());
                    }
                }
            }
        }
        search = i + name.len();
    }
    None
}

fn local_of(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn tag_name_of_element(raw: &str) -> String {
    let trimmed = raw.trim_start_matches('<').trim_start_matches('/');
    let name: String = trimmed
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
        .collect();
    name
}

const SML_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn strip_utf8_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

fn utf8_xml(bytes: &[u8]) -> Result<&str, std::str::Utf8Error> {
    std::str::from_utf8(bytes).map(strip_utf8_bom)
}

/// If a SpreadsheetML part declares a namespace prefix (such as `x:`) for the
/// main SpreadsheetML namespace on its root element, strips that element prefix
/// and turns `xmlns:<prefix>` into the default `xmlns` so downstream parsers
/// handle prefixed and unprefixed files identically. Unprefixed documents take
/// the zero-allocation fast path.
fn strip_sml_prefix(xml: &str) -> std::borrow::Cow<'_, str> {
    let xml = strip_utf8_bom(xml);
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    loop {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            return std::borrow::Cow::Borrowed(xml);
        }
        if xml[pos..].starts_with("<?") {
            if let Some(e) = xml[pos + 2..].find("?>") {
                pos = pos + 2 + e + 2;
                continue;
            }
            return std::borrow::Cow::Borrowed(xml);
        }
        if xml[pos..].starts_with("<!--") {
            if let Some(e) = xml[pos + 4..].find("-->") {
                pos = pos + 4 + e + 3;
                continue;
            }
            return std::borrow::Cow::Borrowed(xml);
        }
        if bytes[pos] == b'<' {
            break;
        }
        if let Some(ch) = xml[pos..].chars().next() {
            pos += ch.len_utf8();
        } else {
            return std::borrow::Cow::Borrowed(xml);
        }
    }
    let Some(root_end) = find_tag_end(xml, pos) else {
        return std::borrow::Cow::Borrowed(xml);
    };
    let root_tag = &xml[pos..=root_end];
    let name_end = root_tag[1..]
        .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        .map(|off| 1 + off)
        .unwrap_or(root_tag.len());
    let root_name = &root_tag[1..name_end];
    let Some((prefix, _local)) = root_name.split_once(':') else {
        return std::borrow::Cow::Borrowed(xml);
    };
    if prefix.is_empty() || prefix.starts_with('/') || prefix.starts_with('!') {
        return std::borrow::Cow::Borrowed(xml);
    }
    let xmlns_decl = format!("xmlns:{prefix}");
    if extract_attr(root_tag, &xmlns_decl).as_deref() != Some(SML_NS) {
        return std::borrow::Cow::Borrowed(xml);
    }
    let has_default_xmlns = extract_attr(root_tag, "xmlns").is_some();
    let open_pfx = format!("<{prefix}:");
    let close_pfx = format!("</{prefix}:");
    let decl_dq = format!("{xmlns_decl}=\"{SML_NS}\"");
    let decl_sq = format!("{xmlns_decl}='{SML_NS}'");

    let mut out = String::with_capacity(xml.len());
    let mut i = 0usize;
    let mut root_rewritten = false;
    while i < bytes.len() {
        let Some(rel) = xml[i..].find('<') else {
            out.push_str(&xml[i..]);
            break;
        };
        let lt = i + rel;
        out.push_str(&xml[i..lt]);
        if xml[lt..].starts_with("<!--") {
            let end = xml[lt + 4..]
                .find("-->")
                .map(|e| lt + 4 + e + 3)
                .unwrap_or(bytes.len());
            out.push_str(&xml[lt..end]);
            i = end;
            continue;
        }
        if xml[lt..].starts_with("<![CDATA[") {
            let end = xml[lt + 9..]
                .find("]]>")
                .map(|e| lt + 9 + e + 3)
                .unwrap_or(bytes.len());
            out.push_str(&xml[lt..end]);
            i = end;
            continue;
        }
        if xml[lt..].starts_with("<?") {
            let end = xml[lt + 2..]
                .find("?>")
                .map(|e| lt + 2 + e + 2)
                .unwrap_or(bytes.len());
            out.push_str(&xml[lt..end]);
            i = end;
            continue;
        }
        let Some(tag_end) = find_tag_end(xml, lt) else {
            out.push_str(&xml[lt..]);
            break;
        };
        let tag = &xml[lt..=tag_end];
        if tag.starts_with(&close_pfx) {
            out.push_str("</");
            out.push_str(&tag[close_pfx.len()..]);
        } else if tag.starts_with(&open_pfx) {
            if !root_rewritten {
                root_rewritten = true;
                let rest = &tag[open_pfx.len()..];
                let repl = if has_default_xmlns {
                    String::new()
                } else {
                    format!("xmlns=\"{SML_NS}\"")
                };
                out.push('<');
                if rest.contains(&decl_dq) {
                    out.push_str(&rest.replacen(&decl_dq, &repl, 1));
                } else if rest.contains(&decl_sq) {
                    out.push_str(&rest.replacen(&decl_sq, &repl, 1));
                } else {
                    out.push_str(rest);
                }
            } else {
                out.push('<');
                out.push_str(&tag[open_pfx.len()..]);
            }
        } else {
            out.push_str(tag);
        }
        i = tag_end + 1;
    }
    std::borrow::Cow::Owned(out)
}

fn read_sml_xml(bytes: &[u8]) -> Result<std::borrow::Cow<'_, str>, std::str::Utf8Error> {
    utf8_xml(bytes).map(strip_sml_prefix)
}

/// Collects prefixed namespace declarations from the document root element.
/// The default namespace and `xmlns:r` are skipped because the writer emits
/// them on its own root element.
fn root_xmlns_attrs(xml: &str) -> Vec<String> {
    let xml = strip_utf8_bom(xml);
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel) = xml[pos..].find('<') else {
            return Vec::new();
        };
        let start = pos + rel;
        let next = bytes.get(start + 1).copied().unwrap_or(0);
        if next == b'?' {
            if let Some(end) = xml[start + 2..].find("?>") {
                pos = start + 2 + end + 2;
                continue;
            }
            return Vec::new();
        }
        if next == b'!' || next == b'/' {
            if let Some(end) = xml[start..].find('>') {
                pos = start + end + 1;
                continue;
            }
            return Vec::new();
        }
        break;
    }
    let Some(tag_end) = find_tag_end(xml, pos) else {
        return Vec::new();
    };
    let tag = &xml[pos + 1..tag_end];
    let mut out = Vec::new();
    let mut i = 0usize;
    let bytes = tag.as_bytes();
    // Skip element name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let q = bytes[i];
        let val_start = i + 1;
        let Some(end_rel) = tag[val_start..].find(q as char) else {
            break;
        };
        let val_end = val_start + end_rel + 1;
        if name.starts_with("xmlns:") && name != "xmlns:r" {
            out.push(tag[name_start..val_end].to_owned());
        }
        i = val_end;
    }
    out
}

fn tag_local_of_element(raw: &str) -> String {
    local_of(&tag_name_of_element(raw)).to_owned()
}

/// Returns `(local_name, raw_xml)` for each direct child of the XML root element.
fn top_level_elements(xml: &str) -> Vec<(String, String)> {
    let xml = strip_utf8_bom(xml);
    let mut out = Vec::new();
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    // Skip XML declaration / comments / whitespace before the root element.
    loop {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            return out;
        }
        if xml[pos..].starts_with("<?") {
            if let Some(e) = xml[pos + 2..].find("?>") {
                pos = pos + 2 + e + 2;
                continue;
            }
            return out;
        }
        if xml[pos..].starts_with("<!--") {
            if let Some(e) = xml[pos + 4..].find("-->") {
                pos = pos + 4 + e + 3;
                continue;
            }
            return out;
        }
        if bytes[pos] == b'<' {
            break;
        }
        if let Some(ch) = xml[pos..].chars().next() {
            pos += ch.len_utf8();
        } else {
            return out;
        }
    }
    let Some(root_end) = find_tag_end(xml, pos) else {
        return out;
    };
    let mut i = root_end + 1;
    let mut depth = 0usize;
    let mut cur_start: Option<usize> = None;
    let mut cur_name = String::new();
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if xml[i..].starts_with("<!--") {
            if let Some(e) = xml[i + 4..].find("-->") {
                i = i + 4 + e + 3;
                continue;
            }
            break;
        }
        if xml[i..].starts_with("<![CDATA[") {
            if let Some(e) = xml[i + 9..].find("]]>") {
                i = i + 9 + e + 3;
                continue;
            }
            break;
        }
        if xml[i..].starts_with("<?") {
            if let Some(e) = xml[i + 2..].find("?>") {
                i = i + 2 + e + 2;
                continue;
            }
            break;
        }
        let Some(tag_end) = find_tag_end(xml, i) else {
            break;
        };
        let tag_text = &xml[i..=tag_end];
        let closing = tag_text.starts_with("</");
        let self_close = !closing && tag_text[..tag_text.len() - 1].trim_end().ends_with('/');
        if closing {
            if depth == 0 {
                break;
            }
            depth -= 1;
            if depth == 0 {
                if let Some(st) = cur_start.take() {
                    out.push((cur_name.clone(), xml[st..=tag_end].to_owned()));
                }
            }
        } else if depth == 0 {
            let name = tag_local_of_element(tag_text);
            if self_close {
                out.push((name, tag_text.to_owned()));
            } else {
                cur_name = name;
                cur_start = Some(i);
                depth = 1;
            }
        } else if !self_close {
            depth += 1;
        }
        i = tag_end + 1;
    }
    out
}

fn parse_relationships(xml: &str) -> Vec<Rel> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<Relationship") {
        let after_name = &rest[pos + 13..];
        let first = after_name.chars().next().unwrap_or(' ');
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            rest = after_name;
            continue;
        }
        let Some(tag_end) = find_tag_end(rest, pos) else {
            break;
        };
        let open_tag = &rest[pos..=tag_end];
        let self_close = open_tag[..open_tag.len() - 1].trim_end().ends_with('/');
        let (raw, advance) = if self_close {
            (open_tag.to_owned(), tag_end + 1)
        } else if let Some(close) = rest[tag_end + 1..].find("</Relationship>") {
            let end = tag_end + 1 + close + "</Relationship>".len();
            (rest[pos..end].to_owned(), end)
        } else {
            (open_tag.to_owned(), tag_end + 1)
        };
        out.push(Rel {
            id: extract_attr(open_tag, "Id").unwrap_or_default(),
            rel_type: extract_attr(open_tag, "Type").unwrap_or_default(),
            target: extract_attr(open_tag, "Target").unwrap_or_default(),
            raw,
        });
        rest = &rest[advance..];
    }
    out
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn part_rels_path(part_path: &str) -> String {
    match part_path.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part_path}.rels"),
    }
}

fn normalize_part_path(path: &str) -> String {
    let mut segs: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            other => segs.push(other),
        }
    }
    segs.join("/")
}

fn resolve_target(base_dir: &str, target: &str) -> String {
    let t = target.replace('\\', "/");
    if let Some(abs) = t.strip_prefix('/') {
        normalize_part_path(abs)
    } else if base_dir.is_empty() {
        normalize_part_path(&t)
    } else {
        normalize_part_path(&format!("{base_dir}/{t}"))
    }
}

fn extract_element(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let mut search = 0usize;
    while let Some(off) = xml[search..].find(&open) {
        let start = search + off;
        let after = &xml[start + open.len()..];
        let first = after.chars().next()?;
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            search = start + open.len();
            continue;
        }
        if first == '/' {
            return None;
        }
        let tag_end = find_tag_end(xml, start)?;
        let body_start = tag_end + 1;
        let close = format!("</{tag}>");
        let end = xml[body_start..].find(&close)?;
        return Some(xml[body_start..body_start + end].to_owned());
    }
    None
}

fn extract_all_text(body: &str) -> String {
    let mut combined = String::new();
    let mut rest = body;
    while let Some(t_pos) = rest.find("<t") {
        let after_t = &rest[t_pos + 2..];
        let first = after_t.chars().next().unwrap_or(' ');
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            rest = after_t;
            continue;
        }
        if let Some(gt) = after_t.find('>') {
            if after_t[..gt].trim_end().ends_with('/') {
                rest = &after_t[gt + 1..];
                continue;
            }
            let t_body = &after_t[gt + 1..];
            if let Some(t_end) = t_body.find("</t>") {
                combined.push_str(&xml_unescape(&t_body[..t_end]));
                rest = &t_body[t_end + 4..];
                continue;
            }
        }
        break;
    }
    combined
}

fn parse_shared_strings_rich(xml: &str) -> Result<Vec<SharedStringEntry>, PackageError> {
    validate_xml_safety(xml)?;
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<si") {
        let after = &rest[pos + 3..];
        let first = after.chars().next().unwrap_or(' ');
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            rest = after;
            continue;
        }
        let tag_end = find_tag_end(rest, pos)
            .ok_or_else(|| PackageError::CorruptXml("unclosed <si>".to_owned()))?;
        let open_tag = &rest[pos..=tag_end];
        let self_close = open_tag[..open_tag.len() - 1].trim_end().ends_with('/');
        if self_close {
            out.push(SharedStringEntry {
                text: String::new(),
                raw: open_tag.to_owned(),
                rich: false,
            });
            rest = &rest[tag_end + 1..];
            continue;
        }
        let after_open = &rest[tag_end + 1..];
        let close = after_open
            .find("</si>")
            .ok_or_else(|| PackageError::CorruptXml("unclosed <si>".to_owned()))?;
        let body = &after_open[..close];
        let raw = rest[pos..tag_end + 1 + close + 5].to_owned();
        let text = extract_all_text(body);
        let rich = body.contains("<r>") || body.contains("<r ") || body.contains("<rPr");
        out.push(SharedStringEntry { text, raw, rich });
        rest = &rest[tag_end + 1 + close + 5..];
    }
    Ok(out)
}

fn extract_raw_formula(body: &str) -> Option<String> {
    let mut search = 0usize;
    while let Some(off) = body[search..].find("<f") {
        let i = search + off;
        let after = &body[i + 2..];
        let first = after.chars().next()?;
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            search = i + 2;
            continue;
        }
        let tag_end = find_tag_end(body, i)?;
        let open = &body[i..=tag_end];
        if open[..open.len() - 1].trim_end().ends_with('/') {
            return Some(open.to_owned());
        }
        let after_open = &body[tag_end + 1..];
        let close = after_open.find("</f>")?;
        return Some(body[i..tag_end + 1 + close + 4].to_owned());
    }
    None
}

fn formula_text_from_raw(raw: &str) -> Option<String> {
    if raw[..raw.find('>')? + 1].trim_end().ends_with("/>") {
        return None;
    }
    let gt = raw.find('>')?;
    let end = raw.rfind("</f>")?;
    if end <= gt {
        return None;
    }
    Some(xml_unescape(&raw[gt + 1..end]))
}

fn formula_has_attrs(raw: &str) -> bool {
    let Some(gt) = raw.find('>') else {
        return false;
    };
    let open = raw[..gt].trim_end_matches('/').trim();
    open != "<f"
}

fn shared_col_to_num(letters: &str) -> Option<i64> {
    if letters.is_empty() || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut n = 0i64;
    for b in letters.bytes() {
        n = n * 26 + i64::from(b.to_ascii_uppercase() - b'A' + 1);
    }
    if (1..=16_384).contains(&n) {
        Some(n)
    } else {
        None
    }
}

/// Shifts relative A1 references in a shared-formula master text by `(drow, dcol)`.
fn shift_shared_formula_refs(formula: &str, drow: i64, dcol: i64) -> String {
    if drow == 0 && dcol == 0 {
        return formula.to_owned();
    }
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_dq = false;
    let mut in_sq = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_dq = !in_dq;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'\'' {
            in_sq = !in_sq;
            out.push('\'');
            i += 1;
            continue;
        }
        if in_dq || in_sq {
            let ch = formula[i..].chars().next().unwrap_or('?');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'$' || b.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'_')
            {
                i += 1;
            }
            let tok = &formula[start..i];
            let next_ch = bytes.get(i).copied();
            if next_ch == Some(b'(') || next_ch == Some(b'!') {
                out.push_str(tok);
                continue;
            }
            let abs_col = tok.starts_with('$');
            let rest = if abs_col { &tok[1..] } else { tok };
            let col_end = rest
                .bytes()
                .position(|c| !c.is_ascii_alphabetic())
                .unwrap_or(rest.len());
            if col_end == 0 || col_end == rest.len() {
                out.push_str(tok);
                continue;
            }
            let col_str = &rest[..col_end];
            let after_col = &rest[col_end..];
            let abs_row = after_col.starts_with('$');
            let row_str = if abs_row { &after_col[1..] } else { after_col };
            if row_str.is_empty() || !row_str.bytes().all(|c| c.is_ascii_digit()) {
                out.push_str(tok);
                continue;
            }
            let (Some(c0), Ok(r1)) = (shared_col_to_num(col_str), row_str.parse::<i64>()) else {
                out.push_str(tok);
                continue;
            };
            let new_c = if abs_col { c0 } else { c0 + dcol };
            let new_r = if abs_row { r1 } else { r1 + drow };
            if new_c < 1 || new_r < 1 {
                out.push_str("#REF!");
            } else {
                if abs_col {
                    out.push('$');
                }
                match col_index_to_label(new_c as u32) {
                    Ok(label) => out.push_str(&label),
                    Err(_) => out.push_str("#REF!"),
                }
                if abs_row {
                    out.push('$');
                }
                out.push_str(&new_r.to_string());
            }
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn parse_comments_xml(xml: &str, sheet: &mut SheetModel) {
    if validate_xml_safety(xml).is_err() {
        return;
    }
    let mut authors = Vec::new();
    let mut a_rest = xml;
    while let Some(pos) = a_rest.find("<author>") {
        let Some(end) = a_rest[pos + 8..].find("</author>") else {
            break;
        };
        authors.push(xml_unescape(&a_rest[pos + 8..pos + 8 + end]));
        a_rest = &a_rest[pos + 8 + end + 9..];
    }
    let mut rest = xml;
    while let Some(pos) = rest.find("<comment ") {
        let Some(open_end) = rest[pos..].find('>') else {
            break;
        };
        let tag = &rest[pos..pos + open_end + 1];
        let cell = extract_attr(tag, "ref").unwrap_or_default();
        let aid = extract_attr(tag, "authorId")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let author = authors
            .get(aid)
            .cloned()
            .unwrap_or_else(|| "ClearGrid".to_owned());
        let after = &rest[pos + open_end + 1..];
        let Some(close) = after.find("</comment>") else {
            break;
        };
        let body = &after[..close];
        let text = extract_all_text(body);
        if !cell.is_empty() {
            sheet.comments.push(SheetComment { cell, author, text });
        }
        rest = &after[close + 10..];
    }
}

fn parse_range_ref(s: &str) -> Option<CellRange1> {
    let addr = s.rsplit_once('!').map(|(_, a)| a).unwrap_or(s);
    let addr = addr.replace(['$', '"'], "");
    let (a, b) = match addr.split_once(':') {
        Some((a, b)) => (a, b),
        None => (addr.as_str(), addr.as_str()),
    };
    let ra = parse_a1_ref(a.trim()).ok()?;
    let rb = parse_a1_ref(b.trim()).ok()?;
    Some(CellRange1::new(
        ra.coord.row,
        ra.coord.col,
        rb.coord.row,
        rb.coord.col,
    ))
}

fn parse_chart_series(xml: &str) -> Vec<ChartSeriesSpec> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<c:ser") {
        let after = &rest[pos + 6..];
        let first = after.chars().next().unwrap_or(' ');
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            rest = after;
            continue;
        }
        let Some(tag_end) = find_tag_end(rest, pos) else {
            break;
        };
        let open = &rest[pos..=tag_end];
        if open[..open.len() - 1].trim_end().ends_with('/') {
            rest = &rest[tag_end + 1..];
            continue;
        }
        let after_open = &rest[tag_end + 1..];
        let Some(close) = after_open.find("</c:ser>") else {
            break;
        };
        let body = &after_open[..close];
        let mut title = String::new();
        if let Some(tx) = extract_element(body, "c:tx") {
            if let Some(v) = extract_element(&tx, "c:v") {
                title = xml_unescape(&v);
            } else if let Some(v) = extract_element(&tx, "a:t") {
                title = xml_unescape(&v);
            }
        }
        let mut range = None;
        if let Some(nr) = extract_element(body, "c:numRef")
            .or_else(|| extract_element(body, "c:numLit"))
        {
            if let Some(f) = extract_element(&nr, "c:f") {
                range = parse_range_ref(&xml_unescape(&f));
            }
        }
        if let Some(range) = range {
            out.push(ChartSeriesSpec { title, range });
        }
        rest = &after_open[close + 8..];
    }
    out
}

fn parse_chart_xml(
    xml: &str,
    pos_x: f32,
    pos_y: f32,
    width: f32,
    height: f32,
    anchor: ChartAnchor,
) -> Option<(SheetChartSpec, Vec<ChartSeriesSpec>)> {
    if validate_xml_safety(xml).is_err() {
        return None;
    }
    let chart_type = if xml.contains("<c:lineChart>") {
        1
    } else if xml.contains("<c:pieChart>") {
        2
    } else {
        0
    };
    let title = extract_element(xml, "c:title")
        .and_then(|tb| extract_element(&tb, "a:t").or_else(|| extract_element(&tb, "c:v")))
        .map(|s| xml_unescape(&s))
        .unwrap_or_else(|| "Chart".to_owned());
    let mut series = parse_chart_series(xml);
    if series.is_empty() {
        let mut range = CellRange1::new(
            Row1::MIN,
            Col1::MIN,
            Row1::new(4).unwrap_or(Row1::MAX),
            Col1::new(2).unwrap_or(Col1::MAX),
        );
        if let Some(nr) = extract_element(xml, "c:numRef") {
            if let Some(f_str) = extract_element(&nr, "c:f") {
                if let Some(parsed) = parse_range_ref(&xml_unescape(&f_str)) {
                    range = parsed;
                }
            }
        }
        series.push(ChartSeriesSpec {
            title: title.clone(),
            range,
        });
    }
    let first = series[0].clone();
    let spec = SheetChartSpec {
        title,
        chart_type,
        range: first.range,
        pos_x,
        pos_y,
        width,
        height,
    };
    let _ = anchor;
    Some((spec, series))
}

fn parse_drawing_anchors(
    d_xml: &str,
) -> Vec<(String, f32, f32, f32, f32, ChartAnchor)> {
    let mut out = Vec::new();
    for kind in ["twoCellAnchor", "oneCellAnchor", "absoluteAnchor"] {
        let open_needle = format!("<xdr:{kind}");
        let close_needle = format!("</xdr:{kind}>");
        let mut rest = d_xml;
        while let Some(pos) = rest.find(&open_needle) {
            let after = &rest[pos + open_needle.len()..];
            let first = after.chars().next().unwrap_or(' ');
            if first != '>' && first != '/' && !first.is_ascii_whitespace() {
                rest = after;
                continue;
            }
            let Some(tag_end) = find_tag_end(rest, pos) else {
                break;
            };
            let open = &rest[pos..=tag_end];
            if open[..open.len() - 1].trim_end().ends_with('/') {
                rest = &rest[tag_end + 1..];
                continue;
            }
            let after_open = &rest[tag_end + 1..];
            let Some(close) = after_open.find(&close_needle) else {
                break;
            };
            let body = &after_open[..close];
            let rid = body.find("<c:chart ").and_then(|cp| {
                let end = find_tag_end(body, cp)?;
                extract_attr(&body[cp..=end], "r:id")
            });
            if let Some(rid) = rid {
                let num = |src: &str, tag: &str| -> f32 {
                    extract_element(src, tag)
                        .and_then(|v| v.trim().parse::<f32>().ok())
                        .unwrap_or(0.0)
                };
                let (pos_x, pos_y, width, height, anchor) = match kind {
                    "twoCellAnchor" => {
                        let from = extract_element(body, "xdr:from").unwrap_or_default();
                        let to = extract_element(body, "xdr:to").unwrap_or_default();
                        let fc = num(&from, "xdr:col");
                        let fr = num(&from, "xdr:row");
                        let fco = num(&from, "xdr:colOff");
                        let fro = num(&from, "xdr:rowOff");
                        let tc = num(&to, "xdr:col");
                        let tr = num(&to, "xdr:row");
                        let tco = num(&to, "xdr:colOff");
                        let tro = num(&to, "xdr:rowOff");
                        let px = fc * 74.0 + fco / 9525.0;
                        let py = fr * 20.0 + fro / 9525.0;
                        let px2 = tc * 74.0 + tco / 9525.0;
                        let py2 = tr * 20.0 + tro / 9525.0;
                        (
                            px,
                            py,
                            (px2 - px).max(180.0),
                            (py2 - py).max(130.0),
                            ChartAnchor::TwoCell,
                        )
                    }
                    "oneCellAnchor" => {
                        let from = extract_element(body, "xdr:from").unwrap_or_default();
                        let fc = num(&from, "xdr:col");
                        let fr = num(&from, "xdr:row");
                        let fco = num(&from, "xdr:colOff");
                        let fro = num(&from, "xdr:rowOff");
                        let ext = extract_element(body, "xdr:ext").unwrap_or_default();
                        let cx = extract_element(&ext, "cx")
                            .and_then(|v| v.trim().parse::<f32>().ok())
                            .unwrap_or(0.0);
                        let cy = extract_element(&ext, "cy")
                            .and_then(|v| v.trim().parse::<f32>().ok())
                            .unwrap_or(0.0);
                        let w = if cx > 0.0 {
                            cx / 9525.0
                        } else {
                            let e = body
                                .find("<xdr:ext")
                                .and_then(|p| {
                                    let e = find_tag_end(body, p)?;
                                    Some(body[p..=e].to_owned())
                                })
                                .unwrap_or_default();
                            extract_attr(&e, "cx")
                                .and_then(|v| v.parse::<f32>().ok())
                                .map(|v| v / 9525.0)
                                .unwrap_or(180.0)
                        };
                        let h = if cy > 0.0 {
                            cy / 9525.0
                        } else {
                            let e = body
                                .find("<xdr:ext")
                                .and_then(|p| {
                                    let e = find_tag_end(body, p)?;
                                    Some(body[p..=e].to_owned())
                                })
                                .unwrap_or_default();
                            extract_attr(&e, "cy")
                                .and_then(|v| v.parse::<f32>().ok())
                                .map(|v| v / 9525.0)
                                .unwrap_or(130.0)
                        };
                        (
                            fc * 74.0 + fco / 9525.0,
                            fr * 20.0 + fro / 9525.0,
                            w.max(1.0),
                            h.max(1.0),
                            ChartAnchor::OneCell,
                        )
                    }
                    _ => {
                        let pos_tag = body
                            .find("<xdr:pos")
                            .and_then(|p| {
                                let e = find_tag_end(body, p)?;
                                Some(body[p..=e].to_owned())
                            })
                            .unwrap_or_default();
                        let ext_tag = body
                            .find("<xdr:ext")
                            .and_then(|p| {
                                let e = find_tag_end(body, p)?;
                                Some(body[p..=e].to_owned())
                            })
                            .unwrap_or_default();
                        let x = extract_attr(&pos_tag, "x")
                            .and_then(|v| v.parse::<f32>().ok())
                            .unwrap_or(0.0);
                        let y = extract_attr(&pos_tag, "y")
                            .and_then(|v| v.parse::<f32>().ok())
                            .unwrap_or(0.0);
                        let cx = extract_attr(&ext_tag, "cx")
                            .and_then(|v| v.parse::<f32>().ok())
                            .unwrap_or(0.0);
                        let cy = extract_attr(&ext_tag, "cy")
                            .and_then(|v| v.parse::<f32>().ok())
                            .unwrap_or(0.0);
                        (
                            x / 9525.0,
                            y / 9525.0,
                            (cx / 9525.0).max(1.0),
                            (cy / 9525.0).max(1.0),
                            ChartAnchor::Absolute,
                        )
                    }
                };
                out.push((rid, pos_x, pos_y, width, height, anchor));
            }
            rest = &after_open[close + close_needle.len()..];
        }
    }
    out
}

fn find_top_level_attr(xml: &str, element: &str, attr: &str) -> Option<String> {
    for (name, raw) in top_level_elements(xml) {
        if name == element {
            return extract_attr(&raw, attr);
        }
    }
    None
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let d = i64::from(d);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Converts an OOXML ISO-8601 date/datetime string (`t="d"`) into the workbook's
/// Excel serial number without shifting the calendar date under `Date1904`.
fn parse_iso8601_date_to_serial(raw: &str, date_system: DateSystem) -> Option<f64> {
    const DATE_1904_OFFSET: i64 = 1462;
    let s = raw.trim();
    let (date_part, time_part) = match s.find(['T', 't', ' ']) {
        Some(idx) => (&s[..idx], Some(&s[idx + 1..])),
        None => (s, None),
    };
    let mut dp = date_part.split('-');
    let y = dp.next()?.parse::<i32>().ok()?;
    let m = dp.next()?.parse::<u32>().ok()?;
    let d = dp.next()?.parse::<u32>().ok()?;
    if dp.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let serial_1900 = if y == 1900 && m == 2 && d == 29 {
        60
    } else {
        let epoch = days_from_civil(1899, 12, 31);
        let mut serial = days_from_civil(y, m, d) - epoch;
        if serial >= 60 {
            serial += 1;
        }
        serial
    };
    let day_serial = match date_system {
        DateSystem::Date1900 => serial_1900,
        DateSystem::Date1904 => serial_1900 - DATE_1904_OFFSET,
    };
    let mut frac = 0.0_f64;
    if let Some(tp) = time_part {
        let clean = tp
            .trim_end_matches(['Z', 'z'])
            .split(['+', '-'])
            .next()
            .unwrap_or(tp);
        let mut parts = clean.split(':');
        if let Some(hs) = parts.next() {
            let h = hs.parse::<f64>().ok()?;
            let min = parts.next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            let sec = parts.next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            frac = (h * 3600.0 + min * 60.0 + sec) / 86_400.0;
        }
    }
    Some((day_serial as f64) + frac)
}

fn parse_table_xml(xml: &str, sheet_idx: usize) -> Option<TableDef> {
    if validate_xml_safety(xml).is_err() {
        return None;
    }
    let mut pos = 0usize;
    let table_tag = loop {
        let off = xml[pos..].find('<')?;
        let start = pos + off;
        let next = xml.as_bytes().get(start + 1).copied()?;
        if next == b'?' || next == b'!' || next == b'/' {
            pos = find_tag_end(xml, start)? + 1;
            continue;
        }
        let tag_end = find_tag_end(xml, start)?;
        let tag = &xml[start..=tag_end];
        if tag_local_of_element(tag) == "table" {
            break tag;
        }
        pos = tag_end + 1;
    };
    let name = extract_attr(table_tag, "name")
        .or_else(|| extract_attr(table_tag, "displayName"))
        .map(|s| xml_unescape(&s))?;
    let ref_str = extract_attr(table_tag, "ref")?;
    let range = parse_range_ref(&ref_str)?;
    let header_row_count = extract_attr(table_tag, "headerRowCount")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);
    let totals_row_count = extract_attr(table_tag, "totalsRowCount")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);

    let mut columns = Vec::new();
    let mut cpos = 0usize;
    while let Some(off) = xml[cpos..].find('<') {
        let start = cpos + off;
        let Some(next) = xml.as_bytes().get(start + 1).copied() else {
            break;
        };
        if next == b'?' || next == b'!' || next == b'/' {
            let Some(tag_end) = find_tag_end(xml, start) else {
                break;
            };
            cpos = tag_end + 1;
            continue;
        }
        let Some(tag_end) = find_tag_end(xml, start) else {
            break;
        };
        let tag = &xml[start..=tag_end];
        if tag_local_of_element(tag) == "tableColumn" {
            let col_name = extract_attr(tag, "name")
                .map(|s| xml_unescape(&s))
                .unwrap_or_default();
            columns.push(col_name);
        }
        cpos = tag_end + 1;
    }

    Some(TableDef {
        name,
        sheet: sheet_idx,
        range,
        columns,
        header_row_count,
        totals_row_count,
    })
}

fn parse_sheet_xml(
    xml: &str,
    shared_strings: &[SharedStringEntry],
    dxf_presets: &[String],
    cell_xfs: &[CellStyleSpec],
    date_system: DateSystem,
    sheet: &mut SheetModel,
) -> Result<(), PackageError> {
    if let Some(p_pos) = xml.find("<pane ") {
        if let Some(end) = xml[p_pos..].find("/>") {
            let tag = &xml[p_pos..p_pos + end + 2];
            if extract_attr(tag, "state").as_deref() == Some("frozen") {
                sheet.freeze_cols = extract_attr(tag, "xSplit")
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round().max(0.0) as u32)
                    .unwrap_or(0);
                sheet.freeze_rows = extract_attr(tag, "ySplit")
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round().max(0.0) as u32)
                    .unwrap_or(0);
            }
        }
    }

    let mut col_rest = xml;
    while let Some(pos) = col_rest.find("<col ") {
        let end = match col_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &col_rest[pos..pos + end + 2];
        if let (Some(min_s), Some(max_s)) = (extract_attr(tag, "min"), extract_attr(tag, "max")) {
            if let (Ok(min_c), Ok(max_c)) = (min_s.parse::<u32>(), max_s.parse::<u32>()) {
                let is_hidden = extract_attr(tag, "hidden").as_deref() == Some("1");
                let width_opt = extract_attr(tag, "width").and_then(|s| s.parse::<f64>().ok());
                for c in min_c..=max_c {
                    if is_hidden {
                        sheet.hidden_cols.push(c);
                    }
                    if let Some(w) = width_opt {
                        sheet.col_widths.insert(c, w);
                    }
                }
            }
        }
        col_rest = &col_rest[pos + end + 2..];
    }

    if let Some(af_pos) = xml.find("<autoFilter ") {
        if let Some(end) = xml[af_pos..].find('>') {
            let tag = &xml[af_pos..af_pos + end + 1];
            sheet.auto_filter = extract_attr(tag, "ref").map(|s| xml_unescape(&s));
        }
    }

    let mut cf_rest = xml;
    while let Some(pos) = cf_rest.find("<conditionalFormatting ") {
        let Some(open_end) = cf_rest[pos..].find('>') else {
            break;
        };
        let open_tag = &cf_rest[pos..pos + open_end + 1];
        let sqref = extract_attr(open_tag, "sqref")
            .map(|s| xml_unescape(&s))
            .unwrap_or_default();
        let after = &cf_rest[pos + open_end + 1..];
        let Some(close_pos) = after.find("</conditionalFormatting>") else {
            break;
        };
        let cf_body = &after[..close_pos];
        if let Some(rp) = cf_body.find("<cfRule ") {
            if let Some(r_end) = cf_body[rp..].find('>') {
                let r_tag = &cf_body[rp..rp + r_end + 1];
                let r_type = extract_attr(r_tag, "type").unwrap_or_default();
                let operator = if r_type == "containsText" {
                    "containsText".to_owned()
                } else {
                    extract_attr(r_tag, "operator").unwrap_or_else(|| "greaterThan".to_owned())
                };
                let value = extract_attr(r_tag, "text")
                    .map(|s| xml_unescape(&s))
                    .or_else(|| {
                        extract_element(&cf_body[rp..], "formula").map(|s| xml_unescape(&s))
                    })
                    .unwrap_or_default();
                let dxf_id = extract_attr(r_tag, "dxfId")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let preset = dxf_presets
                    .get(dxf_id)
                    .cloned()
                    .unwrap_or_else(|| "green".to_owned());
                sheet.cond_rules.push(SheetCondRule {
                    sqref,
                    operator,
                    value,
                    preset,
                });
            }
        }
        cf_rest = &after[close_pos + "</conditionalFormatting>".len()..];
    }

    let mut row_rest = xml;
    while let Some(pos) = row_rest.find("<row ") {
        let end = match row_rest[pos..].find('>') {
            Some(e) => e,
            None => break,
        };
        let tag = &row_rest[pos..pos + end + 1];
        if let Some(r_s) = extract_attr(tag, "r") {
            if let Ok(r) = r_s.parse::<u32>() {
                if extract_attr(tag, "hidden").as_deref() == Some("1") {
                    sheet.hidden_rows.push(r);
                }
                if let Some(ht_s) = extract_attr(tag, "ht") {
                    if let Ok(ht) = ht_s.parse::<f64>() {
                        if ht > 0.0 {
                            sheet.row_heights.insert(r, ht);
                        }
                    }
                }
            }
        }
        row_rest = &row_rest[pos + end + 1..];
    }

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

    for (name, raw) in top_level_elements(xml) {
        match name.as_str() {
            "sheetProtection" => sheet.sheet_protection_xml = Some(raw),
            "dataValidations" => sheet.data_validations_xml = Some(raw),
            "hyperlinks" => sheet.hyperlinks_xml = Some(raw),
            "tableParts" => sheet.table_parts_xml = Some(raw),
            "autoFilter" => {
                if !raw.trim_end().ends_with("/>") {
                    sheet.extra_sheet_xml.push(raw);
                }
            }
            "sheetData" | "sheetViews" | "cols" | "mergeCells"
            | "conditionalFormatting" | "drawing" | "legacyDrawing" => {}
            _ => sheet.extra_sheet_xml.push(raw),
        }
    }

    let mut shared_masters: BTreeMap<usize, (CellCoord, String)> = BTreeMap::new();
    let mut c_rest = xml;
    while let Some(pos) = c_rest.find("<c ") {
        let open_end = c_rest[pos..]
            .find('>')
            .ok_or_else(|| PackageError::CorruptXml("unclosed <c>".to_owned()))?;
        let tag = &c_rest[pos..pos + open_end + 1];
        if tag.ends_with("/>") {
            c_rest = &c_rest[pos + open_end + 1..];
            continue;
        }
        let body_start = pos + open_end + 1;
        let close = c_rest[body_start..]
            .find("</c>")
            .ok_or_else(|| PackageError::CorruptXml("missing </c>".to_owned()))?;
        let body = &c_rest[body_start..body_start + close];

        if let Some(r_ref) = extract_attr(tag, "r") {
            if let Ok(a1) = parse_a1_ref(&r_ref) {
                if let Some(s_attr) = extract_attr(tag, "s").and_then(|s| s.parse::<usize>().ok())
                {
                    if s_attr > 0 {
                        if let Some(spec) = cell_xfs.get(s_attr) {
                            if !spec.is_default() {
                                sheet.cell_styles.insert(a1.coord, spec.clone());
                            }
                        }
                    }
                }
                if let Some(cm) = extract_attr(tag, "cm") {
                    sheet.cell_cm.insert(a1.coord, cm);
                }
                let raw_f = extract_raw_formula(body);
                let mut formula: Option<String> = None;
                let mut shared_child_formula: Option<String> = None;
                if let Some(raw) = &raw_f {
                    if formula_has_attrs(raw) {
                        sheet.formula_xml.insert(a1.coord, raw.clone());
                    }
                    let is_shared = extract_attr(raw, "t").as_deref() == Some("shared");
                    let txt = formula_text_from_raw(raw);
                    if is_shared {
                        if let Some(si) =
                            extract_attr(raw, "si").and_then(|s| s.parse::<usize>().ok())
                        {
                            if let Some(text) = txt {
                                if !text.is_empty() {
                                    shared_masters
                                        .insert(si, (a1.coord, text.clone()));
                                    formula = Some(text);
                                } else if let Some((mcoord, mtext)) = shared_masters.get(&si) {
                                    let drow = i64::from(a1.coord.row.get()) - i64::from(mcoord.row.get());
                                    let dcol = i64::from(a1.coord.col.get()) - i64::from(mcoord.col.get());
                                    shared_child_formula =
                                        Some(shift_shared_formula_refs(mtext, drow, dcol));
                                }
                            } else if let Some((mcoord, mtext)) = shared_masters.get(&si) {
                                let drow = i64::from(a1.coord.row.get()) - i64::from(mcoord.row.get());
                                let dcol = i64::from(a1.coord.col.get()) - i64::from(mcoord.col.get());
                                shared_child_formula =
                                    Some(shift_shared_formula_refs(mtext, drow, dcol));
                            }
                        } else {
                            formula = txt;
                        }
                    } else {
                        formula = txt;
                    }
                }
                if let Some(text) = shared_child_formula {
                    sheet.shared_formulas.insert(a1.coord, text);
                }
                let t_attr = extract_attr(tag, "t");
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
                            Some(entry) => {
                                if entry.rich {
                                    sheet.rich_strings.insert(a1.coord, entry.raw.clone());
                                }
                                CellValue::Text(entry.text.clone())
                            }
                            None => CellValue::Error(CellError::Ref),
                        }
                    }
                    Some("inlineStr") => {
                        let v = extract_all_text(body);
                        CellValue::Text(v)
                    }
                    Some("str") => {
                        let v = extract_element(body, "v")
                            .map(|s| xml_unescape(&s))
                            .unwrap_or_default();
                        CellValue::Text(v)
                    }
                    Some("d") => {
                        let v = extract_element(body, "v").unwrap_or_default();
                        parse_iso8601_date_to_serial(&v, date_system)
                            .map(CellValue::number)
                            .unwrap_or(CellValue::Empty)
                    }
                    _ => match extract_element(body, "v") {
                        Some(v) => v
                            .parse::<f64>()
                            .map(CellValue::number)
                            .unwrap_or(CellValue::Empty),
                        None => CellValue::Empty,
                    },
                };
                sheet.cells.insert(
                    a1.coord,
                    CellEntry {
                        value: val,
                        formula,
                    },
                );
            }
        }
        c_rest = &c_rest[body_start + close + 4..];
    }

    Ok(())
}

fn parse_dxf_presets(styles_xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = styles_xml;
    while let Some(pos) = rest.find("<dxf>") {
        let Some(end) = rest[pos..].find("</dxf>") else {
            break;
        };
        let body = &rest[pos..pos + end];
        let preset = if body.contains("D4F0DF") || body.contains("0D5436") {
            "green"
        } else if body.contains("FFF3C4") || body.contains("6E5200") {
            "yellow"
        } else if body.contains("FBDCDA") || body.contains("8C1D18") {
            "red"
        } else {
            "accent_bold"
        };
        out.push(preset.to_owned());
        rest = &rest[pos + end + 6..];
    }
    out
}

fn parse_cell_xfs(styles_xml: &str) -> Vec<CellStyleSpec> {
    let mut num_fmts: BTreeMap<u32, String> = BTreeMap::new();
    let mut nf_rest = styles_xml;
    while let Some(pos) = nf_rest.find("<numFmt ") {
        let Some(end) = nf_rest[pos..].find("/>") else {
            break;
        };
        let tag = &nf_rest[pos..pos + end + 2];
        if let (Some(id_s), Some(code)) =
            (extract_attr(tag, "numFmtId"), extract_attr(tag, "formatCode"))
        {
            if let Ok(id) = id_s.parse::<u32>() {
                num_fmts.insert(id, xml_unescape(&code));
            }
        }
        nf_rest = &nf_rest[pos + end + 2..];
    }

    let mut fonts: Vec<(String, u16, bool, bool, bool, bool, String)> = Vec::new();
    if let Some(fs) = styles_xml.find("<fonts") {
        if let Some(fe) = styles_xml[fs..].find("</fonts>") {
            let mut f_rest = &styles_xml[fs..fs + fe];
            while let Some(p) = f_rest.find("<font>") {
                let Some(e) = f_rest[p..].find("</font>") else {
                    break;
                };
                let body = &f_rest[p + 6..p + e];
                let bold = body.contains("<b/>") || body.contains("<b ");
                let italic = body.contains("<i/>") || body.contains("<i ");
                let underline = body.contains("<u/>") || body.contains("<u ");
                let strike = body.contains("<strike/>") || body.contains("<strike ");
                let sz = body
                    .find("<sz ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "val"))
                    .and_then(|v| v.parse::<u16>().ok())
                    .unwrap_or(0);
                let name = body
                    .find("<name ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "val"))
                    .map(|s| xml_unescape(&s))
                    .unwrap_or_default();
                let color = body
                    .find("<color ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "rgb"))
                    .unwrap_or_default();
                fonts.push((name, sz, bold, italic, underline, strike, color));
                f_rest = &f_rest[p + e + 7..];
            }
        }
    }

    let mut borders_parsed: Vec<String> = Vec::new();
    if let Some(bs) = styles_xml.find("<borders") {
        if let Some(be) = styles_xml[bs..].find("</borders>") {
            let section = &styles_xml[bs..bs + be];
            let mut b_rest = section.find('>').map(|gt| &section[gt + 1..]).unwrap_or("");
            while let Some(p) = b_rest.find("<border") {
                let Some(e) = b_rest[p..].find("</border>") else {
                    break;
                };
                let body = &b_rest[p..p + e];
                let bname = crate::ooxml::parse_border_element_ooxml(body);
                borders_parsed.push(bname);
                b_rest = &b_rest[p + e + 9..];
            }
        }
    }

    let mut fills: Vec<String> = Vec::new();
    if let Some(fls) = styles_xml.find("<fills") {
        if let Some(fle) = styles_xml[fls..].find("</fills>") {
            let mut fl_rest = &styles_xml[fls..fls + fle];
            while let Some(p) = fl_rest.find("<fill>") {
                let Some(e) = fl_rest[p..].find("</fill>") else {
                    break;
                };
                let body = &fl_rest[p + 6..p + e];
                let rgb = body
                    .find("<fgColor ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "rgb"))
                    .unwrap_or_default();
                fills.push(rgb);
                fl_rest = &fl_rest[p + e + 7..];
            }
        }
    }

    let mut out = Vec::new();
    let Some(xs) = styles_xml.find("<cellXfs") else {
        return out;
    };
    let Some(xe) = styles_xml[xs..].find("</cellXfs>") else {
        return out;
    };
    let mut x_rest = &styles_xml[xs..xs + xe];
    while let Some(p) = x_rest.find("<xf ") {
        let Some(open_end) = x_rest[p..].find('>') else {
            break;
        };
        let tag = &x_rest[p..p + open_end + 1];
        let (body, next_off) = if tag.ends_with("/>") {
            ("", p + open_end + 1)
        } else if let Some(cl) = x_rest[p + open_end + 1..].find("</xf>") {
            (
                &x_rest[p + open_end + 1..p + open_end + 1 + cl],
                p + open_end + 1 + cl + 5,
            )
        } else {
            ("", p + open_end + 1)
        };
        let nf_id = extract_attr(tag, "numFmtId")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let font_id = extract_attr(tag, "fontId")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let fill_id = extract_attr(tag, "fillId")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let border_id = extract_attr(tag, "borderId")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let num_fmt = num_fmts
            .get(&nf_id)
            .cloned()
            .or_else(|| builtin_numfmt_code(nf_id).map(str::to_owned))
            .unwrap_or_default();
        let (font_name, font_size, bold, italic, underline, strikethrough, font_color) =
            fonts.get(font_id).cloned().unwrap_or_default();
        let fill_color = fills.get(fill_id).cloned().unwrap_or_default();
        let border = borders_parsed.get(border_id).cloned().unwrap_or_default();
        let (mut h_align, mut v_align, mut wrap) = (String::new(), String::new(), false);
        if let Some(ap) = body.find("<alignment ") {
            if let Some(ae) = body[ap..].find("/>") {
                let atag = &body[ap..ap + ae + 2];
                h_align = extract_attr(atag, "horizontal").unwrap_or_default();
                v_align = extract_attr(atag, "vertical").unwrap_or_default();
                wrap = extract_attr(atag, "wrapText").as_deref() == Some("1");
            }
        }
        out.push(CellStyleSpec {
            num_fmt,
            font_name,
            font_size,
            bold,
            italic,
            underline,
            strikethrough,
            border,
            font_color,
            fill_color,
            h_align,
            v_align,
            wrap,
        });
        x_rest = &x_rest[next_off..];
    }
    out
}

fn border_key_to_ooxml(key: &str) -> String {
    crate::ooxml::border_key_to_ooxml(key)
}

fn build_comments_vml(comments: &[SheetComment]) -> String {
    let mut out = String::from(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\
<o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout>\
<v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\">\
<v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>",
    );
    for (idx, cm) in comments.iter().enumerate() {
        let (row0, col0) = parse_a1_ref(&cm.cell)
            .map(|a| (a.coord.row0().get(), a.coord.col0().get()))
            .unwrap_or((0, 0));
        let shape_id = 1025 + idx;
        let anchor = format!(
            "{}, 15, {}, 10, {}, 31, {}, 9",
            col0 + 1,
            row0,
            col0 + 3,
            row0 + 3
        );
        out.push_str(&format!(
            "<v:shape id=\"_x0000_s{shape_id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:96pt;height:55.5pt;z-index:{};visibility:hidden\" fillcolor=\"infoBackground [80]\" o:insetmode=\"auto\">\
<v:fill color2=\"infoBackground [80]\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/>\
<v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"/></v:textbox>\
<x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row0}</x:Row><x:Column>{col0}</x:Column></x:ClientData></v:shape>",
            idx + 1
        ));
    }
    out.push_str("</xml>");
    out
}

fn build_chart_xml(
    sheet_name: &str,
    ch: &SheetChartSpec,
    series: &[ChartSeriesSpec],
) -> String {
    let sh_esc = xml_escape(sheet_name);
    let fallback;
    let sers: &[ChartSeriesSpec] = if series.is_empty() {
        fallback = [ChartSeriesSpec {
            title: ch.title.clone(),
            range: ch.range,
        }];
        &fallback
    } else {
        series
    };
    let mut ser_xml = String::new();
    for (i, s) in sers.iter().enumerate() {
        let c0 = col_index_to_label(s.range.start_col.get()).unwrap_or_else(|_| "A".to_owned());
        let c1 = col_index_to_label(s.range.end_col.get()).unwrap_or_else(|_| "A".to_owned());
        let val_ref = format!(
            "'{sh_esc}'!${c0}${}:${c1}${}",
            s.range.start_row, s.range.end_row
        );
        let title_xml = if s.title.is_empty() {
            String::new()
        } else {
            format!("<c:tx><c:v>{}</c:v></c:tx>", xml_escape(&s.title))
        };
        ser_xml.push_str(&format!(
            "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>{title_xml}<c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser>"
        ));
    }
    let title_esc = xml_escape(&ch.title);
    let plot_xml = match ch.chart_type {
        1 => format!(
            "<c:lineChart><c:grouping val=\"standard\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        2 => format!(
            "<c:pieChart><c:varyColors val=\"1\"/>{ser_xml}</c:pieChart>"
        ),
        _ => format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{title_esc}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>\
<c:plotArea><c:layout/>{plot_xml}</c:plotArea></c:chart></c:chartSpace>"
    )
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn worksheet_rank(name: &str) -> usize {
    match name {
        "sheetPr" => 1,
        "dimension" => 2,
        "sheetViews" => 3,
        "sheetFormatPr" => 4,
        "cols" => 5,
        "sheetData" => 6,
        "sheetCalcPr" => 7,
        "sheetProtection" => 8,
        "protectedRanges" => 9,
        "scenarios" => 10,
        "autoFilter" => 11,
        "sortState" => 12,
        "dataConsolidate" => 13,
        "customSheetViews" => 14,
        "mergeCells" => 15,
        "phoneticPr" => 16,
        "conditionalFormatting" => 17,
        "dataValidations" => 18,
        "hyperlinks" => 19,
        "printOptions" => 20,
        "pageMargins" => 21,
        "pageSetup" => 22,
        "headerFooter" => 23,
        "rowBreaks" => 24,
        "colBreaks" => 25,
        "customProperties" => 26,
        "cellWatches" => 27,
        "ignoredErrors" => 28,
        "smartTags" => 29,
        "drawing" => 30,
        "legacyDrawing" => 31,
        "legacyDrawingHF" => 32,
        "picture" => 33,
        "oleObjects" => 34,
        "controls" => 35,
        "webPublishItems" => 36,
        "tableParts" => 37,
        "extLst" => 40,
        _ => 39,
    }
}

fn workbook_rank(name: &str) -> usize {
    match name {
        "fileVersion" => 10,
        "fileSharing" => 20,
        "workbookPr" => 30,
        "AlternateContent" => 31,
        "revisionPtr" => 32,
        "workbookProtection" => 40,
        "bookViews" => 50,
        "sheets" => 60,
        "functionGroups" => 70,
        "externalReferences" => 80,
        "definedNames" => 90,
        "calcPr" => 100,
        "oleSize" => 110,
        "customWorkbookViews" => 120,
        "pivotCaches" => 130,
        "smartTagPr" => 140,
        "smartTagTypes" => 150,
        "webPublishing" => 160,
        "fileRecoveryPr" => 170,
        "webPublishObjects" => 180,
        "extLst" => 200,
        _ => 190,
    }
}

fn alloc_rel_id(used: &mut BTreeSet<String>, counter: &mut usize) -> String {
    loop {
        let id = format!("rId{}", *counter);
        *counter += 1;
        if used.insert(id.clone()) {
            return id;
        }
    }
}

fn is_calc_chain_rel_raw(raw: &str) -> bool {
    extract_attr(raw, "Type").is_some_and(|t| t.ends_with("/calcChain"))
}

fn is_calc_chain_path(path: &str) -> bool {
    path.eq_ignore_ascii_case("xl/calcchain.xml")
}

#[derive(Default)]
struct StylesSections {
    dxfs_items: Vec<String>,
    table_styles_raw: Option<String>,
    cell_styles_raw: Option<String>,
    cell_style_xfs_raw: Option<String>,
}

fn extract_styles_sections(raw_xml: &str) -> StylesSections {
    let mut out = StylesSections::default();
    for (name, raw) in top_level_elements(raw_xml) {
        match name.as_str() {
            "dxfs" => {
                out.dxfs_items = top_level_elements(&raw)
                    .into_iter()
                    .filter(|(n, _)| n == "dxf")
                    .map(|(_, item)| item)
                    .collect();
            }
            "tableStyles" => out.table_styles_raw = Some(raw),
            "cellStyles" => out.cell_styles_raw = Some(raw),
            "cellStyleXfs" => out.cell_style_xfs_raw = Some(raw),
            _ => {}
        }
    }
    out
}

fn sanitize_xf_open_tag(
    open_tag: &str,
    max_fonts: usize,
    max_fills: usize,
    max_borders: usize,
    valid_custom_nf: &BTreeSet<u32>,
) -> String {
    let Some(gt) = find_tag_end(open_tag, 0) else {
        return open_tag.to_owned();
    };
    let self_close = open_tag[..gt].trim_end().ends_with('/');
    let inner_end = if self_close {
        open_tag[..gt].rfind('/').unwrap_or(gt)
    } else {
        gt
    };
    let inner = &open_tag[1..inner_end];
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut out = String::with_capacity(open_tag.len());
    out.push('<');
    out.push_str(&inner[..i]);
    while i < bytes.len() {
        let ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&inner[ws_start..i]);
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let attr_name = &inner[name_start..i];
        out.push_str(attr_name);
        let pre_eq = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            out.push_str(&inner[pre_eq..i]);
            continue;
        }
        out.push_str(&inner[pre_eq..=i]);
        i += 1;
        let post_eq = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&inner[post_eq..i]);
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let q = bytes[i];
        let val_start = i + 1;
        let Some(end_rel) = inner[val_start..].find(q as char) else {
            out.push_str(&inner[i..]);
            break;
        };
        let raw_val = &inner[val_start..val_start + end_rel];
        let valid = match attr_name {
            "fontId" => raw_val.parse::<usize>().is_ok_and(|v| v < max_fonts),
            "fillId" => raw_val.parse::<usize>().is_ok_and(|v| v < max_fills),
            "borderId" => raw_val.parse::<usize>().is_ok_and(|v| v < max_borders),
            "numFmtId" => raw_val
                .parse::<u32>()
                .is_ok_and(|v| v < 164 || valid_custom_nf.contains(&v)),
            _ => true,
        };
        out.push(q as char);
        out.push_str(if valid { raw_val } else { "0" });
        out.push(q as char);
        i = val_start + end_rel + 1;
    }
    if self_close {
        out.push_str("/>");
    } else {
        out.push('>');
    }
    out
}

fn sanitize_cell_style_xfs(
    raw: &str,
    max_fonts: usize,
    max_fills: usize,
    max_borders: usize,
    valid_custom_nf: &BTreeSet<u32>,
) -> Option<(usize, String)> {
    let items: Vec<String> = top_level_elements(raw)
        .into_iter()
        .filter(|(n, _)| n == "xf")
        .map(|(_, xf)| {
            if let Some(gt) = find_tag_end(&xf, 0) {
                let open = &xf[..=gt];
                let rest = &xf[gt + 1..];
                let mut fixed =
                    sanitize_xf_open_tag(open, max_fonts, max_fills, max_borders, valid_custom_nf);
                fixed.push_str(rest);
                fixed
            } else {
                xf
            }
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    let mut xml = format!("<cellStyleXfs count=\"{}\">", items.len());
    for item in &items {
        xml.push_str(item);
    }
    xml.push_str("</cellStyleXfs>");
    Some((items.len(), xml))
}

fn cell_styles_fit(raw: &str, xf_count: usize) -> bool {
    let items = top_level_elements(raw);
    if items.is_empty() {
        return false;
    }
    items.iter().all(|(name, elem)| {
        if name != "cellStyle" {
            return true;
        }
        match extract_attr(elem, "xfId") {
            Some(v) => v.parse::<usize>().is_ok_and(|id| id < xf_count),
            None => true,
        }
    })
}

fn extra_content_type_kept(raw: &str) -> bool {
    let name = tag_local_of_element(raw);
    if name == "Override" {
        if let Some(ct) = extract_attr(raw, "ContentType") {
            if ct.to_ascii_lowercase().contains("calcchain+xml") {
                return false;
            }
        }
        if let Some(pn) = extract_attr(raw, "PartName") {
            let pn = pn.to_ascii_lowercase();
            if pn == "/xl/workbook.xml"
                || pn == "/xl/styles.xml"
                || pn == "/xl/sharedstrings.xml"
                || pn == "/xl/calcchain.xml"
                || pn.starts_with("/xl/worksheets/")
                || pn.starts_with("/xl/comments")
                || pn.starts_with("/xl/drawings/")
                || pn
                    .strip_prefix("/xl/charts/chart")
                    .and_then(|s| s.strip_suffix(".xml"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                return false;
            }
        }
    } else if name == "Default" {
        if let Some(ext) = extract_attr(raw, "Extension") {
            if matches!(ext.to_ascii_lowercase().as_str(), "rels" | "xml" | "vml") {
                return false;
            }
        }
    }
    true
}

fn format_cell_xml_raw(coord_ref: &str, value: &CellValue, raw_f: &str) -> String {
    match value {
        CellValue::Number(n) => {
            let norm = if *n == 0.0 { 0.0 } else { *n };
            format!("<c r=\"{coord_ref}\">{raw_f}<v>{norm}</v></c>")
        }
        CellValue::Bool(b) => {
            let v = if *b { "1" } else { "0" };
            format!("<c r=\"{coord_ref}\" t=\"b\">{raw_f}<v>{v}</v></c>")
        }
        CellValue::Error(CellError::Spill | CellError::Calc) => {
            // Dynamic-array error caches are not valid stored values in ECMA-376;
            // emit the formula without a cached `<v>` so Excel recalculates it.
            format!("<c r=\"{coord_ref}\">{raw_f}</c>")
        }
        CellValue::Error(e) => {
            format!(
                "<c r=\"{coord_ref}\" t=\"e\">{raw_f}<v>{}</v></c>",
                e.as_str()
            )
        }
        CellValue::Text(s) => {
            format!(
                "<c r=\"{coord_ref}\" t=\"str\">{raw_f}<v>{}</v></c>",
                xml_escape(s)
            )
        }
        CellValue::Empty | CellValue::Array { .. } | CellValue::Image(_) => {
            format!("<c r=\"{coord_ref}\">{raw_f}</c>")
        }
    }
}

pub fn read_package(
    bytes: &[u8],
    limits: &ZipLimits,
) -> Result<WorkbookPackage, PackageError> {
    let mut parts = read_zip_store(bytes, limits)?;

    let ct_raw = parts
        .remove("[Content_Types].xml")
        .ok_or_else(|| PackageError::CorruptXml("missing [Content_Types].xml".to_owned()))?;
    let ct_xml = utf8_xml(&ct_raw)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 content types".to_owned()))?;
    validate_xml_safety(ct_xml)?;
    let kind = if ct_xml.contains(CT_XLTX) {
        PackageKind::Xltx
    } else {
        PackageKind::Xlsx
    };
    let extra_content_types: Vec<String> = top_level_elements(ct_xml)
        .into_iter()
        .filter(|(name, _)| name == "Override" || name == "Default")
        .map(|(_, raw)| raw)
        .collect();

    let root_rels = parts
        .remove("_rels/.rels")
        .and_then(|b| utf8_xml(&b).ok().map(str::to_owned))
        .map(|s| parse_relationships(&s))
        .unwrap_or_default();
    let workbook_path = root_rels
        .iter()
        .find(|r| r.rel_type.ends_with("/officeDocument"))
        .map(|r| resolve_target("", &r.target))
        .unwrap_or_else(|| "xl/workbook.xml".to_owned());
    let wb_bytes = parts
        .remove(&workbook_path)
        .or_else(|| parts.remove("xl/workbook.xml"))
        .ok_or_else(|| PackageError::CorruptXml("missing xl/workbook.xml".to_owned()))?;
    let wb_xml_cow = read_sml_xml(&wb_bytes)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 workbook.xml".to_owned()))?;
    let wb_xml = wb_xml_cow.as_ref();
    validate_xml_safety(wb_xml)?;

    let wb_dir = parent_dir(&workbook_path).to_owned();
    let wb_rels_path = part_rels_path(&workbook_path);
    let wb_rels = parts
        .remove(&wb_rels_path)
        .or_else(|| parts.remove("xl/_rels/workbook.xml.rels"))
        .and_then(|b| utf8_xml(&b).ok().map(str::to_owned))
        .map(|s| parse_relationships(&s))
        .unwrap_or_default();
    // Drop stale calcChain parts on read so Excel rebuilds a clean chain after save.
    for rel in &wb_rels {
        if rel.rel_type.ends_with("/calcChain") {
            let cp = resolve_target(&wb_dir, &rel.target);
            parts.remove(&cp);
        }
    }
    parts.retain(|k, _| !is_calc_chain_path(k));
    let extra_workbook_rels: Vec<String> = wb_rels
        .iter()
        .filter(|r| {
            !(r.rel_type.ends_with("/worksheet")
                || r.rel_type.ends_with("/styles")
                || r.rel_type.ends_with("/sharedStrings")
                || r.rel_type.ends_with("/calcChain"))
        })
        .map(|r| r.raw.clone())
        .collect();

    let styles_path = wb_rels
        .iter()
        .find(|r| r.rel_type.ends_with("/styles"))
        .map(|r| resolve_target(&wb_dir, &r.target))
        .unwrap_or_else(|| format!("{wb_dir}/styles.xml"));
    let styles_bytes = parts.remove(&styles_path).or_else(|| {
        if styles_path != "xl/styles.xml" {
            parts.remove("xl/styles.xml")
        } else {
            None
        }
    });
    let mut raw_styles_xml: Option<String> = None;
    let (dxfs_presets, parsed_xfs) = match styles_bytes {
        Some(raw) => read_sml_xml(&raw)
            .ok()
            .map(|sx| {
                raw_styles_xml = Some(sx.as_ref().to_owned());
                (parse_dxf_presets(&sx), parse_cell_xfs(&sx))
            })
            .unwrap_or_default(),
        None => (Vec::new(), Vec::new()),
    };

    let shared_path = wb_rels
        .iter()
        .find(|r| r.rel_type.ends_with("/sharedStrings"))
        .map(|r| resolve_target(&wb_dir, &r.target))
        .unwrap_or_else(|| format!("{wb_dir}/sharedStrings.xml"));
    let shared_bytes = parts.remove(&shared_path).or_else(|| {
        if shared_path != "xl/sharedStrings.xml" {
            parts.remove("xl/sharedStrings.xml")
        } else {
            None
        }
    });
    let shared_strings: Vec<SharedStringEntry> = match shared_bytes {
        Some(raw) => {
            let xml = read_sml_xml(&raw)
                .map_err(|_| PackageError::CorruptXml("invalid utf8 sharedStrings.xml".to_owned()))?;
            parse_shared_strings_rich(&xml)?
        }
        None => Vec::new(),
    };

    let extra_workbook_xml: Vec<String> = top_level_elements(wb_xml)
        .into_iter()
        .filter(|(name, _)| !matches!(name.as_str(), "workbookPr" | "sheets" | "definedNames"))
        .map(|(_, raw)| raw)
        .collect();

    let date_system = if extract_attr(wb_xml, "date1904").as_deref() == Some("1") {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    };

    let mut pkg = WorkbookPackage::new(kind, date_system);
    pkg.extra_content_types = extra_content_types;
    pkg.extra_workbook_rels = extra_workbook_rels;
    pkg.extra_workbook_xml = extra_workbook_xml;
    pkg.extra_workbook_xmlns = root_xmlns_attrs(wb_xml);
    pkg.raw_styles_xml = raw_styles_xml;

    let mut sheet_idx = 0usize;
    let mut rest = wb_xml;
    while let Some(pos) = rest.find("<sheet ") {
        let Some(tag_end) = find_tag_end(rest, pos) else {
            return Err(PackageError::CorruptXml("unclosed <sheet>".to_owned()));
        };
        let tag = &rest[pos..=tag_end];
        let name = extract_attr(tag, "name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_else(|| format!("Sheet{}", sheet_idx + 1));
        let vis = extract_attr(tag, "state").unwrap_or_else(|| "visible".to_owned());
        sheet_idx += 1;

        let canonical_sheet_path = format!("{wb_dir}/worksheets/sheet{sheet_idx}.xml");
        let rid = extract_attr(tag, "r:id");
        let sheet_path = rid
            .and_then(|id| wb_rels.iter().find(|r| r.id == id))
            .map(|r| resolve_target(&wb_dir, &r.target))
            .unwrap_or_else(|| canonical_sheet_path.clone());

        let mut sheet = SheetModel::new(name);
        sheet.visibility = vis;

        let sheet_rels_path = part_rels_path(&sheet_path);
        let sheet_rels = parts
            .remove(&sheet_rels_path)
            .and_then(|b| utf8_xml(&b).ok().map(str::to_owned))
            .map(|s| parse_relationships(&s))
            .unwrap_or_default();
        let sheet_dir = parent_dir(&sheet_path).to_owned();

        let sheet_bytes = parts.remove(&sheet_path).or_else(|| {
            if sheet_path != canonical_sheet_path {
                parts.remove(&canonical_sheet_path)
            } else {
                None
            }
        });
        let sheet_xml_opt = match sheet_bytes {
            Some(sb) => {
                let s_xml = read_sml_xml(&sb).map_err(|_| {
                    PackageError::CorruptXml(format!("invalid utf8 {sheet_path}"))
                })?;
                validate_xml_safety(&s_xml)?;
                Some(s_xml.into_owned())
            }
            None => None,
        };

        let comments_path = sheet_rels
            .iter()
            .find(|r| r.rel_type.ends_with("/comments"))
            .map(|r| resolve_target(&sheet_dir, &r.target))
            .or_else(|| {
                let cp = format!("{wb_dir}/comments{}.xml", sheet_idx);
                parts.contains_key(&cp).then_some(cp)
            });
        if let Some(cp) = comments_path {
            if let Some(c_bytes) = parts.remove(&cp) {
                if let Ok(c_xml) = read_sml_xml(&c_bytes) {
                    parse_comments_xml(&c_xml, &mut sheet);
                }
            }
        }
        for rel in &sheet_rels {
            if rel.rel_type.ends_with("/vmlDrawing") {
                let vp = resolve_target(&sheet_dir, &rel.target);
                parts.remove(&vp);
            }
        }

        let drawing_rid = sheet_xml_opt
            .as_deref()
            .and_then(|sx| find_top_level_attr(sx, "drawing", "r:id"));
        let drawing_rel = drawing_rid
            .as_deref()
            .and_then(|rid| sheet_rels.iter().find(|r| r.id == rid))
            .or_else(|| {
                sheet_rels
                    .iter()
                    .find(|r| r.rel_type.ends_with("/drawing"))
            });
        if let Some(rel) = drawing_rel {
            let drawing_path = resolve_target(&sheet_dir, &rel.target);
            if let Some(d_bytes) = parts.remove(&drawing_path) {
                if let Ok(d_xml) = utf8_xml(&d_bytes) {
                    let _ = validate_xml_safety(d_xml);
                    let d_rels_path = part_rels_path(&drawing_path);
                    let d_rels = parts
                        .remove(&d_rels_path)
                        .and_then(|b| utf8_xml(&b).ok().map(str::to_owned))
                        .map(|s| parse_relationships(&s))
                        .unwrap_or_default();
                    let drawing_dir = parent_dir(&drawing_path).to_owned();
                    for (chart_rid, pos_x, pos_y, width, height, anchor) in
                        parse_drawing_anchors(d_xml)
                    {
                        let chart_path = d_rels
                            .iter()
                            .find(|r| r.id == chart_rid)
                            .map(|r| resolve_target(&drawing_dir, &r.target));
                        let Some(chart_path) = chart_path else { continue };
                        let Some(chart_bytes) = parts.remove(&chart_path) else {
                            continue;
                        };
                        let Ok(chart_xml) = utf8_xml(&chart_bytes) else {
                            continue;
                        };
                        if let Some((spec, series)) =
                            parse_chart_xml(chart_xml, pos_x, pos_y, width, height, anchor)
                        {
                            let idx = sheet.charts.len();
                            sheet.charts.push(spec);
                            sheet.chart_series.insert(idx, series);
                            sheet.chart_anchors.insert(idx, anchor);
                        }
                    }
                }
            }
        }

        sheet.extra_sheet_rels = sheet_rels
            .iter()
            .filter(|r| {
                !(r.rel_type.ends_with("/comments")
                    || r.rel_type.ends_with("/vmlDrawing")
                    || r.rel_type.ends_with("/drawing"))
            })
            .map(|r| r.raw.clone())
            .collect();

        for rel in &sheet_rels {
            if rel.rel_type.ends_with("/table") {
                let table_path = resolve_target(&sheet_dir, &rel.target);
                if let Some(t_bytes) = parts.get(&table_path) {
                    if let Ok(t_xml) = read_sml_xml(t_bytes) {
                        if let Some(tdef) = parse_table_xml(&t_xml, pkg.sheets.len()) {
                            sheet.tables.push(tdef);
                        }
                    }
                }
            }
        }

        if let Some(s_xml) = sheet_xml_opt.as_deref() {
            sheet.extra_sheet_xmlns = root_xmlns_attrs(s_xml);
            parse_sheet_xml(
                s_xml,
                &shared_strings,
                &dxfs_presets,
                &parsed_xfs,
                date_system,
                &mut sheet,
            )?;
        }

        pkg.sheets.push(sheet);
        rest = &rest[tag_end + 1..];
    }

    let mut nr_rest = wb_xml;
    while let Some(pos) = nr_rest.find("<definedName ") {
        let open_end = nr_rest[pos..]
            .find('>')
            .ok_or_else(|| PackageError::CorruptXml("unclosed <definedName>".to_owned()))?;
        let tag = &nr_rest[pos..pos + open_end + 1];
        let after = &nr_rest[pos + open_end + 1..];
        let close = after
            .find("</definedName>")
            .ok_or_else(|| PackageError::CorruptXml("missing </definedName>".to_owned()))?;
        let refers_to = xml_unescape(&after[..close]);
        let name = extract_attr(tag, "name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_default();
        let scope_sheet = extract_attr(tag, "localSheetId").and_then(|s| s.parse::<usize>().ok());
        pkg.defined_names.push(NamedRange {
            name,
            scope_sheet,
            refers_to,
        });
        nr_rest = &after[close + "</definedName>".len()..];
    }

    pkg.passthrough_parts = parts;
    Ok(pkg)
}

pub fn write_package(pkg: &WorkbookPackage) -> Result<Vec<u8>, PackageError> {
    let mut parts = pkg.passthrough_parts.clone();

    // Always strip stale calcChain parts (and any matching workbook rels) on save so
    // Excel rebuilds a valid calculation chain matching renumbered sheetIds.
    let mut stale_calc_targets: BTreeSet<String> = BTreeSet::new();
    let kept_extra_wb_rels: Vec<&str> = pkg
        .extra_workbook_rels
        .iter()
        .filter(|raw| {
            if is_calc_chain_rel_raw(raw) {
                if let Some(target) = extract_attr(raw, "Target") {
                    stale_calc_targets.insert(resolve_target("xl", &target).to_ascii_lowercase());
                }
                false
            } else {
                true
            }
        })
        .map(String::as_str)
        .collect();
    parts.retain(|k, _| {
        !is_calc_chain_path(k) && !stale_calc_targets.contains(&k.to_ascii_lowercase())
    });

    let styles_sec = pkg
        .raw_styles_xml
        .as_deref()
        .map(extract_styles_sections)
        .unwrap_or_default();
    let has_custom_cell_styles = styles_sec
        .cell_styles_raw
        .as_deref()
        .is_some_and(|s| top_level_elements(s).len() > 1);
    let has_preserved_styles = !styles_sec.dxfs_items.is_empty()
        || styles_sec.table_styles_raw.is_some()
        || has_custom_cell_styles;

    let main_ct = match pkg.kind {
        PackageKind::Xlsx => CT_XLSX,
        PackageKind::Xltx => CT_XLTX,
    };

    let sheet_has_comments: Vec<bool> = pkg.sheets.iter().map(|s| !s.comments.is_empty()).collect();
    let sheet_has_drawing: Vec<bool> = pkg.sheets.iter().map(|s| !s.charts.is_empty()).collect();
    let has_any_cf = pkg.sheets.iter().any(|s| !s.cond_rules.is_empty());
    let has_any_styles = pkg.sheets.iter().any(|s| !s.cell_styles.is_empty());
    let write_styles = has_any_cf || has_any_styles || has_preserved_styles;

    // Shared string table for preserved rich-text cells.
    let mut shared_xml_entries: Vec<String> = Vec::new();
    let mut sheet_rich_ids: Vec<BTreeMap<CellCoord, usize>> = Vec::with_capacity(pkg.sheets.len());
    for s in &pkg.sheets {
        let mut map = BTreeMap::new();
        for (&coord, entry) in &s.cells {
            if !matches!(entry.value, CellValue::Text(_)) || entry.formula.is_some() {
                continue;
            }
            if s.formula_xml.contains_key(&coord) {
                continue;
            }
            if let Some(raw) = s.rich_strings.get(&coord) {
                let pos = match shared_xml_entries.iter().position(|e| e == raw) {
                    Some(p) => p,
                    None => {
                        let p = shared_xml_entries.len();
                        shared_xml_entries.push(raw.clone());
                        p
                    }
                };
                map.insert(coord, pos);
            }
        }
        sheet_rich_ids.push(map);
    }
    let has_shared = !shared_xml_entries.is_empty();
    let total_charts: usize = pkg.sheets.iter().map(|s| s.charts.len()).sum();

    // [Content_Types].xml
    let mut ct_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/>",
    );
    ct_xml.push_str(&format!(
        "<Override PartName=\"/xl/workbook.xml\" ContentType=\"{main_ct}\"/>"
    ));
    if write_styles {
        ct_xml.push_str(
            "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
        );
    }
    if has_shared {
        ct_xml.push_str(
            "<Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>",
        );
    }
    for i in 0..pkg.sheets.len() {
        ct_xml.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
        if sheet_has_comments[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/comments{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>",
                i + 1
            ));
        }
        if sheet_has_drawing[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/drawings/drawing{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>",
                i + 1
            ));
        }
    }
    for idx in 1..=total_charts {
        ct_xml.push_str(&format!(
            "<Override PartName=\"/xl/charts/chart{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
        ));
    }
    for raw in &pkg.extra_content_types {
        if extra_content_type_kept(raw) {
            ct_xml.push_str(raw);
        }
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

    // Build styles table first (needs numFmt lookup + cellXfs map per sheet).
    // Preserve original <dxf> entries at indices 0..K so table*.xml *DxfId refs stay valid.
    let mut dxfs: Vec<String> = styles_sec.dxfs_items;
    let mut sheet_cf_dxf_ids: Vec<Vec<usize>> = Vec::with_capacity(pkg.sheets.len());
    for s in &pkg.sheets {
        let mut ids = Vec::with_capacity(s.cond_rules.len());
        for rule in &s.cond_rules {
            let dxf_id = dxfs.len();
            let dxf_xml = match rule.preset.as_str() {
                "green" => "<dxf><font><color rgb=\"FF0D5436\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFD4F0DF\"/></patternFill></fill></dxf>".to_owned(),
                "yellow" => "<dxf><font><color rgb=\"FF6E5200\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFFFF3C4\"/></patternFill></fill></dxf>".to_owned(),
                "red" => "<dxf><font><color rgb=\"FF8C1D18\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFFBDCDA\"/></patternFill></fill></dxf>".to_owned(),
                _ => "<dxf><font><b/><color rgb=\"FF167A52\"/></font></dxf>".to_owned(),
            };
            dxfs.push(dxf_xml);
            ids.push(dxf_id);
        }
        sheet_cf_dxf_ids.push(ids);
    }

    let mut num_fmts: Vec<String> = Vec::new();
    let mut fonts: Vec<(String, u16, bool, bool, bool, bool, String)> = vec![(
        "Calibri".to_owned(),
        11,
        false,
        false,
        false,
        false,
        String::new(),
    )];
    let mut fills: Vec<String> = vec![String::new(), "gray125".to_owned()];
    let mut borders: Vec<String> = vec!["none".to_owned()];
    let mut xfs: Vec<(u32, usize, usize, usize, String, String, bool)> = vec![(
        0,
        0,
        0,
        0,
        String::new(),
        String::new(),
        false,
    )];
    let mut xf_lookup: std::collections::HashMap<CellStyleSpec, usize> =
        std::collections::HashMap::new();
    let mut sheet_cell_xfs: Vec<BTreeMap<CellCoord, usize>> =
        Vec::with_capacity(pkg.sheets.len());

    fn norm_argb(hex: &str) -> String {
        let h = hex.trim().trim_start_matches('#').to_ascii_uppercase();
        if h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            format!("FF{h}")
        } else if h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            h
        } else {
            String::new()
        }
    }

    for s in &pkg.sheets {
        let mut map = BTreeMap::new();
        for (&coord, st) in &s.cell_styles {
            if st.is_default() {
                continue;
            }
            let xf_id = if let Some(&existing) = xf_lookup.get(st) {
                existing
            } else {
                let nf_id = if st.num_fmt.is_empty() || st.num_fmt.eq_ignore_ascii_case("General")
                {
                    0u32
                } else if let Some(id) = builtin_numfmt_id(&st.num_fmt) {
                    id
                } else if let Some(pos) = num_fmts.iter().position(|n| n == &st.num_fmt) {
                    164 + pos as u32
                } else {
                    let id = 164 + num_fmts.len() as u32;
                    num_fmts.push(st.num_fmt.clone());
                    id
                };
                let fkey = (
                    if st.font_name.is_empty() {
                        "Calibri".to_owned()
                    } else {
                        st.font_name.clone()
                    },
                    if st.font_size == 0 { 11 } else { st.font_size },
                    st.bold,
                    st.italic,
                    st.underline,
                    st.strikethrough,
                    norm_argb(&st.font_color),
                );
                let font_id = if let Some(pos) = fonts.iter().position(|f| f == &fkey) {
                    pos
                } else {
                    fonts.push(fkey);
                    fonts.len() - 1
                };
                let fill_argb = norm_argb(&st.fill_color);
                let fill_id = if fill_argb.is_empty() {
                    0
                } else if let Some(pos) = fills.iter().position(|f| f == &fill_argb) {
                    pos
                } else {
                    fills.push(fill_argb);
                    fills.len() - 1
                };
                let bkey = if st.border.is_empty() {
                    "none".to_owned()
                } else {
                    st.border.clone()
                };
                let border_id = if let Some(pos) = borders.iter().position(|b| b == &bkey) {
                    pos
                } else {
                    borders.push(bkey);
                    borders.len() - 1
                };
                let id = xfs.len();
                xfs.push((
                    nf_id,
                    font_id,
                    fill_id,
                    border_id,
                    st.h_align.clone(),
                    st.v_align.clone(),
                    st.wrap,
                ));
                xf_lookup.insert(st.clone(), id);
                id
            };
            map.insert(coord, xf_id);
        }
        sheet_cell_xfs.push(map);
    }

    if write_styles {
        let mut styles_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"",
        );
        if let Some(raw) = pkg.raw_styles_xml.as_deref() {
            for ns in root_xmlns_attrs(raw) {
                styles_xml.push(' ');
                styles_xml.push_str(&ns);
            }
        }
        styles_xml.push('>');
        if !num_fmts.is_empty() {
            styles_xml.push_str(&format!("<numFmts count=\"{}\">", num_fmts.len()));
            for (idx, code) in num_fmts.iter().enumerate() {
                styles_xml.push_str(&format!(
                    "<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>",
                    164 + idx,
                    xml_escape(code)
                ));
            }
            styles_xml.push_str("</numFmts>");
        }
        styles_xml.push_str(&format!("<fonts count=\"{}\">", fonts.len()));
        for (fname, fsz, bold, italic, underline, strike, fcol) in &fonts {
            styles_xml.push_str("<font>");
            if *bold {
                styles_xml.push_str("<b/>");
            }
            if *italic {
                styles_xml.push_str("<i/>");
            }
            if *underline {
                styles_xml.push_str("<u/>");
            }
            if *strike {
                styles_xml.push_str("<strike/>");
            }
            styles_xml.push_str(&format!("<sz val=\"{fsz}\"/>"));
            if !fcol.is_empty() {
                styles_xml.push_str(&format!("<color rgb=\"{fcol}\"/>"));
            }
            styles_xml.push_str(&format!("<name val=\"{}\"/></font>", xml_escape(fname)));
        }
        styles_xml.push_str("</fonts>");
        styles_xml.push_str(&format!("<fills count=\"{}\">", fills.len()));
        for fill in &fills {
            if fill.is_empty() {
                styles_xml.push_str("<fill><patternFill patternType=\"none\"/></fill>");
            } else if fill == "gray125" {
                styles_xml.push_str("<fill><patternFill patternType=\"gray125\"/></fill>");
            } else {
                styles_xml.push_str(&format!(
                    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"{fill}\"/><bgColor indexed=\"64\"/></patternFill></fill>"
                ));
            }
        }
        styles_xml.push_str("</fills>");
        styles_xml.push_str(&format!("<borders count=\"{}\">", borders.len()));
        for b in &borders {
            styles_xml.push_str(&border_key_to_ooxml(b));
        }
        let valid_custom_nf: BTreeSet<u32> = (0..num_fmts.len()).map(|i| 164 + i as u32).collect();
        let preserved_cs = styles_sec
            .cell_style_xfs_raw
            .as_deref()
            .zip(styles_sec.cell_styles_raw.as_deref())
            .and_then(|(csx, cs)| {
                let (xf_count, sanitized_csx) = sanitize_cell_style_xfs(
                    csx,
                    fonts.len(),
                    fills.len(),
                    borders.len(),
                    &valid_custom_nf,
                )?;
                if cell_styles_fit(cs, xf_count) {
                    Some((sanitized_csx, cs))
                } else {
                    None
                }
            });
        let (cell_style_xfs_xml, cell_styles_xml) = match preserved_cs {
            Some((csx, cs)) => (csx, cs),
            None => (
                "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>".to_owned(),
                "<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>",
            ),
        };
        styles_xml.push_str("</borders>");
        styles_xml.push_str(&cell_style_xfs_xml);
        styles_xml.push_str(&format!("<cellXfs count=\"{}\">", xfs.len()));
        for (nf_id, font_id, fill_id, border_id, ha, va, wrap) in &xfs {
            let apply_nf = if *nf_id > 0 {
                " applyNumberFormat=\"1\""
            } else {
                ""
            };
            let apply_f = if *font_id > 0 { " applyFont=\"1\"" } else { "" };
            let apply_fl = if *fill_id > 0 { " applyFill=\"1\"" } else { "" };
            let apply_bd = if *border_id > 0 {
                " applyBorder=\"1\""
            } else {
                ""
            };
            let has_align = !ha.is_empty() || !va.is_empty() || *wrap;
            let apply_al = if has_align { " applyAlignment=\"1\"" } else { "" };
            if has_align {
                let ha_a = if ha.is_empty() {
                    String::new()
                } else {
                    format!(" horizontal=\"{}\"", xml_escape(ha))
                };
                let va_a = if va.is_empty() {
                    String::new()
                } else {
                    format!(" vertical=\"{}\"", xml_escape(va))
                };
                let wr_a = if *wrap { " wrapText=\"1\"" } else { "" };
                styles_xml.push_str(&format!(
                    "<xf numFmtId=\"{nf_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_nf}{apply_f}{apply_fl}{apply_bd}{apply_al}><alignment{ha_a}{va_a}{wr_a}/></xf>"
                ));
            } else {
                styles_xml.push_str(&format!(
                    "<xf numFmtId=\"{nf_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_nf}{apply_f}{apply_fl}{apply_bd}/>"
                ));
            }
        }
        styles_xml.push_str("</cellXfs>");
        styles_xml.push_str(cell_styles_xml);
        if !dxfs.is_empty() {
            styles_xml.push_str(&format!("<dxfs count=\"{}\">", dxfs.len()));
            for d in &dxfs {
                styles_xml.push_str(d);
            }
            styles_xml.push_str("</dxfs>");
        }
        if let Some(ts) = &styles_sec.table_styles_raw {
            styles_xml.push_str(ts);
        }
        styles_xml.push_str("</styleSheet>");
        parts.insert("xl/styles.xml".to_owned(), styles_xml.into_bytes());
    }

    if has_shared {
        let mut sst = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{}\" uniqueCount=\"{}\">",
            shared_xml_entries.len(),
            shared_xml_entries.len()
        );
        for raw in &shared_xml_entries {
            sst.push_str(raw);
        }
        sst.push_str("</sst>");
        parts.insert("xl/sharedStrings.xml".to_owned(), sst.into_bytes());
    }

    // Workbook relationships: allocate IDs avoiding preserved extra relationships.
    let mut used_rids: BTreeSet<String> = kept_extra_wb_rels
        .iter()
        .filter_map(|r| extract_attr(r, "Id"))
        .collect();
    let mut rel_counter = 0usize;
    let mut sheet_rids: Vec<String> = Vec::with_capacity(pkg.sheets.len());
    for _ in &pkg.sheets {
        sheet_rids.push(alloc_rel_id(&mut used_rids, &mut rel_counter));
    }
    let styles_rid = if write_styles {
        Some(alloc_rel_id(&mut used_rids, &mut rel_counter))
    } else {
        None
    };
    let shared_rid = if has_shared {
        Some(alloc_rel_id(&mut used_rids, &mut rel_counter))
    } else {
        None
    };
    let mut wb_rels_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (i, rid) in sheet_rids.iter().enumerate() {
        wb_rels_xml.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
            i + 1
        ));
    }
    if let Some(rid) = &styles_rid {
        wb_rels_xml.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
        ));
    }
    if let Some(rid) = &shared_rid {
        wb_rels_xml.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/>"
        ));
    }
    for raw in &kept_extra_wb_rels {
        wb_rels_xml.push_str(raw);
    }
    wb_rels_xml.push_str("</Relationships>");
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), wb_rels_xml.into_bytes());

    // Workbook XML with preserved unknown elements in schema order.
    let date1904 = if pkg.date_system == DateSystem::Date1904 {
        "1"
    } else {
        "0"
    };
    let mut wb_pieces: Vec<(usize, usize, String)> = Vec::new();
    let mut wb_seq = 0usize;
    let mut push_wb = |wb_pieces: &mut Vec<(usize, usize, String)>, rank: usize, xml: String| {
        wb_pieces.push((rank, wb_seq, xml));
        wb_seq += 1;
    };
    push_wb(
        &mut wb_pieces,
        workbook_rank("workbookPr"),
        format!("<workbookPr date1904=\"{date1904}\"/>"),
    );
    let mut sheets_xml = String::from("<sheets>");
    for (i, s) in pkg.sheets.iter().enumerate() {
        sheets_xml.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{}\" state=\"{}\" r:id=\"{}\"/>",
            xml_escape(&s.name),
            i + 1,
            xml_escape(&s.visibility),
            sheet_rids[i]
        ));
    }
    sheets_xml.push_str("</sheets>");
    push_wb(&mut wb_pieces, workbook_rank("sheets"), sheets_xml);
    if !pkg.defined_names.is_empty() {
        let mut dn = String::from("<definedNames>");
        for nr in &pkg.defined_names {
            let scope_attr = match nr.scope_sheet {
                Some(idx) => format!(" localSheetId=\"{idx}\""),
                None => String::new(),
            };
            dn.push_str(&format!(
                "<definedName name=\"{}\"{scope_attr}>{}</definedName>",
                xml_escape(&nr.name),
                xml_escape(&nr.refers_to)
            ));
        }
        dn.push_str("</definedNames>");
        push_wb(&mut wb_pieces, workbook_rank("definedNames"), dn);
    }
    for raw in &pkg.extra_workbook_xml {
        let local = tag_local_of_element(raw);
        let rank = workbook_rank(&local);
        push_wb(&mut wb_pieces, rank, raw.clone());
    }
    wb_pieces.sort_by_key(|(rank, seq, _)| (*rank, *seq));
    let mut wb_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"",
    );
    for ns in &pkg.extra_workbook_xmlns {
        wb_xml.push(' ');
        wb_xml.push_str(ns);
    }
    wb_xml.push('>');
    for (_, _, piece) in wb_pieces {
        wb_xml.push_str(&piece);
    }
    wb_xml.push_str("</workbook>");
    parts.insert("xl/workbook.xml".to_owned(), wb_xml.into_bytes());

    let mut write_chart_idx = 0usize;
    for (i, s) in pkg.sheets.iter().enumerate() {
        let mut pieces: Vec<(usize, usize, String)> = Vec::new();
        let mut seq = 0usize;
        let mut push_sheet = |pieces: &mut Vec<(usize, usize, String)>, rank: usize, xml: String| {
            pieces.push((rank, seq, xml));
            seq += 1;
        };

        // sheetViews (freeze panes)
        if s.freeze_rows > 0 || s.freeze_cols > 0 {
            let top_left_col =
                col_index_to_label(s.freeze_cols + 1).unwrap_or_else(|_| "A".to_owned());
            let top_left_row = s.freeze_rows + 1;
            let active_pane = if s.freeze_rows > 0 && s.freeze_cols > 0 {
                "bottomRight"
            } else if s.freeze_rows > 0 {
                "bottomLeft"
            } else {
                "topRight"
            };
            push_sheet(
                &mut pieces,
                worksheet_rank("sheetViews"),
                format!(
                    "<sheetViews><sheetView workbookViewId=\"0\"><pane xSplit=\"{}\" ySplit=\"{}\" topLeftCell=\"{top_left_col}{top_left_row}\" activePane=\"{active_pane}\" state=\"frozen\"/></sheetView></sheetViews>",
                    s.freeze_cols, s.freeze_rows
                ),
            );
        }

        // cols
        if !s.hidden_cols.is_empty() || !s.col_widths.is_empty() {
            let mut col_ids: BTreeSet<u32> = s.hidden_cols.iter().copied().collect();
            col_ids.extend(s.col_widths.keys().copied());
            let mut cols_xml = String::from("<cols>");
            for c in col_ids {
                let hidden_attr = if s.hidden_cols.contains(&c) {
                    " hidden=\"1\""
                } else {
                    ""
                };
                let width_attr = match s.col_widths.get(&c) {
                    Some(w) => format!(" width=\"{w:.2}\" customWidth=\"1\""),
                    None => String::new(),
                };
                cols_xml.push_str(&format!(
                    "<col min=\"{c}\" max=\"{c}\"{width_attr}{hidden_attr}/>"
                ));
            }
            cols_xml.push_str("</cols>");
            push_sheet(&mut pieces, worksheet_rank("cols"), cols_xml);
        }

        // sheetData
        let mut rows: BTreeMap<u32, Vec<(CellCoord, &CellEntry)>> = BTreeMap::new();
        for (&coord, entry) in &s.cells {
            rows.entry(coord.row.get()).or_default().push((coord, entry));
        }
        for &hr in &s.hidden_rows {
            rows.entry(hr).or_default();
        }
        for &rh in s.row_heights.keys() {
            rows.entry(rh).or_default();
        }
        let mut data_xml = String::from("<sheetData>");
        for (r, cells) in rows {
            let mut row_attrs = String::new();
            if let Some(ht) = s.row_heights.get(&r) {
                row_attrs.push_str(&format!(" ht=\"{}\" customHeight=\"1\"", fmt_num(*ht)));
            }
            if s.hidden_rows.contains(&r) {
                row_attrs.push_str(" hidden=\"1\"");
            }
            data_xml.push_str(&format!("<row r=\"{r}\"{row_attrs}>"));
            for (coord, entry) in cells {
                let addr = coord.format_a1();
                let raw_f = s.formula_xml.get(&coord).map(String::as_str);
                let rich_idx = sheet_rich_ids
                    .get(i)
                    .and_then(|m| m.get(&coord))
                    .copied();
                let mut cell_xml = if let Some(raw) = raw_f {
                    format_cell_xml_raw(&addr, &entry.value, raw)
                } else if let Some(idx) = rich_idx {
                    format!("<c r=\"{addr}\" t=\"s\"><v>{idx}</v></c>")
                } else {
                    crate::ooxml::format_cell_xml(&addr, &entry.value, entry.formula.as_deref())
                };
                if let Some(&xf_id) = sheet_cell_xfs.get(i).and_then(|m| m.get(&coord)) {
                    if xf_id > 0 {
                        let needle = format!("<c r=\"{addr}\"");
                        let repl = format!("<c r=\"{addr}\" s=\"{xf_id}\"");
                        cell_xml = cell_xml.replacen(&needle, &repl, 1);
                    }
                }
                if let Some(cm) = s.cell_cm.get(&coord) {
                    let needle = format!("<c r=\"{addr}\"");
                    let repl = format!("<c r=\"{addr}\" cm=\"{}\"", xml_escape(cm));
                    cell_xml = cell_xml.replacen(&needle, &repl, 1);
                }
                data_xml.push_str(&cell_xml);
            }
            data_xml.push_str("</row>");
        }
        data_xml.push_str("</sheetData>");
        push_sheet(&mut pieces, worksheet_rank("sheetData"), data_xml);

        if let Some(raw) = &s.sheet_protection_xml {
            push_sheet(&mut pieces, worksheet_rank("sheetProtection"), raw.clone());
        }
        if let Some(af) = &s.auto_filter {
            let has_raw_af = s.extra_sheet_xml.iter().any(|x| {
                let open = x.trim_start().split('>').next().unwrap_or(x);
                open.starts_with("<autoFilter")
                    && extract_attr(open, "ref").as_deref() == Some(af.as_str())
            });
            if !has_raw_af {
                push_sheet(
                    &mut pieces,
                    worksheet_rank("autoFilter"),
                    format!("<autoFilter ref=\"{}\"/>", xml_escape(af)),
                );
            }
        }
        if !s.merges.is_empty() {
            let mut m = format!("<mergeCells count=\"{}\">", s.merges.len());
            for merge in &s.merges {
                m.push_str(&format!("<mergeCell ref=\"{}\"/>", xml_escape(merge)));
            }
            m.push_str("</mergeCells>");
            push_sheet(&mut pieces, worksheet_rank("mergeCells"), m);
        }
        if !s.cond_rules.is_empty() {
            for (ri, rule) in s.cond_rules.iter().enumerate() {
                let dxf_id = sheet_cf_dxf_ids[i][ri];
                let priority = ri + 1;
                let cf_xml = if rule.operator == "containsText" {
                    let esc_v = xml_escape(&rule.value);
                    format!(
                        "<conditionalFormatting sqref=\"{}\"><cfRule type=\"containsText\" dxfId=\"{dxf_id}\" priority=\"{priority}\" operator=\"containsText\" text=\"{esc_v}\"><formula>NOT(ISERROR(SEARCH(\"{esc_v}\",A1)))</formula></cfRule></conditionalFormatting>",
                        xml_escape(&rule.sqref)
                    )
                } else {
                    format!(
                        "<conditionalFormatting sqref=\"{}\"><cfRule type=\"cellIs\" dxfId=\"{dxf_id}\" priority=\"{priority}\" operator=\"{}\"><formula>{}</formula></cfRule></conditionalFormatting>",
                        xml_escape(&rule.sqref),
                        xml_escape(&rule.operator),
                        xml_escape(&rule.value)
                    )
                };
                push_sheet(&mut pieces, worksheet_rank("conditionalFormatting"), cf_xml);
            }
        }
        if let Some(raw) = &s.data_validations_xml {
            push_sheet(&mut pieces, worksheet_rank("dataValidations"), raw.clone());
        }
        if let Some(raw) = &s.hyperlinks_xml {
            push_sheet(&mut pieces, worksheet_rank("hyperlinks"), raw.clone());
        }
        for raw in &s.extra_sheet_xml {
            let local = tag_local_of_element(raw);
            if local == "autoFilter" {
                let open = raw.trim_start().split('>').next().unwrap_or(raw);
                let matches_af = s
                    .auto_filter
                    .as_deref()
                    .zip(extract_attr(open, "ref"))
                    .is_some_and(|(af, r)| af == r);
                if !matches_af {
                    continue;
                }
            }
            let rank = worksheet_rank(&local);
            push_sheet(&mut pieces, rank, raw.clone());
        }

        // Sheet relationships and associated parts.
        let mut used_sheet_rids: BTreeSet<String> = s
            .extra_sheet_rels
            .iter()
            .filter_map(|r| extract_attr(r, "Id"))
            .collect();
        let mut sheet_rel_counter = 0usize;
        let mut s_rels_entries: Vec<String> = Vec::new();
        if !s.comments.is_empty() {
            let mut authors: Vec<String> = Vec::new();
            for cm in &s.comments {
                if !authors.contains(&cm.author) {
                    authors.push(cm.author.clone());
                }
            }
            let mut c_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>",
            );
            for a in &authors {
                c_xml.push_str(&format!("<author>{}</author>", xml_escape(a)));
            }
            c_xml.push_str("</authors><commentList>");
            for cm in &s.comments {
                let aid = authors.iter().position(|a| a == &cm.author).unwrap_or(0);
                c_xml.push_str(&format!(
                    "<comment ref=\"{}\" authorId=\"{aid}\"><text><r><t xml:space=\"preserve\">{}</t></r></text></comment>",
                    xml_escape(&cm.cell),
                    xml_escape(&cm.text)
                ));
            }
            c_xml.push_str("</commentList></comments>");
            parts.insert(format!("xl/comments{}.xml", i + 1), c_xml.into_bytes());
            let comments_rid = alloc_rel_id(&mut used_sheet_rids, &mut sheet_rel_counter);
            s_rels_entries.push(format!(
                "<Relationship Id=\"{comments_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"../comments{}.xml\"/>",
                i + 1
            ));
            let vml_xml = build_comments_vml(&s.comments);
            parts.insert(format!("xl/drawings/vmlDrawing{}.vml", i + 1), vml_xml.into_bytes());
            let vml_rid = alloc_rel_id(&mut used_sheet_rids, &mut sheet_rel_counter);
            s_rels_entries.push(format!(
                "<Relationship Id=\"{vml_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing\" Target=\"../drawings/vmlDrawing{}.vml\"/>",
                i + 1
            ));
            push_sheet(
                &mut pieces,
                worksheet_rank("legacyDrawing"),
                format!("<legacyDrawing r:id=\"{vml_rid}\"/>"),
            );
        }

        if !s.charts.is_empty() {
            let drawing_rid = alloc_rel_id(&mut used_sheet_rids, &mut sheet_rel_counter);
            s_rels_entries.push(format!(
                "<Relationship Id=\"{drawing_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{}.xml\"/>",
                i + 1
            ));
            push_sheet(
                &mut pieces,
                worksheet_rank("drawing"),
                format!("<drawing r:id=\"{drawing_rid}\"/>"),
            );

            let mut d_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
            );
            let mut d_rels = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            );
            for (ci, ch) in s.charts.iter().enumerate() {
                write_chart_idx += 1;
                let rid = format!("rIdChart{}", ci + 1);
                d_rels.push_str(&format!(
                    "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{write_chart_idx}.xml\"/>"
                ));
                let series: &[ChartSeriesSpec] = s
                    .chart_series
                    .get(&ci)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let cx = (ch.width * 9525.0).round() as u64;
                let cy = (ch.height * 9525.0).round() as u64;
                let graphic = format!(
                    "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"Chart {write_chart_idx}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></xdr:xfrm>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"{rid}\"/></a:graphicData></a:graphic></xdr:graphicFrame>",
                    ci + 2
                );
                let anchor_kind = s
                    .chart_anchors
                    .get(&ci)
                    .copied()
                    .unwrap_or(ChartAnchor::TwoCell);
                match anchor_kind {
                    ChartAnchor::OneCell => {
                        let fc = (ch.pos_x / 74.0).floor().max(0.0) as u32;
                        let fr = (ch.pos_y / 20.0).floor().max(0.0) as u32;
                        let fco = ((ch.pos_x - fc as f32 * 74.0) * 9525.0).round() as u64;
                        let fro = ((ch.pos_y - fr as f32 * 20.0) * 9525.0).round() as u64;
                        d_xml.push_str(&format!(
                            "<xdr:oneCellAnchor><xdr:from><xdr:col>{fc}</xdr:col><xdr:colOff>{fco}</xdr:colOff><xdr:row>{fr}</xdr:row><xdr:rowOff>{fro}</xdr:rowOff></xdr:from>\
<xdr:ext cx=\"{cx}\" cy=\"{cy}\"/>{graphic}<xdr:clientData/></xdr:oneCellAnchor>"
                        ));
                    }
                    ChartAnchor::Absolute => {
                        let x = (ch.pos_x.max(0.0) * 9525.0).round() as u64;
                        let y = (ch.pos_y.max(0.0) * 9525.0).round() as u64;
                        d_xml.push_str(&format!(
                            "<xdr:absoluteAnchor><xdr:pos x=\"{x}\" y=\"{y}\"/><xdr:ext cx=\"{cx}\" cy=\"{cy}\"/>{graphic}<xdr:clientData/></xdr:absoluteAnchor>"
                        ));
                    }
                    ChartAnchor::TwoCell => {
                        let from_col = ((ch.pos_x / 74.0).floor() as u32).min(100);
                        let from_row = ((ch.pos_y / 20.0).floor() as u32).min(1000);
                        let from_col_off =
                            ((ch.pos_x - from_col as f32 * 74.0).max(0.0) * 9525.0).round() as u64;
                        let from_row_off =
                            ((ch.pos_y - from_row as f32 * 20.0).max(0.0) * 9525.0).round() as u64;
                        let to_x = ch.pos_x.max(0.0) + ch.width.max(1.0);
                        let to_y = ch.pos_y.max(0.0) + ch.height.max(1.0);
                        let to_col = ((to_x / 74.0).floor() as u32).min(1000);
                        let to_row = ((to_y / 20.0).floor() as u32).min(100000);
                        let to_col_off =
                            ((to_x - to_col as f32 * 74.0).max(0.0) * 9525.0).round() as u64;
                        let to_row_off =
                            ((to_y - to_row as f32 * 20.0).max(0.0) * 9525.0).round() as u64;
                        d_xml.push_str(&format!(
                            "<xdr:twoCellAnchor><xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>{from_col_off}</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>{from_row_off}</xdr:rowOff></xdr:from>\
<xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>{to_col_off}</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>{to_row_off}</xdr:rowOff></xdr:to>\
{graphic}<xdr:clientData/></xdr:twoCellAnchor>"
                        ));
                    }
                }
                parts.insert(
                    format!("xl/charts/chart{write_chart_idx}.xml"),
                    build_chart_xml(&s.name, ch, series).into_bytes(),
                );
            }
            d_xml.push_str("</xdr:wsDr>");
            d_rels.push_str("</Relationships>");
            parts.insert(format!("xl/drawings/drawing{}.xml", i + 1), d_xml.into_bytes());
            parts.insert(
                format!("xl/drawings/_rels/drawing{}.xml.rels", i + 1),
                d_rels.into_bytes(),
            );
        }

        // Preserve extra worksheet relationships (tables, hyperlinks, ...).
        for raw in &s.extra_sheet_rels {
            s_rels_entries.push(raw.clone());
        }
        if !s_rels_entries.is_empty() {
            let mut rels_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            );
            for rel in &s_rels_entries {
                rels_xml.push_str(rel);
            }
            rels_xml.push_str("</Relationships>");
            parts.insert(
                format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1),
                rels_xml.into_bytes(),
            );
        }

        if let Some(raw) = &s.table_parts_xml {
            push_sheet(&mut pieces, worksheet_rank("tableParts"), raw.clone());
        }

        pieces.sort_by_key(|(rank, seq, _)| (*rank, *seq));
        let mut s_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"",
        );
        for ns in &s.extra_sheet_xmlns {
            s_xml.push(' ');
            s_xml.push_str(ns);
        }
        s_xml.push('>');
        for (_, _, piece) in pieces {
            s_xml.push_str(&piece);
        }
        s_xml.push_str("</worksheet>");
        parts.insert(format!("xl/worksheets/sheet{}.xml", i + 1), s_xml.into_bytes());
    }

    write_zip_deflate(&parts)
}
