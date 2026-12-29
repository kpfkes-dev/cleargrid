#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use crate::security::xml_unescape;

#[derive(Debug, Clone)]
pub(super) struct Rel {
    pub(super) id: String,
    pub(super) rel_type: String,
    pub(super) target: String,
    pub(super) raw: String,
}

pub(super) struct SharedStringEntry {
    pub(super) text: String,
    pub(super) raw: String,
    pub(super) rich: bool,
}

pub(super) fn find_tag_end(s: &str, start: usize) -> Option<usize> {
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

pub(super) fn extract_attr(tag: &str, name: &str) -> Option<String> {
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

pub(super) fn local_of(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub(super) fn tag_name_of_element(raw: &str) -> String {
    let trimmed = raw.trim_start_matches('<').trim_start_matches('/');
    let name: String = trimmed
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
        .collect();
    name
}

pub(super) const SML_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

pub(super) fn strip_utf8_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

pub(super) fn utf8_xml(bytes: &[u8]) -> Result<&str, std::str::Utf8Error> {
    std::str::from_utf8(bytes).map(strip_utf8_bom)
}

/// If a SpreadsheetML part declares a namespace prefix (such as `x:`) for the
/// main SpreadsheetML namespace on its root element, strips that element prefix
/// and turns `xmlns:<prefix>` into the default `xmlns` so downstream parsers
/// handle prefixed and unprefixed files identically. Unprefixed documents take
/// the zero-allocation fast path.
pub(super) fn strip_sml_prefix(xml: &str) -> std::borrow::Cow<'_, str> {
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

pub(super) fn read_sml_xml(bytes: &[u8]) -> Result<std::borrow::Cow<'_, str>, std::str::Utf8Error> {
    utf8_xml(bytes).map(strip_sml_prefix)
}

/// Collects prefixed namespace declarations from the document root element.
/// The default namespace and `xmlns:r` are skipped because the writer emits
/// them on its own root element.
pub(super) fn root_xmlns_attrs(xml: &str) -> Vec<String> {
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

pub(super) fn tag_local_of_element(raw: &str) -> String {
    local_of(&tag_name_of_element(raw)).to_owned()
}

/// Returns `(local_name, raw_xml)` for each direct child of the XML root element.
pub(super) fn top_level_elements(xml: &str) -> Vec<(String, String)> {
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

pub(super) fn parse_relationships(xml: &str) -> Vec<Rel> {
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

pub(super) fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

pub(super) fn part_rels_path(part_path: &str) -> String {
    match part_path.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part_path}.rels"),
    }
}

pub(super) fn normalize_part_path(path: &str) -> String {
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

pub(super) fn resolve_target(base_dir: &str, target: &str) -> String {
    let t = target.replace('\\', "/");
    if let Some(abs) = t.strip_prefix('/') {
        normalize_part_path(abs)
    } else if base_dir.is_empty() {
        normalize_part_path(&t)
    } else {
        normalize_part_path(&format!("{base_dir}/{t}"))
    }
}

/// Removes XML comments (`<!-- ... -->`) outside `<![CDATA[...]]>` spans.
/// Zero-allocation fast path when no comment marker is present.
pub(super) fn strip_xml_comments(xml: &str) -> std::borrow::Cow<'_, str> {
    if !xml.contains("<!--") {
        return std::borrow::Cow::Borrowed(xml);
    }
    let bytes = xml.as_bytes();
    let mut out = String::with_capacity(xml.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(rel) = xml[i..].find('<') else {
            out.push_str(&xml[i..]);
            break;
        };
        let lt = i + rel;
        out.push_str(&xml[i..lt]);
        if xml[lt..].starts_with("<!--") {
            match xml[lt + 4..].find("-->") {
                Some(e) => i = lt + 4 + e + 3,
                None => break,
            }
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
        out.push('<');
        i = lt + 1;
    }
    std::borrow::Cow::Owned(out)
}

/// Finds the byte offset of `close` in `s`, skipping `<![CDATA[...]]>` spans.
pub(super) fn find_close_tag(s: &str, close: &str) -> Option<usize> {
    let mut i = 0usize;
    while i < s.len() {
        let rel = s[i..].find('<')?;
        let lt = i + rel;
        if s[lt..].starts_with("<![CDATA[") {
            let end = s[lt + 9..].find("]]>")?;
            i = lt + 9 + end + 3;
            continue;
        }
        if s[lt..].starts_with(close) {
            return Some(lt);
        }
        i = lt + 1;
    }
    None
}

/// Decodes XML element text content, unwrapping `<![CDATA[...]]>` segments verbatim
/// and XML-unescaping text outside CDATA.
pub(super) fn unwrap_xml_text(raw: &str) -> String {
    if !raw.contains("<![CDATA[") {
        return xml_unescape(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("<![CDATA[") {
        out.push_str(&xml_unescape(&rest[..start]));
        let after = &rest[start + 9..];
        if let Some(end) = after.find("]]>") {
            out.push_str(&after[..end]);
            rest = &after[end + 3..];
        } else {
            out.push_str(after);
            return out;
        }
    }
    out.push_str(&xml_unescape(rest));
    out
}

pub(super) fn extract_element(xml: &str, tag: &str) -> Option<String> {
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
        if xml[start..=tag_end].trim_end().ends_with("/>") {
            return None;
        }
        let body_start = tag_end + 1;
        let close = format!("</{tag}>");
        let end = find_close_tag(&xml[body_start..], &close)?;
        return Some(xml[body_start..body_start + end].to_owned());
    }
    None
}

pub(super) fn extract_all_text(body: &str) -> String {
    let mut combined = String::new();
    let mut i = 0usize;
    while i < body.len() {
        let Some(rel) = body[i..].find('<') else {
            break;
        };
        let lt = i + rel;
        if body[lt..].starts_with("<![CDATA[") {
            if let Some(end) = body[lt + 9..].find("]]>") {
                i = lt + 9 + end + 3;
                continue;
            }
            break;
        }
        if body[lt..].starts_with("<!--") {
            if let Some(end) = body[lt + 4..].find("-->") {
                i = lt + 4 + end + 3;
                continue;
            }
            break;
        }
        if !body[lt..].starts_with("<t") {
            i = lt + 1;
            continue;
        }
        let after_t = &body[lt + 2..];
        let first = after_t.chars().next().unwrap_or(' ');
        if first != '>' && first != '/' && !first.is_ascii_whitespace() {
            i = lt + 2;
            continue;
        }
        let Some(tag_end) = find_tag_end(body, lt) else {
            break;
        };
        if body[lt..=tag_end].trim_end().ends_with("/>") {
            i = tag_end + 1;
            continue;
        }
        let t_body = &body[tag_end + 1..];
        if let Some(t_end) = find_close_tag(t_body, "</t>") {
            combined.push_str(&unwrap_xml_text(&t_body[..t_end]));
            i = tag_end + 1 + t_end + 4;
            continue;
        }
        break;
    }
    combined
}


pub(super) fn find_top_level_attr(xml: &str, element: &str, attr: &str) -> Option<String> {
    for (name, raw) in top_level_elements(xml) {
        if name == element {
            return extract_attr(&raw, attr);
        }
    }
    None
}


pub(super) fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}


pub(super) fn alloc_rel_id(used: &mut BTreeSet<String>, counter: &mut usize) -> String {
    loop {
        let id = format!("rId{}", *counter);
        *counter += 1;
        if used.insert(id.clone()) {
            return id;
        }
    }
}

