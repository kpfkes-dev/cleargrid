#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::xml_utils::{extract_attr, tag_local_of_element};

pub(super) fn worksheet_rank(name: &str) -> usize {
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

pub(super) fn workbook_rank(name: &str) -> usize {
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


pub(super) fn is_calc_chain_rel_raw(raw: &str) -> bool {
    extract_attr(raw, "Type").is_some_and(|t| t.ends_with("/calcChain"))
}

pub(super) fn is_calc_chain_path(path: &str) -> bool {
    path.eq_ignore_ascii_case("xl/calcchain.xml")
}


pub(super) fn extra_content_type_kept(
    raw: &str,
    kept_parts_lower: &BTreeSet<String>,
    emitted_overrides_lower: &BTreeSet<String>,
) -> bool {
    let name = tag_local_of_element(raw);
    if name == "Override" {
        if let Some(ct) = extract_attr(raw, "ContentType") {
            if ct.to_ascii_lowercase().contains("calcchain+xml") {
                return false;
            }
        }
        if let Some(pn) = extract_attr(raw, "PartName") {
            let pn_lower = pn.to_ascii_lowercase();
            let norm = pn_lower.trim_start_matches('/');
            if emitted_overrides_lower.contains(norm) {
                return false;
            }
            if pn_lower == "/xl/workbook.xml"
                || pn_lower == "/xl/styles.xml"
                || pn_lower == "/xl/sharedstrings.xml"
                || pn_lower == "/xl/calcchain.xml"
                || pn_lower.starts_with("/xl/worksheets/")
                || pn_lower.starts_with("/xl/comments")
            {
                return false;
            }
            let is_drawing_or_chart = pn_lower.starts_with("/xl/drawings/")
                || pn_lower
                    .strip_prefix("/xl/charts/chart")
                    .and_then(|s| s.strip_suffix(".xml"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if is_drawing_or_chart {
                return kept_parts_lower.contains(norm);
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

/// Ensures a preserved `<sheet .../>` tag is self-closing and carries `new_id`
/// only when its original `sheetId` is missing or collides with `used_ids`.
pub(super) fn sanitize_sheet_tag_id(raw_tag: &str, used_ids: &mut BTreeSet<u32>) -> String {
    let mut tag = raw_tag.trim().to_owned();
    if !tag.ends_with("/>") {
        if let Some(stripped) = tag.strip_suffix('>') {
            tag = format!("{stripped}/>");
        }
    }
    let orig_id = extract_attr(&tag, "sheetId").and_then(|s| s.parse::<u32>().ok());
    let chosen_id = match orig_id {
        Some(id) if id >= 1 && used_ids.insert(id) => return tag,
        _ => {
            let mut next = 1u32;
            while !used_ids.insert(next) {
                next = next.saturating_add(1);
            }
            next
        }
    };
    if let Some(attr_pos) = find_attr_span(&tag, "sheetId") {
        let mut out = String::with_capacity(tag.len() + 8);
        out.push_str(&tag[..attr_pos.0]);
        out.push_str(&format!("sheetId=\"{chosen_id}\""));
        out.push_str(&tag[attr_pos.1..]);
        out
    } else if let Some(stripped) = tag.strip_suffix("/>") {
        format!("{stripped} sheetId=\"{chosen_id}\"/>")
    } else {
        tag
    }
}

fn find_attr_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let needle = format!("{name}=");
    let mut from = 0usize;
    while let Some(rel) = tag[from..].find(&needle) {
        let start = from + rel;
        let prev_ok = start == 0 || tag.as_bytes()[start - 1].is_ascii_whitespace();
        if prev_ok {
            let after_eq = start + needle.len();
            let bytes = tag.as_bytes();
            let quote = *bytes.get(after_eq)?;
            if quote == b'"' || quote == b'\'' {
                let end_rel = tag[after_eq + 1..].find(quote as char)?;
                return Some((start, after_eq + 1 + end_rel + 1));
            }
        }
        from = start + needle.len();
    }
    None
}

/// Picks the smallest positive integer index `>= preferred` such that neither
/// `xl/drawings/drawing{n}.xml` nor its `.rels` collides with `used_paths_lower`.
pub(super) fn alloc_drawing_index(preferred: usize, used_paths_lower: &mut BTreeSet<String>) -> usize {
    let mut n = preferred.max(1);
    loop {
        let xml_key = format!("xl/drawings/drawing{n}.xml");
        let rels_key = format!("xl/drawings/_rels/drawing{n}.xml.rels");
        if !used_paths_lower.contains(&xml_key) && !used_paths_lower.contains(&rels_key) {
            used_paths_lower.insert(xml_key);
            used_paths_lower.insert(rels_key);
            return n;
        }
        n += 1;
    }
}

/// Picks the smallest positive integer index `>= start` such that
/// `xl/charts/chart{n}.xml` does not collide with `used_paths_lower`.
pub(super) fn alloc_chart_index(start: usize, used_paths_lower: &mut BTreeSet<String>) -> usize {
    let mut n = start.max(1);
    loop {
        let key = format!("xl/charts/chart{n}.xml");
        if !used_paths_lower.contains(&key) {
            used_paths_lower.insert(key);
            return n;
        }
        n += 1;
    }
}

