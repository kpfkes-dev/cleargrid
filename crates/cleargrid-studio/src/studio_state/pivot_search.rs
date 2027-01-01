use super::*;

impl StudioState {
    pub(super) fn apply_to_selection_delta(&mut self, mut f: impl FnMut(&mut CellMeta)) {
        let (r0, c0, r1, c1) = self.selection_bounds();
        let sheet = self.active_sheet.clone();
        let mut meta_changes = Vec::new();
        {
            let ex = self.active_extra_mut();
            let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
            if area <= 100_000 {
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let k = (r, c);
                        let prev = ex.meta.get(&k).cloned();
                        let m = ex.meta.entry(k).or_default();
                        f(m);
                        let next = m.clone();
                        meta_changes.push((k, prev, Some(next)));
                    }
                }
            } else {
                let keys: BTreeSet<(u32, u32)> = ex
                    .raw_cells
                    .keys()
                    .chain(ex.meta.keys())
                    .copied()
                    .filter(|&(r, c)| r >= r0 && r <= r1 && c >= c0 && c <= c1)
                    .collect();
                for k in keys {
                    let prev = ex.meta.get(&k).cloned();
                    let m = ex.meta.entry(k).or_default();
                    f(m);
                    let next = m.clone();
                    meta_changes.push((k, prev, Some(next)));
                }
            }
        }
        self.push_cell_delta(sheet, Vec::new(), meta_changes);
    }

    pub(super) fn apply_to_selection(&mut self, mut f: impl FnMut(&mut CellMeta)) {
        let (r0, c0, r1, c1) = self.selection_bounds();
        let ex = self.active_extra_mut();
        let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
            .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
        if area <= 100_000 {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let m = ex.meta.entry((r, c)).or_default();
                    f(m);
                }
            }
        } else {
            let keys: BTreeSet<(u32, u32)> = ex
                .raw_cells
                .keys()
                .chain(ex.meta.keys())
                .copied()
                .filter(|&(r, c)| r >= r0 && r <= r1 && c >= c0 && c <= c1)
                .collect();
            for k in keys {
                let m = ex.meta.entry(k).or_default();
                f(m);
            }
        }
    }

    pub(super) fn detect_table_bounds(&self) -> (u32, u32, u32, u32) {
        let ex = self.active_extra();
        if ex.raw_cells.is_empty() {
            return (0, 0, 0, 0);
        }
        let mut r0 = u32::MAX;
        let mut c0 = u32::MAX;
        let mut r1 = 0u32;
        let mut c1 = 0u32;
        for &(r, c) in ex.raw_cells.keys() {
            r0 = r0.min(r);
            c0 = c0.min(c);
            r1 = r1.max(r);
            c1 = c1.max(c);
        }
        (r0, c0, r1, c1)
    }

    pub(super) fn rebuild_pivot_sheet(&mut self) {
        let src_name = self.pivot.source_sheet.clone();
        let bounds = parse_range(&self.pivot.source_range).unwrap_or((0, 0, 6, 4));
        let Some(src_ex) = self.extras.get(&src_name).cloned() else { return };
        let src_cache = self.calc_cache.get(&src_name).cloned().unwrap_or_default();

        // Map headers to columns
        let mut header_map: BTreeMap<String, u32> = BTreeMap::new();
        for c in bounds.1..=bounds.3 {
            if let Some(h) = src_ex.raw_cells.get(&(bounds.0, c)) {
                header_map.insert(h.clone(), c);
            }
        }
        let row_col = header_map.get(&self.pivot.row_field).copied().unwrap_or(bounds.1);
        let val_cols: Vec<(String, u32)> = self
            .pivot
            .value_fields
            .iter()
            .filter_map(|vf| header_map.get(vf).copied().map(|c| (vf.clone(), c)))
            .collect();
        let val_cols = if val_cols.is_empty() {
            vec![("Actual ($K)".to_owned(), (bounds.1 + 2).min(bounds.3))]
        } else {
            val_cols
        };

        let mut groups: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
        for r in (bounds.0 + 1)..=bounds.2 {
            let key = src_ex.raw_cells.get(&(r, row_col)).cloned().unwrap_or_default();
            if key.is_empty() || key.to_ascii_lowercase().contains("subtotal") || key.to_ascii_lowercase().contains("total") {
                continue;
            }
            let entry = groups.entry(key).or_insert_with(|| vec![Vec::new(); val_cols.len()]);
            for (i, (_, vc)) in val_cols.iter().enumerate() {
                if let Some(CellValue::Number(n)) = src_cache.get(&(r, *vc))
                    && n.is_finite() {
                        entry[i].push(*n);
                    }
            }
        }

        let agg = |vals: &[f64], mode: &str| -> f64 {
            if vals.is_empty() {
                return 0.0;
            }
            match mode {
                "average" | "avg" => vals.iter().sum::<f64>() / vals.len() as f64,
                "count" => vals.len() as f64,
                "min" => vals.iter().copied().fold(f64::INFINITY, f64::min),
                "max" => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                _ => vals.iter().sum::<f64>(),
            }
        };

        let mut pv = SheetExtra::default();
        pv.col_widths.insert(0, 140);
        pv.raw_cells.insert((0, 0), "Row Labels".to_owned());
        let hm = CellMeta {
            bold: true,
            bg_color: "#EEF2F6".to_owned(),
            border: "bottom".to_owned(),
            ..Default::default()
        };
        pv.meta.insert((0, 0), hm);

        let agg_lbl = match self.pivot.aggregation.as_str() {
            "average" | "avg" => "Average",
            "count" => "Count",
            "min" => "Min",
            "max" => "Max",
            _ => "Sum",
        };

        for (i, (vname, _)) in val_cols.iter().enumerate() {
            let c = (i + 1) as u32;
            pv.col_widths.insert(c, 130);
            pv.raw_cells.insert((0, c), format!("{} of {}", agg_lbl, vname));
            let m = CellMeta {
                bold: true,
                h_align: "right".to_owned(),
                bg_color: "#EEF2F6".to_owned(),
                border: "bottom".to_owned(),
                ..Default::default()
            };
            pv.meta.insert((0, c), m);
        }
        let att_col = (val_cols.len() + 1) as u32;
        if val_cols.len() >= 2 {
            pv.col_widths.insert(att_col, 118);
            pv.raw_cells.insert((0, att_col), "Attainment".to_owned());
            let m = CellMeta {
                bold: true,
                h_align: "right".to_owned(),
                bg_color: "#EEF2F6".to_owned(),
                border: "bottom".to_owned(),
                ..Default::default()
            };
            pv.meta.insert((0, att_col), m);
        }

        let mut totals = vec![0.0f64; val_cols.len()];
        let mut r = 1u32;
        for (gname, col_vals) in &groups {
            pv.raw_cells.insert((r, 0), gname.clone());
            for (i, vs) in col_vals.iter().enumerate() {
                let v = agg(vs, &self.pivot.aggregation);
                totals[i] += v;
                pv.raw_cells.insert((r, (i + 1) as u32), format!("{}", v));
                let m = CellMeta {
                    num_fmt: if self.pivot.aggregation == "count" { "integer".to_owned() } else { "currency".to_owned() },
                    h_align: "right".to_owned(),
                    ..Default::default()
                };
                pv.meta.insert((r, (i + 1) as u32), m);
            }
            if val_cols.len() >= 2 {
                pv.raw_cells.insert((r, att_col), format!("=B{}/C{}", r + 1, r + 1));
                let m = CellMeta {
                    num_fmt: "percent".to_owned(),
                    h_align: "right".to_owned(),
                    ..Default::default()
                };
                pv.meta.insert((r, att_col), m);
            }
            r += 1;
        }
        // Grand Total
        pv.raw_cells.insert((r, 0), "Grand Total".to_owned());
        let gm = CellMeta {
            bold: true,
            bg_color: "#F3F4F6".to_owned(),
            border: "top_bottom".to_owned(),
            ..Default::default()
        };
        pv.meta.insert((r, 0), gm);
        for (i, tot) in totals.iter().enumerate() {
            pv.raw_cells.insert((r, (i + 1) as u32), format!("=SUM({}:{})", addr_a1(1, (i + 1) as u32), addr_a1(r - 1, (i + 1) as u32)));
            let m = CellMeta {
                bold: true,
                bg_color: "#F3F4F6".to_owned(),
                border: "top_bottom".to_owned(),
                num_fmt: if self.pivot.aggregation == "count" { "integer".to_owned() } else { "currency".to_owned() },
                h_align: "right".to_owned(),
                ..Default::default()
            };
            pv.meta.insert((r, (i + 1) as u32), m);
            let _ = tot;
        }
        if val_cols.len() >= 2 {
            pv.raw_cells.insert((r, att_col), format!("=B{}/C{}", r + 1, r + 1));
            let m = CellMeta {
                bold: true,
                bg_color: "#F3F4F6".to_owned(),
                border: "top_bottom".to_owned(),
                num_fmt: "percent".to_owned(),
                h_align: "right".to_owned(),
                ..Default::default()
            };
            pv.meta.insert((r, att_col), m);
            pv.cond_rules.push(CondRuleDto {
                id: 90,
                range: format!("{}:{}", addr_a1(1, att_col), addr_a1(r, att_col)),
                preset: "data_bar_blue".to_owned(),
                threshold: "0".to_owned(),
            });
        }

        self.pivot.row_count = groups.len();
        self.pivot.total_primary = totals.first().copied().unwrap_or(0.0);
        self.pivot.attainment_pct = if totals.len() >= 2 && totals[1].abs() > 1e-9 {
            let n0 = self.pivot.value_fields.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let n1 = self.pivot.value_fields.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let is_plan_pair = (n0.contains("actual") && (n1.contains("plan") || n1.contains("budget") || n1.contains("target")))
                || (n1.contains("actual") && (n0.contains("plan") || n0.contains("budget") || n0.contains("target")));
            if is_plan_pair {
                Some((totals[0] / totals[1]) * 100.0)
            } else {
                None
            }
        } else {
            None
        };

        let pv_name = "Pivot Summary".to_owned();
        if !self.sheets_order.contains(&pv_name) {
            self.sheets_order.insert(0, pv_name.clone());
        }
        self.extras.insert(pv_name.clone(), pv);
        self.active_sheet = pv_name;
        self.active_row = 1;
        self.active_col = 1;
        self.sel_r0 = 1;
        self.sel_c0 = 1;
        self.sel_r1 = 1;
        self.sel_c1 = 1;
        self.dirty = true;
        self.recalc_all();
    }

    pub fn search_cells_in(&self, query: &str, case_sensitive: bool, search_in: &str) -> Vec<FindMatchDto> {
        let q = if case_sensitive { query.to_owned() } else { query.to_lowercase() };
        if q.is_empty() {
            return Vec::new();
        }
        let check_formulas = search_in != "values";
        let check_values = search_in != "formulas";
        let mut out = Vec::new();
        for s_name in &self.sheets_order {
            if let Some(ex) = self.extras.get(s_name) {
                for (&rc, raw) in &ex.raw_cells {
                    let (disp, _, _, _) = self.format_display(s_name, rc);
                    let raw_hit = check_formulas && if case_sensitive {
                        raw.contains(&q)
                    } else {
                        raw.to_lowercase().contains(&q)
                    };
                    let val_hit = check_values && if case_sensitive {
                        disp.contains(&q)
                    } else {
                        disp.to_lowercase().contains(&q)
                    };
                    if raw_hit || val_hit {
                        out.push(FindMatchDto {
                            sheet: s_name.clone(),
                            addr: addr_a1(rc.0, rc.1),
                            raw: raw.clone(),
                            display: disp,
                        });
                    }
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub fn replace_cells(&mut self, find: &str, replace: &str, all: bool, case_sensitive: bool) -> usize {
        self.replace_cells_in(find, replace, all, case_sensitive, "both", None, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn replace_cells_in(
        &mut self,
        find: &str,
        replace: &str,
        all: bool,
        case_sensitive: bool,
        search_in: &str,
        target_sheet: Option<&str>,
        target_addr: Option<&str>,
    ) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        let matches = self.search_cells_in(find, case_sensitive, search_in);
        let candidates: Vec<FindMatchDto> = if !all && let (Some(ts), Some(ta)) = (target_sheet, target_addr) {
            matches
                .into_iter()
                .filter(|m| m.sheet == ts && m.addr.eq_ignore_ascii_case(ta))
                .collect()
        } else {
            matches
        };
        let mut per_sheet: BTreeMap<String, Vec<RawDelta>> = BTreeMap::new();
        for m in candidates {
            if !all && count >= 1 {
                break;
            }
            if self.extras.get(&m.sheet).is_some_and(|ex| ex.protected) {
                continue;
            }
            if let Some((r, c)) = parse_a1(&m.addr) {
                let next_opt = self
                    .extras
                    .get(&m.sheet)
                    .and_then(|ex| ex.raw_cells.get(&(r, c)))
                    .and_then(|raw| {
                        let next = if case_sensitive {
                            raw.replace(find, replace)
                        } else {
                            replace_case_insensitive_utf8(raw, find, replace)
                        };
                        (next != *raw).then_some((raw.clone(), next))
                    });
                if let Some((prev, next)) = next_opt
                    && let Some(ex) = self.extras.get_mut(&m.sheet)
                {
                    if next.is_empty() {
                        ex.raw_cells.remove(&(r, c));
                    } else {
                        ex.raw_cells.insert((r, c), next.clone());
                    }
                    per_sheet.entry(m.sheet).or_default().push((
                        (r, c),
                        Some(prev),
                        if next.is_empty() { None } else { Some(next) },
                    ));
                    count += 1;
                }
            }
        }
        if count > 0 {
            if per_sheet.len() == 1 {
                let (sheet, changes) = per_sheet.into_iter().next().expect("len == 1");
                self.push_cell_delta(sheet, changes, Vec::new());
            } else {
                // Multi-sheet replace: group into one undo step via FullSnapshot fallback.
                let mut before_extras = self.extras.clone();
                for (sheet, changes) in &per_sheet {
                    if let Some(ex) = before_extras.get_mut(sheet) {
                        for &(rc, ref prev, _) in changes {
                            match prev {
                                Some(v) => { ex.raw_cells.insert(rc, v.clone()); }
                                None => { ex.raw_cells.remove(&rc); }
                            }
                        }
                    }
                }
                let mut frame = self.capture_undo_frame();
                frame.extras = before_extras;
                if self.undo_stack.len() >= history::MAX_UNDO_HISTORY {
                    self.undo_stack.pop_front();
                }
                self.undo_stack.push_back(UndoEntry::FullSnapshot(Box::new(frame)));
                self.redo_stack.clear();
                self.rev_seq = self.rev_seq.wrapping_add(1);
                self.edit_rev = self.rev_seq;
                self.bump_content_generation();
                self.sync_dirty_flag();
            }
            self.recalc_all();
        }
        count
    }

    #[cfg(test)]
    pub fn replace_cells_checked(
        &mut self,
        find: &str,
        replace: &str,
        all: bool,
        case_sensitive: bool,
    ) -> Result<usize, String> {
        self.replace_cells_checked_in(find, replace, all, case_sensitive, "both", None, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn replace_cells_checked_in(
        &mut self,
        find: &str,
        replace: &str,
        all: bool,
        case_sensitive: bool,
        search_in: &str,
        target_sheet: Option<&str>,
        target_addr: Option<&str>,
    ) -> Result<usize, String> {
        if find.is_empty() {
            return Ok(0);
        }
        let matches = self.search_cells_in(find, case_sensitive, search_in);
        let candidates: Vec<FindMatchDto> = if !all && let (Some(ts), Some(ta)) = (target_sheet, target_addr) {
            matches
                .into_iter()
                .filter(|m| m.sheet == ts && m.addr.eq_ignore_ascii_case(ta))
                .collect()
        } else {
            matches
        };
        let limit = if all { candidates.len() } else { candidates.len().min(1) };
        if candidates[..limit]
            .iter()
            .any(|m| self.extras.get(&m.sheet).is_some_and(|ex| ex.protected))
        {
            return Err("Sheet is protected. Unprotect before editing.".to_owned());
        }
        Ok(self.replace_cells_in(
            find,
            replace,
            all,
            case_sensitive,
            search_in,
            target_sheet,
            target_addr,
        ))
    }

    pub fn sync_pivot_to_active_sheet(&mut self) {
        if self.active_sheet == "Pivot Summary" {
            return;
        }
        let (r0, c0, r1, c1) = self.detect_table_bounds();
        let ex = self.active_extra();
        let cache = self.calc_cache.get(&self.active_sheet);
        let mut fields = Vec::new();
        let mut numeric_fields = Vec::new();
        for c in c0..=c1 {
            if let Some(h) = ex.raw_cells.get(&(r0, c)) {
                let h = h.trim();
                if !h.is_empty() {
                    fields.push(h.to_owned());
                    let is_num = ((r0 + 1)..=r1).any(|r| {
                        matches!(cache.and_then(|m| m.get(&(r, c))), Some(CellValue::Number(n)) if n.is_finite())
                    });
                    if is_num {
                        numeric_fields.push((h.to_owned(), c));
                    }
                }
            }
        }
        let row_field = fields.first().cloned().unwrap_or_default();
        let value_fields: Vec<String> = numeric_fields.iter().take(2).map(|(n, _)| n.clone()).collect();
        let mut totals = vec![0.0f64; value_fields.len()];
        let mut row_count = 0usize;
        let is_empty = ex.raw_cells.is_empty();
        if !is_empty && r1 > r0 {
            for r in (r0 + 1)..=r1 {
                let key = ex.raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                let low = key.to_ascii_lowercase();
                if key.trim().is_empty() || low.contains("subtotal") || low.contains("total") {
                    continue;
                }
                row_count += 1;
                for (i, (_, vc)) in numeric_fields.iter().take(2).enumerate() {
                    if let Some(CellValue::Number(n)) = cache.and_then(|m| m.get(&(r, *vc)))
                        && n.is_finite() {
                            totals[i] += *n;
                        }
                }
            }
        }
        let src_range = if is_empty { "A1:A1".to_owned() } else { range_a1(r0, c0, r1, c1) };
        self.pivot.source_sheet = self.active_sheet.clone();
        self.pivot.source_range = src_range;
        self.pivot.fields = fields;
        self.pivot.row_field = row_field;
        self.pivot.value_fields = value_fields;
        self.pivot.total_primary = totals.first().copied().unwrap_or(0.0);
        self.pivot.attainment_pct = if totals.len() >= 2 && totals[1].abs() > 1e-9 {
            let n0 = self.pivot.value_fields.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let n1 = self.pivot.value_fields.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let is_plan_pair = (n0.contains("actual") && (n1.contains("plan") || n1.contains("budget") || n1.contains("target")))
                || (n1.contains("actual") && (n0.contains("plan") || n0.contains("budget") || n0.contains("target")));
            if is_plan_pair {
                Some((totals[0] / totals[1]) * 100.0)
            } else {
                None
            }
        } else {
            None
        };
        self.pivot.row_count = row_count;
    }
}

/// UTF-8 safe case-insensitive replacement that tracks original byte spans
/// so characters whose byte length changes during case folding (e.g. 'İ' -> "i\u{0307}")
/// never panic or split multibyte code points.
fn replace_case_insensitive_utf8(raw: &str, find: &str, replace: &str) -> String {
    let find_chars: Vec<char> = find.chars().flat_map(char::to_lowercase).collect();
    if find_chars.is_empty() {
        return raw.to_owned();
    }
    let mut folded: Vec<(char, usize, usize)> = Vec::with_capacity(raw.chars().count());
    for (start, ch) in raw.char_indices() {
        let end = start + ch.len_utf8();
        for lc in ch.to_lowercase() {
            folded.push((lc, start, end));
        }
    }
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    let mut fi = 0usize;
    let flen = find_chars.len();
    while fi + flen <= folded.len() {
        let matched = folded[fi..fi + flen]
            .iter()
            .zip(&find_chars)
            .all(|((lc, _, _), fc)| lc == fc);
        if matched {
            let match_start = folded[fi].1;
            let match_end = folded[fi + flen - 1].2;
            let starts_clean = fi == 0 || folded[fi - 1].1 != match_start;
            let ends_clean = fi + flen == folded.len() || folded[fi + flen].2 != match_end;
            if starts_clean && ends_clean && match_start >= cursor {
                out.push_str(&raw[cursor..match_start]);
                out.push_str(replace);
                cursor = match_end;
                fi += flen;
                continue;
            }
        }
        fi += 1;
    }
    out.push_str(&raw[cursor..]);
    out
}
