#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::ooxml::CellStyleSpec;
use crate::security::{xml_unescape, PackageError};

use super::xml_utils::{extract_attr, find_tag_end, top_level_elements};

pub(super) const BUILTIN_NUMFMTS: [Option<&str>; 50] = [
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
pub(super) fn numfmt_builtin_key(code: &str) -> String {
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


pub(super) fn parse_dxf_presets(styles_xml: &str) -> Vec<String> {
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

pub(super) const MAX_CELL_XFS: usize = 65_536;

pub(super) fn parse_cell_xfs(styles_xml: &str) -> Result<Vec<CellStyleSpec>, PackageError> {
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
        return Ok(out);
    };
    if let Some(open_end) = find_tag_end(styles_xml, xs) {
        let open_tag = &styles_xml[xs..=open_end];
        if let Some(count_s) = extract_attr(open_tag, "count") {
            if let Ok(declared) = count_s.parse::<usize>() {
                if declared > MAX_CELL_XFS {
                    return Err(PackageError::CorruptXml(format!(
                        "cellXfs count {declared} exceeds limit {MAX_CELL_XFS}"
                    )));
                }
            }
        }
    }
    let Some(xe) = styles_xml[xs..].find("</cellXfs>") else {
        return Ok(out);
    };
    let mut x_rest = &styles_xml[xs..xs + xe];
    while let Some(p) = x_rest.find("<xf ") {
        if out.len() >= MAX_CELL_XFS {
            return Err(PackageError::CorruptXml(format!(
                "cellXfs exceeds limit {MAX_CELL_XFS}"
            )));
        }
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
    Ok(out)
}

pub(super) fn border_key_to_ooxml(key: &str) -> String {
    crate::ooxml::border_key_to_ooxml(key)
}


#[derive(Default)]
pub(super) struct StylesSections {
    pub(super) dxfs_items: Vec<String>,
    pub(super) table_styles_raw: Option<String>,
    pub(super) cell_styles_raw: Option<String>,
    pub(super) cell_style_xfs_raw: Option<String>,
}

pub(super) fn extract_styles_sections(raw_xml: &str) -> StylesSections {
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

pub(super) fn sanitize_xf_open_tag(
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

pub(super) fn sanitize_cell_style_xfs(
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

pub(super) fn cell_styles_fit(raw: &str, xf_count: usize) -> bool {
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

