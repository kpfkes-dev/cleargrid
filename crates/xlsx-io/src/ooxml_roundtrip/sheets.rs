#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use engine_core::{
    col_index_to_label, parse_a1_ref, parse_error_code, CellCoord, CellError, CellRange1,
    CellValue, Col1, DateSystem, Row1, TableDef, MAX_COLS,
};

use crate::ooxml::{
    CellEntry, CellStyleSpec, ChartAnchor, ChartSeriesSpec, SheetChartSpec, SheetComment,
    SheetCondRule, SheetModel,
};
use crate::security::{validate_xml_safety, xml_escape, xml_unescape, PackageError};

use super::xml_utils::{
    extract_all_text, extract_attr, extract_element, find_close_tag, find_tag_end,
    strip_xml_comments, tag_local_of_element, top_level_elements, unwrap_xml_text,
    SharedStringEntry,
};

pub(super) fn parse_shared_strings_rich(xml: &str) -> Result<Vec<SharedStringEntry>, PackageError> {
    validate_xml_safety(xml)?;
    let xml = strip_xml_comments(xml);
    let mut out = Vec::new();
    let mut rest = xml.as_ref();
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

pub(super) fn extract_raw_formula(body: &str) -> Option<String> {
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

pub(super) fn formula_text_from_raw(raw: &str) -> Option<String> {
    let gt = find_tag_end(raw, 0)?;
    if raw[..=gt].trim_end().ends_with("/>") {
        return None;
    }
    let body = &raw[gt + 1..];
    let end = find_close_tag(body, "</f>")?;
    Some(unwrap_xml_text(&body[..end]))
}

pub(super) fn formula_has_attrs(raw: &str) -> bool {
    let Some(gt) = raw.find('>') else {
        return false;
    };
    let open = raw[..gt].trim_end_matches('/').trim();
    open != "<f"
}

pub(super) fn shared_col_to_num(letters: &str) -> Option<i64> {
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
pub(super) fn shift_shared_formula_refs(formula: &str, drow: i64, dcol: i64) -> String {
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

pub(super) fn parse_comments_xml(xml: &str, sheet: &mut SheetModel) {
    if validate_xml_safety(xml).is_err() {
        return;
    }
    let xml = strip_xml_comments(xml);
    let xml = xml.as_ref();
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

pub(super) fn parse_range_ref(s: &str) -> Option<CellRange1> {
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

pub(super) fn parse_chart_series(xml: &str) -> Vec<ChartSeriesSpec> {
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

pub(super) fn parse_chart_xml(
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
    let chart_type = if xml.contains("<c:doughnutChart>") {
        6
    } else if xml.contains("<c:areaChart>") {
        5
    } else if xml.contains("<c:scatterChart>") {
        7
    } else if xml.contains("<c:lineChart>") {
        1
    } else if xml.contains("<c:pieChart>") {
        2
    } else if xml.contains("<c:barChart>") {
        if xml.contains("<c:barDir val=\"bar\"") {
            4
        } else if xml.contains("<c:grouping val=\"stacked\"") || xml.contains("<c:grouping val=\"percentStacked\"") {
            3
        } else {
            0
        }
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

pub(super) fn parse_drawing_anchors(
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


pub(super) fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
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
pub(super) fn parse_iso8601_date_to_serial(raw: &str, date_system: DateSystem) -> Option<f64> {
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

pub(super) fn extract_active_filter_range(xml: &str) -> Option<CellRange1> {
    let af_start = xml.find("<autoFilter")?;
    let rest = &xml[af_start..];
    let af_end = rest.find("</autoFilter>")?;
    let af_slice = &rest[..af_end];
    if !af_slice.contains("<filterColumn") {
        return None;
    }
    let tag_end = find_tag_end(af_slice, 0)?;
    let af_tag = &af_slice[..=tag_end];
    extract_attr(af_tag, "ref").and_then(|s| parse_range_ref(&xml_unescape(&s)))
}

pub(super) fn parse_table_xml(xml: &str, sheet_idx: usize) -> Option<(TableDef, Option<CellRange1>)> {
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

    let active_filter_range = extract_active_filter_range(xml);
    Some((
        TableDef {
            name,
            sheet: sheet_idx,
            range,
            columns,
            header_row_count,
            totals_row_count,
        },
        active_filter_range,
    ))
}

pub(super) fn parse_sheet_xml(
    xml: &str,
    shared_strings: &[SharedStringEntry],
    dxf_presets: &[String],
    cell_xfs: &[CellStyleSpec],
    date_system: DateSystem,
    preserve_drawing: bool,
    sheet: &mut SheetModel,
) -> Result<(), PackageError> {
    let xml = strip_xml_comments(xml);
    let xml = xml.as_ref();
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

    const MAX_TOTAL_COL_RANGE_EXPAND: usize = 65_536;
    let mut col_ops_total = 0usize;
    let mut hidden_col_set: BTreeSet<u32> = sheet.hidden_cols.iter().copied().collect();
    let mut col_rest = xml;
    while let Some(pos) = col_rest.find("<col ") {
        let end = match col_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &col_rest[pos..pos + end + 2];
        if let (Some(min_s), Some(max_s)) = (extract_attr(tag, "min"), extract_attr(tag, "max")) {
            if let (Ok(min_c), Ok(max_c)) = (min_s.parse::<u32>(), max_s.parse::<u32>()) {
                if min_c == 0 || min_c > max_c || max_c > MAX_COLS {
                    return Err(PackageError::CorruptXml(format!(
                        "invalid <col> range min={min_c} max={max_c} (expected 1..={MAX_COLS})"
                    )));
                }
                let span = (max_c - min_c + 1) as usize;
                col_ops_total = col_ops_total.saturating_add(span);
                if col_ops_total > MAX_TOTAL_COL_RANGE_EXPAND {
                    return Err(PackageError::ZipBomb(format!(
                        "<col> range expansion exceeds limit ({MAX_TOTAL_COL_RANGE_EXPAND})"
                    )));
                }
                let is_hidden = extract_attr(tag, "hidden").as_deref() == Some("1");
                let width_opt = extract_attr(tag, "width").and_then(|s| s.parse::<f64>().ok());
                for c in min_c..=max_c {
                    if is_hidden {
                        hidden_col_set.insert(c);
                    }
                    if let Some(w) = width_opt {
                        sheet.col_widths.insert(c, w);
                    }
                }
            } else {
                return Err(PackageError::CorruptXml(format!(
                    "non-numeric <col> range min={min_s} max={max_s}"
                )));
            }
        }
        col_rest = &col_rest[pos + end + 2..];
    }
    sheet.hidden_cols = hidden_col_set.into_iter().collect();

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
            "drawing" => {
                if preserve_drawing {
                    sheet.extra_sheet_xml.push(raw);
                }
            }
            "sheetData" | "sheetViews" | "cols" | "mergeCells"
            | "conditionalFormatting" | "legacyDrawing" => {}
            _ => sheet.extra_sheet_xml.push(raw),
        }
    }

    // Locate <sheetData>...</sheetData> (fall back to full xml only when absent).
    let sheet_data_slice: Option<&str> = {
        let mut search = 0usize;
        let mut found: Option<Option<&str>> = None;
        while let Some(off) = xml[search..].find("<sheetData") {
            let start = search + off;
            let after = &xml[start + 10..];
            let first = after.chars().next().unwrap_or(' ');
            if first != '>' && first != '/' && !first.is_ascii_whitespace() {
                search = start + 10;
                continue;
            }
            let Some(tag_end) = find_tag_end(xml, start) else {
                break;
            };
            if xml[start..=tag_end].trim_end().ends_with("/>") {
                found = Some(None);
            } else if let Some(close) = find_close_tag(&xml[tag_end + 1..], "</sheetData>") {
                found = Some(Some(&xml[tag_end + 1..tag_end + 1 + close]));
            } else {
                found = Some(Some(&xml[tag_end + 1..]));
            }
            break;
        }
        match found {
            Some(inner) => inner,
            None => Some(xml),
        }
    };

    let mut shared_masters: BTreeMap<usize, (CellCoord, String)> = BTreeMap::new();
    if let Some(mut row_rest) = sheet_data_slice {
        let mut next_row = 1u32;
        while let Some(r_pos) = find_open_tag(row_rest, "row") {
            let r_open_end = find_tag_end(row_rest, r_pos)
                .ok_or_else(|| PackageError::CorruptXml("unclosed <row>".to_owned()))?;
            let r_tag = &row_rest[r_pos..=r_open_end];
            let cur_row = extract_attr(r_tag, "r")
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|&r| r >= 1)
                .unwrap_or(next_row);
            next_row = cur_row.saturating_add(1);

            if extract_attr(r_tag, "hidden").as_deref() == Some("1") {
                sheet.hidden_rows.push(cur_row);
            }
            if let Some(ht_s) = extract_attr(r_tag, "ht") {
                if let Ok(ht) = ht_s.parse::<f64>() {
                    if ht > 0.0 {
                        sheet.row_heights.insert(cur_row, ht);
                    }
                }
            }

            if r_tag.trim_end().ends_with("/>") {
                row_rest = &row_rest[r_open_end + 1..];
                continue;
            }
            let r_body_start = r_open_end + 1;
            let r_close = find_close_tag(&row_rest[r_body_start..], "</row>")
                .ok_or_else(|| PackageError::CorruptXml("missing </row>".to_owned()))?;
            let mut c_rest = &row_rest[r_body_start..r_body_start + r_close];
            let mut next_col = 1u32;
            let mut seen_in_row: BTreeSet<CellCoord> = BTreeSet::new();

            while let Some(pos) = find_open_tag(c_rest, "c") {
                let open_end = find_tag_end(c_rest, pos)
                    .ok_or_else(|| PackageError::CorruptXml("unclosed <c>".to_owned()))?;
                let tag = &c_rest[pos..=open_end];
                let coord_opt = match extract_attr(tag, "r") {
                    Some(r_ref) if !r_ref.trim().is_empty() => match parse_a1_ref(&r_ref) {
                        Ok(a1) => {
                            next_col = a1.coord.col.get().saturating_add(1);
                            Some(a1.coord)
                        }
                        Err(_) => {
                            next_col = next_col.saturating_add(1);
                            None
                        }
                    },
                    _ => {
                        let c = next_col;
                        next_col = next_col.saturating_add(1);
                        CellCoord::new(cur_row, c).ok()
                    }
                };
                if let Some(coord) = coord_opt {
                    if !seen_in_row.insert(coord) {
                        return Err(PackageError::CorruptXml(format!(
                            "duplicate cell ref {} in row {}",
                            coord.format_a1(),
                            cur_row
                        )));
                    }
                }

                if tag.trim_end().ends_with("/>") {
                    if let Some(coord) = coord_opt {
                        if let Some(s_attr) =
                            extract_attr(tag, "s").and_then(|s| s.parse::<usize>().ok())
                        {
                            if s_attr > 0 {
                                if let Some(spec) = cell_xfs.get(s_attr) {
                                    if !spec.is_default() {
                                        sheet.cell_styles.insert(coord, spec.clone());
                                    }
                                }
                            }
                        }
                        if let Some(cm) = extract_attr(tag, "cm") {
                            sheet.cell_cm.insert(coord, cm);
                        }
                    }
                    c_rest = &c_rest[open_end + 1..];
                    continue;
                }

                let body_start = open_end + 1;
                let close = find_close_tag(&c_rest[body_start..], "</c>")
                    .ok_or_else(|| PackageError::CorruptXml("missing </c>".to_owned()))?;
                let body = &c_rest[body_start..body_start + close];

                if let Some(coord) = coord_opt {
                    if let Some(s_attr) =
                        extract_attr(tag, "s").and_then(|s| s.parse::<usize>().ok())
                    {
                        if s_attr > 0 {
                            if let Some(spec) = cell_xfs.get(s_attr) {
                                if !spec.is_default() {
                                    sheet.cell_styles.insert(coord, spec.clone());
                                }
                            }
                        }
                    }
                    if let Some(cm) = extract_attr(tag, "cm") {
                        sheet.cell_cm.insert(coord, cm);
                    }
                    let raw_f = extract_raw_formula(body);
                    let mut formula: Option<String> = None;
                    let mut shared_child_formula: Option<String> = None;
                    if let Some(raw) = &raw_f {
                        if formula_has_attrs(raw) {
                            sheet.formula_xml.insert(coord, raw.clone());
                        }
                        let is_shared = extract_attr(raw, "t").as_deref() == Some("shared");
                        let txt = formula_text_from_raw(raw);
                        if is_shared {
                            if let Some(si) =
                                extract_attr(raw, "si").and_then(|s| s.parse::<usize>().ok())
                            {
                                if let Some(text) = txt {
                                    if !text.is_empty() {
                                        shared_masters.insert(si, (coord, text.clone()));
                                        formula = Some(text);
                                    } else if let Some((mcoord, mtext)) = shared_masters.get(&si) {
                                        let drow =
                                            i64::from(coord.row.get()) - i64::from(mcoord.row.get());
                                        let dcol =
                                            i64::from(coord.col.get()) - i64::from(mcoord.col.get());
                                        shared_child_formula =
                                            Some(shift_shared_formula_refs(mtext, drow, dcol));
                                    }
                                } else if let Some((mcoord, mtext)) = shared_masters.get(&si) {
                                    let drow =
                                        i64::from(coord.row.get()) - i64::from(mcoord.row.get());
                                    let dcol =
                                        i64::from(coord.col.get()) - i64::from(mcoord.col.get());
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
                        sheet.shared_formulas.insert(coord, text);
                    }
                    let t_attr = extract_attr(tag, "t");
                    let val = match t_attr.as_deref() {
                        Some("b") => {
                            let v = extract_element(body, "v")
                                .map(|s| unwrap_xml_text(&s))
                                .unwrap_or_default();
                            let vt = v.trim();
                            CellValue::Bool(vt == "1" || vt.eq_ignore_ascii_case("true"))
                        }
                        Some("e") => {
                            let v = extract_element(body, "v")
                                .map(|s| unwrap_xml_text(&s))
                                .unwrap_or_default();
                            parse_error_code(v.trim())
                                .map(CellValue::Error)
                                .unwrap_or(CellValue::Error(CellError::Value))
                        }
                        Some("s") => {
                            let idx = extract_element(body, "v")
                                .and_then(|v| unwrap_xml_text(&v).trim().parse::<usize>().ok());
                            match idx.and_then(|i| shared_strings.get(i)) {
                                Some(entry) => {
                                    if entry.rich {
                                        sheet.rich_strings.insert(coord, entry.raw.clone());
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
                                .map(|s| unwrap_xml_text(&s))
                                .unwrap_or_default();
                            CellValue::Text(v)
                        }
                        Some("d") => {
                            let v = extract_element(body, "v")
                                .map(|s| unwrap_xml_text(&s))
                                .unwrap_or_default();
                            parse_iso8601_date_to_serial(&v, date_system)
                                .map(CellValue::number)
                                .unwrap_or(CellValue::Empty)
                        }
                        _ => match extract_element(body, "v") {
                            Some(v) => unwrap_xml_text(&v)
                                .trim()
                                .parse::<f64>()
                                .map(CellValue::number)
                                .unwrap_or(CellValue::Empty),
                            None => CellValue::Empty,
                        },
                    };
                    sheet.cells.insert(
                        coord,
                        CellEntry {
                            value: val,
                            formula,
                        },
                    );
                }
                c_rest = &c_rest[body_start + close + 4..];
            }

            row_rest = &row_rest[r_body_start + r_close + 6..];
        }
    }

    Ok(())
}

fn find_open_tag(s: &str, name: &str) -> Option<usize> {
    let needle = format!("<{name}");
    let mut search = 0usize;
    while let Some(off) = s[search..].find(&needle) {
        let start = search + off;
        let after = &s[start + needle.len()..];
        let first = after.chars().next().unwrap_or(' ');
        if first == '>' || first == '/' || first.is_ascii_whitespace() {
            return Some(start);
        }
        search = start + needle.len();
    }
    None
}


pub(super) fn build_comments_vml(comments: &[SheetComment]) -> String {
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

pub(super) fn build_chart_xml(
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
        3 => format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"stacked\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        4 => format!(
            "<c:barChart><c:barDir val=\"bar\"/><c:grouping val=\"clustered\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        5 => format!(
            "<c:areaChart><c:grouping val=\"standard\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:areaChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        6 => format!(
            "<c:doughnutChart><c:varyColors val=\"1\"/>{ser_xml}<c:holeSize val=\"50\"/></c:doughnutChart>"
        ),
        7 => format!(
            "<c:scatterChart><c:scatterStyle val=\"lineMarker\"/>{ser_xml}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:scatterChart>\
<c:valAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:valAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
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


pub(super) fn format_cell_xml_raw(coord_ref: &str, value: &CellValue, raw_f: &str) -> String {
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

