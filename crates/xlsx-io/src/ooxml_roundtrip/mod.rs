#![forbid(unsafe_code)]

//! Relationship-driven OOXML package read/write with lossless preservation of
//! worksheet structures and multi-series chart definitions.

mod passthrough;
mod sheets;
mod styles;
mod xml_utils;

use std::collections::{BTreeMap, BTreeSet};

use engine_core::{col_index_to_label, CellCoord, CellValue, DateSystem, NamedRange};

use crate::ooxml::{
    CellEntry, CellStyleSpec, ChartAnchor, ChartSeriesSpec, PackageKind, SheetModel,
    WorkbookPackage, CT_XLSX, CT_XLTX,
};
use crate::security::{validate_xml_safety, xml_escape, xml_unescape, PackageError, ZipLimits};
use crate::zip_store::{read_zip_store, write_zip_deflate};

pub(crate) use styles::builtin_numfmt_id;

use passthrough::{
    alloc_chart_index, alloc_drawing_index, extra_content_type_kept, is_calc_chain_path,
    is_calc_chain_rel_raw, sanitize_sheet_tag_id, workbook_rank, worksheet_rank,
};
use sheets::{
    build_chart_xml, build_comments_vml, extract_active_filter_range, format_cell_xml_raw,
    parse_chart_xml, parse_comments_xml, parse_drawing_anchors, parse_shared_strings_rich,
    parse_sheet_xml, parse_table_xml,
};
use styles::{
    border_key_to_ooxml, cell_styles_fit, extract_styles_sections, parse_cell_xfs,
    parse_dxf_presets, sanitize_cell_style_xfs,
};
use xml_utils::{
    alloc_rel_id, extract_attr, find_tag_end, find_top_level_attr, fmt_num, parent_dir,
    parse_relationships, part_rels_path, read_sml_xml, resolve_target, root_xmlns_attrs,
    tag_local_of_element, top_level_elements, utf8_xml, SharedStringEntry,
};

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
        Some(raw) => {
            let sx = read_sml_xml(&raw)
                .map_err(|_| PackageError::CorruptXml("invalid utf8 styles.xml".to_owned()))?;
            let dxfs = parse_dxf_presets(&sx);
            let xfs = parse_cell_xfs(&sx)?;
            raw_styles_xml = Some(sx.as_ref().to_owned());
            (dxfs, xfs)
        }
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

    let mut tab_idx = 0usize;
    let mut sheet_idx = 0usize;
    let mut rest = wb_xml;
    while let Some(pos) = rest.find("<sheet ") {
        let Some(tag_end) = find_tag_end(rest, pos) else {
            return Err(PackageError::CorruptXml("unclosed <sheet>".to_owned()));
        };
        let tag = &rest[pos..=tag_end];
        let current_tab = tab_idx;
        tab_idx += 1;

        let rid = extract_attr(tag, "r:id");
        let wb_rel = rid
            .as_deref()
            .and_then(|id| wb_rels.iter().find(|r| r.id == id));
        let resolved_rel_path = wb_rel.map(|r| resolve_target(&wb_dir, &r.target));
        let is_chartsheet = wb_rel.is_some_and(|r| r.rel_type.ends_with("/chartsheet"))
            || resolved_rel_path
                .as_deref()
                .is_some_and(|p| p.starts_with(&format!("{wb_dir}/chartsheets/")));
        if is_chartsheet {
            // Preserve chartsheet <sheet> entry, its workbook rel, chartsheet XML,
            // _rels, drawings, and charts byte-for-byte in passthrough_parts.
            pkg.passthrough_sheet_tags.push((current_tab, tag.to_owned()));
            rest = &rest[tag_end + 1..];
            continue;
        }

        let name = extract_attr(tag, "name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_else(|| format!("Sheet{}", sheet_idx + 1));
        let vis = extract_attr(tag, "state").unwrap_or_else(|| "visible".to_owned());
        sheet_idx += 1;

        let canonical_sheet_path = format!("{wb_dir}/worksheets/sheet{sheet_idx}.xml");
        let sheet_path = resolved_rel_path.unwrap_or_else(|| canonical_sheet_path.clone());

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
        let mut consumed_drawing_rid: Option<String> = None;
        if let Some(rel) = drawing_rel {
            let drawing_path = resolve_target(&sheet_dir, &rel.target);
            let d_rels_path = part_rels_path(&drawing_path);
            let mut parsed_charts = Vec::new();
            let mut consumed_chart_paths = Vec::new();
            if let Some(d_bytes) = parts.get(&drawing_path) {
                if let Ok(d_xml) = utf8_xml(d_bytes) {
                    let _ = validate_xml_safety(d_xml);
                    let d_rels = parts
                        .get(&d_rels_path)
                        .and_then(|b| utf8_xml(b).ok().map(str::to_owned))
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
                        let Some(chart_bytes) = parts.get(&chart_path) else {
                            continue;
                        };
                        let Ok(chart_xml) = utf8_xml(chart_bytes) else {
                            continue;
                        };
                        if let Some((spec, series)) =
                            parse_chart_xml(chart_xml, pos_x, pos_y, width, height, anchor)
                        {
                            consumed_chart_paths.push(chart_path);
                            parsed_charts.push((spec, series, anchor));
                        }
                    }
                }
            }
            if !parsed_charts.is_empty() {
                parts.remove(&drawing_path);
                parts.remove(&d_rels_path);
                for cp in consumed_chart_paths {
                    parts.remove(&cp);
                }
                for (spec, series, anchor) in parsed_charts {
                    let idx = sheet.charts.len();
                    sheet.charts.push(spec);
                    sheet.chart_series.insert(idx, series);
                    sheet.chart_anchors.insert(idx, anchor);
                }
                consumed_drawing_rid = Some(rel.id.clone());
            }
        }

        let preserve_drawing = consumed_drawing_rid.is_none();
        sheet.extra_sheet_rels = sheet_rels
            .iter()
            .filter(|r| {
                if r.rel_type.ends_with("/comments") || r.rel_type.ends_with("/vmlDrawing") {
                    return false;
                }
                if r.rel_type.ends_with("/drawing")
                    && consumed_drawing_rid.as_deref() == Some(r.id.as_str())
                {
                    return false;
                }
                true
            })
            .map(|r| r.raw.clone())
            .collect();

        let mut active_filter_ranges = Vec::new();
        for rel in &sheet_rels {
            if rel.rel_type.ends_with("/table") {
                let table_path = resolve_target(&sheet_dir, &rel.target);
                if let Some(t_bytes) = parts.get(&table_path) {
                    if let Ok(t_xml) = read_sml_xml(t_bytes) {
                        if let Some((tdef, af_range)) = parse_table_xml(&t_xml, pkg.sheets.len()) {
                            sheet.tables.push(tdef);
                            if let Some(r) = af_range {
                                active_filter_ranges.push(r);
                            }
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
                preserve_drawing,
                &mut sheet,
            )?;
            if let Some(r) = extract_active_filter_range(s_xml) {
                active_filter_ranges.push(r);
            }
            if !active_filter_ranges.is_empty() && !sheet.hidden_rows.is_empty() {
                for &hr in &sheet.hidden_rows {
                    let inside = active_filter_ranges.iter().any(|r| {
                        let norm = r.normalized();
                        hr > norm.start_row.get() && hr <= norm.end_row.get()
                    });
                    if inside {
                        sheet.auto_filter_hidden_rows.push(hr);
                    }
                }
            }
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
    let sheet_has_preserved_drawing: Vec<bool> = pkg
        .sheets
        .iter()
        .map(|s| {
            s.extra_sheet_xml
                .iter()
                .any(|x| tag_local_of_element(x) == "drawing")
        })
        .collect();
    let sheet_has_drawing: Vec<bool> = pkg
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| !s.charts.is_empty() && !sheet_has_preserved_drawing[i])
        .collect();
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

    // Reserve non-colliding indices for newly generated chart drawings and chart XML parts
    // so verbatim passthrough drawings/charts (e.g. from chartsheets) are never overwritten.
    let kept_parts_lower: BTreeSet<String> =
        parts.keys().map(|k| k.to_ascii_lowercase()).collect();
    let mut used_paths_lower = kept_parts_lower.clone();
    let mut sheet_drawing_nums: Vec<Option<usize>> = Vec::with_capacity(pkg.sheets.len());
    let mut sheet_chart_nums: Vec<Vec<usize>> = Vec::with_capacity(pkg.sheets.len());
    let mut next_chart_hint = 1usize;
    for (i, s) in pkg.sheets.iter().enumerate() {
        if sheet_has_drawing[i] {
            let dn = alloc_drawing_index(i + 1, &mut used_paths_lower);
            sheet_drawing_nums.push(Some(dn));
            let mut cns = Vec::with_capacity(s.charts.len());
            for _ in &s.charts {
                let cn = alloc_chart_index(next_chart_hint, &mut used_paths_lower);
                next_chart_hint = cn + 1;
                cns.push(cn);
            }
            sheet_chart_nums.push(cns);
        } else {
            sheet_drawing_nums.push(None);
            sheet_chart_nums.push(Vec::new());
        }
    }

    // [Content_Types].xml
    let mut emitted_overrides_lower: BTreeSet<String> = BTreeSet::new();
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
    emitted_overrides_lower.insert("xl/workbook.xml".to_owned());
    if write_styles {
        ct_xml.push_str(
            "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
        );
        emitted_overrides_lower.insert("xl/styles.xml".to_owned());
    }
    if has_shared {
        ct_xml.push_str(
            "<Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>",
        );
        emitted_overrides_lower.insert("xl/sharedstrings.xml".to_owned());
    }
    for i in 0..pkg.sheets.len() {
        let ws_num = i + 1;
        ct_xml.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{ws_num}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        emitted_overrides_lower.insert(format!("xl/worksheets/sheet{ws_num}.xml"));
        if sheet_has_comments[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/comments{ws_num}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>"
            ));
            emitted_overrides_lower.insert(format!("xl/comments{ws_num}.xml"));
        }
        if let Some(dn) = sheet_drawing_nums[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/drawings/drawing{dn}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>"
            ));
            emitted_overrides_lower.insert(format!("xl/drawings/drawing{dn}.xml"));
        }
    }
    for cns in &sheet_chart_nums {
        for &cn in cns {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/charts/chart{cn}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
            ));
            emitted_overrides_lower.insert(format!("xl/charts/chart{cn}.xml"));
        }
    }
    for raw in &pkg.extra_content_types {
        if extra_content_type_kept(raw, &kept_parts_lower, &emitted_overrides_lower) {
            if tag_local_of_element(raw) == "Override" {
                if let Some(pn) = extract_attr(raw, "PartName") {
                    emitted_overrides_lower
                        .insert(pn.to_ascii_lowercase().trim_start_matches('/').to_owned());
                }
            }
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
    let total_tabs = pkg.sheets.len() + pkg.passthrough_sheet_tags.len();
    let mut tab_slots: Vec<Option<String>> = vec![None; total_tabs];
    let mut used_sheet_ids: BTreeSet<u32> = (1..=pkg.sheets.len() as u32).collect();
    let mut overflow_chartsheets: Vec<String> = Vec::new();
    for (tab_pos, raw_tag) in &pkg.passthrough_sheet_tags {
        let safe_tag = sanitize_sheet_tag_id(raw_tag, &mut used_sheet_ids);
        if *tab_pos < total_tabs && tab_slots[*tab_pos].is_none() {
            tab_slots[*tab_pos] = Some(safe_tag);
        } else {
            overflow_chartsheets.push(safe_tag);
        }
    }
    let mut ws_cursor = 0usize;
    for slot in &mut tab_slots {
        if slot.is_none() && ws_cursor < pkg.sheets.len() {
            let s = &pkg.sheets[ws_cursor];
            *slot = Some(format!(
                "<sheet name=\"{}\" sheetId=\"{}\" state=\"{}\" r:id=\"{}\"/>",
                xml_escape(&s.name),
                ws_cursor + 1,
                xml_escape(&s.visibility),
                sheet_rids[ws_cursor]
            ));
            ws_cursor += 1;
        }
    }
    for tag in tab_slots.into_iter().flatten() {
        sheets_xml.push_str(&tag);
    }
    for tag in overflow_chartsheets {
        sheets_xml.push_str(&tag);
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
        let mut rows: BTreeMap<u32, BTreeMap<u32, (CellCoord, Option<&CellEntry>)>> =
            BTreeMap::new();
        for (&coord, entry) in &s.cells {
            rows.entry(coord.row.get())
                .or_default()
                .insert(coord.col.get(), (coord, Some(entry)));
        }
        if let Some(xf_map) = sheet_cell_xfs.get(i) {
            for (&coord, &xf_id) in xf_map {
                if xf_id > 0 {
                    rows.entry(coord.row.get())
                        .or_default()
                        .entry(coord.col.get())
                        .or_insert((coord, None));
                }
            }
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
            for (_, (coord, entry_opt)) in cells {
                let addr = coord.format_a1();
                let xf_id = sheet_cell_xfs
                    .get(i)
                    .and_then(|m| m.get(&coord))
                    .copied()
                    .unwrap_or(0);
                let mut cell_xml = if let Some(entry) = entry_opt {
                    let raw_f = s.formula_xml.get(&coord).map(String::as_str);
                    let rich_idx = sheet_rich_ids
                        .get(i)
                        .and_then(|m| m.get(&coord))
                        .copied();
                    let mut xml = if let Some(raw) = raw_f {
                        format_cell_xml_raw(&addr, &entry.value, raw)
                    } else if let Some(idx) = rich_idx {
                        format!("<c r=\"{addr}\" t=\"s\"><v>{idx}</v></c>")
                    } else {
                        crate::ooxml::format_cell_xml(&addr, &entry.value, entry.formula.as_deref())
                    };
                    if xf_id > 0 {
                        let needle = format!("<c r=\"{addr}\"");
                        let repl = format!("<c r=\"{addr}\" s=\"{xf_id}\"");
                        xml = xml.replacen(&needle, &repl, 1);
                    }
                    xml
                } else {
                    format!("<c r=\"{addr}\" s=\"{xf_id}\"/>")
                };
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

        if let Some(drawing_num) = sheet_drawing_nums[i] {
            let drawing_rid = alloc_rel_id(&mut used_sheet_rids, &mut sheet_rel_counter);
            s_rels_entries.push(format!(
                "<Relationship Id=\"{drawing_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{drawing_num}.xml\"/>"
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
                let chart_num = sheet_chart_nums[i][ci];
                let rid = format!("rIdChart{}", ci + 1);
                d_rels.push_str(&format!(
                    "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{chart_num}.xml\"/>"
                ));
                let series: &[ChartSeriesSpec] = s
                    .chart_series
                    .get(&ci)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let cx = (ch.width * 9525.0).round() as u64;
                let cy = (ch.height * 9525.0).round() as u64;
                let graphic = format!(
                    "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"Chart {chart_num}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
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
                    format!("xl/charts/chart{chart_num}.xml"),
                    build_chart_xml(&s.name, ch, series).into_bytes(),
                );
            }
            d_xml.push_str("</xdr:wsDr>");
            d_rels.push_str("</Relationships>");
            parts.insert(
                format!("xl/drawings/drawing{drawing_num}.xml"),
                d_xml.into_bytes(),
            );
            parts.insert(
                format!("xl/drawings/_rels/drawing{drawing_num}.xml.rels"),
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
