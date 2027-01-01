use super::super::*;

impl StudioState {
    pub(super) fn dispatch_data(
        &mut self,
        cmd: &str,
        payload: &Value,
        extra_data: &mut Option<Value>,
    ) -> Option<Result<CommandResultDto, String>> {
        let msg: String;
        match cmd {
            "insert.pivot" | "data.pivot_config" => {
                self.push_undo();
                if let Some(rf) = payload.get("rowField").and_then(Value::as_str) {
                    self.pivot.row_field = rf.to_owned();
                }
                if let Some(vf) = payload.get("valueFields").and_then(Value::as_array) {
                    self.pivot.value_fields = vf.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                if let Some(agg) = payload.get("aggregation").and_then(Value::as_str) {
                    self.pivot.aggregation = agg.to_owned();
                }
                if let Some(rng) = payload.get("sourceRange").and_then(Value::as_str) {
                    self.pivot.source_range = rng.to_owned();
                }
                self.rebuild_pivot_sheet();
                self.pivot.open = true;
                msg = format!("Built Pivot Summary ({})", self.pivot.aggregation);
            }
            "data.pivot_toggle" => {
                self.pivot.open = !self.pivot.open;
                if self.pivot.open {
                    self.sync_pivot_to_active_sheet();
                }
                msg = format!("PivotTable Fields {}", if self.pivot.open { "opened" } else { "closed" });
            }
            "data.sort_asc" | "data.sort_desc" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let asc = cmd == "data.sort_asc";
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if let Some(fr) = self.active_extra().filter_range {
                    fr
                } else if r0 == r1 && c0 == c1 {
                    self.detect_table_bounds()
                } else {
                    (r0, c0, r1, c1)
                };
                let requested_col = payload.get("col").and_then(Value::as_u64).map(|v| v as u32).unwrap_or(self.active_col);
                let sort_col = requested_col.clamp(bounds.1, bounds.3);
                self.push_undo();
                let sheet = self.active_sheet.clone();
                let area = u64::from(bounds.2.saturating_sub(bounds.0).saturating_add(1))
                    .saturating_mul(u64::from(bounds.3.saturating_sub(bounds.1).saturating_add(1)));
                if area <= 100_000 {
                    type DenseSortRow = (String, f64, Vec<(String, CellMeta)>);
                    let mut rows_data: Vec<DenseSortRow> = Vec::new();
                    for r in (bounds.0 + 1)..=bounds.2 {
                        let (disp, _, _, _) = self.format_display(&sheet, (r, sort_col));
                        let num = match self.calc_cache.get(&sheet).and_then(|m| m.get(&(r, sort_col))) {
                            Some(CellValue::Number(n)) => *n,
                            _ => f64::NAN,
                        };
                        let cells_row: Vec<(String, CellMeta)> = (bounds.1..=bounds.3)
                            .map(|c| {
                                let raw = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                                let meta = self.active_extra().meta.get(&(r, c)).cloned().unwrap_or_default();
                                (raw, meta)
                            })
                            .collect();
                        rows_data.push((disp, num, cells_row));
                    }
                    rows_data.sort_by(|a, b| {
                        let ord = if a.1.is_finite() && b.1.is_finite() {
                            a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)
                        } else {
                            a.0.to_lowercase().cmp(&b.0.to_lowercase())
                        };
                        if asc { ord } else { ord.reverse() }
                    });
                    for (i, (_, _, row_cells)) in rows_data.into_iter().enumerate() {
                        let r = bounds.0 + 1 + i as u32;
                        for (j, (raw, meta)) in row_cells.into_iter().enumerate() {
                            let c = bounds.1 + j as u32;
                            if raw.is_empty() {
                                self.active_extra_mut().raw_cells.remove(&(r, c));
                            } else {
                                self.active_extra_mut().raw_cells.insert((r, c), raw);
                            }
                            self.active_extra_mut().meta.insert((r, c), meta);
                        }
                    }
                } else {
                    let row_indices: Vec<u32> = self
                        .active_extra()
                        .raw_cells
                        .keys()
                        .chain(self.active_extra().meta.keys())
                        .copied()
                        .filter(|&(r, c)| r > bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3)
                        .map(|(r, _)| r)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let col_indices: Vec<u32> = self
                        .active_extra()
                        .raw_cells
                        .keys()
                        .chain(self.active_extra().meta.keys())
                        .copied()
                        .filter(|&(r, c)| r > bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3)
                        .map(|(_, c)| c)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    type SparseSortRow = (String, f64, Vec<(u32, String, Option<CellMeta>)>);
                    let mut rows_data: Vec<SparseSortRow> = Vec::new();
                    for &r in &row_indices {
                        let (disp, _, _, _) = self.format_display(&sheet, (r, sort_col));
                        let num = match self.calc_cache.get(&sheet).and_then(|m| m.get(&(r, sort_col))) {
                            Some(CellValue::Number(n)) => *n,
                            _ => f64::NAN,
                        };
                        let cells_row: Vec<(u32, String, Option<CellMeta>)> = col_indices
                            .iter()
                            .filter_map(|&c| {
                                let raw = self.active_extra().raw_cells.get(&(r, c)).cloned();
                                let meta = self.active_extra().meta.get(&(r, c)).cloned();
                                if raw.is_some() || meta.is_some() {
                                    Some((c, raw.unwrap_or_default(), meta))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        rows_data.push((disp, num, cells_row));
                    }
                    rows_data.sort_by(|a, b| {
                        let ord = if a.1.is_finite() && b.1.is_finite() {
                            a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)
                        } else {
                            a.0.to_lowercase().cmp(&b.0.to_lowercase())
                        };
                        if asc { ord } else { ord.reverse() }
                    });
                    let ex = self.active_extra_mut();
                    ex.raw_cells.retain(|&(r, c), _| !(r > bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3));
                    ex.meta.retain(|&(r, c), _| !(r > bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3));
                    for (r, (_, _, row_cells)) in row_indices.into_iter().zip(rows_data) {
                        for (c, raw, meta) in row_cells {
                            if !raw.is_empty() {
                                ex.raw_cells.insert((r, c), raw);
                            }
                            if let Some(m) = meta {
                                ex.meta.insert((r, c), m);
                            }
                        }
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Sorted {} {}", col_to_letters(sort_col), if asc { "A→Z" } else { "Z→A" });
            }
            "data.filter_toggle" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                self.push_undo();
                if self.active_extra().filter_range.is_some() {
                    self.active_extra_mut().filter_range = None;
                    self.active_extra_mut().filter_hidden.clear();
                    self.active_extra_mut().filter_conditions.clear();
                    msg = "AutoFilter turned OFF".to_owned();
                } else {
                    let b = self.detect_table_bounds();
                    self.active_extra_mut().filter_range = Some(b);
                    msg = format!("AutoFilter enabled on {}", range_a1(b.0, b.1, b.2, b.3));
                }
                self.dirty = true;
            }
            "data.filter_apply" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(0) as u32;
                let clear = payload.get("clear").and_then(Value::as_bool).unwrap_or(false);
                self.push_undo();
                if clear {
                    self.active_extra_mut().filter_hidden.remove(&col);
                    self.active_extra_mut().filter_conditions.remove(&col);
                    msg = format!("Cleared filter on column {}", col_to_letters(col));
                } else {
                    if let Some(arr) = payload.get("hidden").and_then(Value::as_array) {
                        let hidden: BTreeSet<String> = arr.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                        if hidden.is_empty() {
                            self.active_extra_mut().filter_hidden.remove(&col);
                        } else {
                            self.active_extra_mut().filter_hidden.insert(col, hidden);
                        }
                    }
                    if let Some(cond_val) = payload.get("condition") {
                        if cond_val.is_null() {
                            self.active_extra_mut().filter_conditions.remove(&col);
                        } else if let Ok(cond) = serde_json::from_value::<FilterConditionDto>(cond_val.clone()) {
                            self.active_extra_mut().filter_conditions.insert(col, cond);
                        }
                    }
                    msg = format!("Updated filter on column {}", col_to_letters(col));
                }
                self.dirty = true;
            }
            "data.filter_clear" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                if let Some(col) = payload.get("col").and_then(Value::as_u64).map(|v| v as u32) {
                    let had = self.active_extra().filter_hidden.contains_key(&col)
                        || self.active_extra().filter_conditions.contains_key(&col);
                    if had {
                        self.push_undo();
                        self.active_extra_mut().filter_hidden.remove(&col);
                        self.active_extra_mut().filter_conditions.remove(&col);
                        self.dirty = true;
                    }
                    msg = format!("Cleared filter on column {}", col_to_letters(col));
                } else {
                    let had = !self.active_extra().filter_hidden.is_empty()
                        || !self.active_extra().filter_conditions.is_empty();
                    if had {
                        self.push_undo();
                        self.active_extra_mut().filter_hidden.clear();
                        self.active_extra_mut().filter_conditions.clear();
                        self.dirty = true;
                    }
                    msg = "Cleared column filters".to_owned();
                }
            }
            "data.validation_set" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| range_a1(r0, c0, r1, c1));
                let kind = payload.get("kind").and_then(Value::as_str).unwrap_or("list").to_owned();
                let operator = payload.get("operator").and_then(Value::as_str).unwrap_or("between").to_owned();
                let formula1 = payload.get("formula1").and_then(Value::as_str).unwrap_or("").to_owned();
                let formula2 = payload.get("formula2").and_then(Value::as_str).unwrap_or("").to_owned();
                let show_dropdown = payload.get("showDropdown").and_then(Value::as_bool).unwrap_or(true);
                let error_title = payload.get("errorTitle").and_then(Value::as_str).unwrap_or("").to_owned();
                let error_message = payload.get("errorMessage").and_then(Value::as_str).unwrap_or("").to_owned();
                let allow_blank = payload.get("allowBlank").and_then(Value::as_bool).unwrap_or(true);
                if let Some((nr0, nc0, nr1, nc1)) = parse_range(&range) {
                    self.push_undo();
                    let ex = self.active_extra_mut();
                    clear_dv_for_bounds(&mut ex.data_validations, nr0, nc0, nr1, nc1);
                    ex.data_validations.push(DataValidationDto {
                        range: range_a1(nr0, nc0, nr1, nc1),
                        kind: kind.clone(),
                        operator,
                        formula1,
                        formula2,
                        show_dropdown,
                        error_title,
                        error_message,
                        allow_blank,
                    });
                    ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations).map(Arc::new);
                    self.dirty = true;
                    msg = format!("Set {} validation on {}", kind, range_a1(nr0, nc0, nr1, nc1));
                } else {
                    return Some(Err(format!("Invalid validation range: {}", range)));
                }
            }
            "data.validation_clear" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| range_a1(r0, c0, r1, c1));
                if let Some((nr0, nc0, nr1, nc1)) = parse_range(&range) {
                    let mut preview = self.active_extra().data_validations.clone();
                    let before = preview.len();
                    clear_dv_for_bounds(&mut preview, nr0, nc0, nr1, nc1);
                    if preview.len() != before || !self.active_extra().data_validations.is_empty() && preview != self.active_extra().data_validations {
                        self.push_undo();
                        let ex = self.active_extra_mut();
                        ex.data_validations = preview;
                        ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations).map(Arc::new);
                        self.dirty = true;
                    }
                    msg = format!("Cleared validation on {}", range_a1(nr0, nc0, nr1, nc1));
                } else {
                    return Some(Err(format!("Invalid validation range: {}", range)));
                }
            }
            "data.dedupe" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                let area = u64::from(bounds.2.saturating_sub(bounds.0).saturating_add(1))
                    .saturating_mul(u64::from(bounds.3.saturating_sub(bounds.1).saturating_add(1)));
                let mut seen_keys = BTreeSet::new();
                let mut removed = 0usize;
                if area <= 100_000 {
                    let mut kept = Vec::new();
                    for r in bounds.0..=bounds.2 {
                        let key: Vec<String> = (bounds.1..=bounds.3)
                            .map(|c| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                            .collect();
                        if seen_keys.insert(key.join("\u{1f}")) {
                            let meta_row: Vec<CellMeta> = (bounds.1..=bounds.3)
                                .map(|c| self.active_extra().meta.get(&(r, c)).cloned().unwrap_or_default())
                                .collect();
                            kept.push((key, meta_row));
                        } else {
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        self.push_undo();
                        let ex = self.active_extra_mut();
                        ex.raw_cells.retain(|&(r, c), _| !(r >= bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3));
                        for (i, (vals, metas)) in kept.into_iter().enumerate() {
                            let r = bounds.0 + i as u32;
                            for (j, (v, m)) in vals.into_iter().zip(metas).enumerate() {
                                let c = bounds.1 + j as u32;
                                if !v.is_empty() {
                                    ex.raw_cells.insert((r, c), v);
                                }
                                ex.meta.insert((r, c), m);
                            }
                        }
                        self.dirty = true;
                        self.recalc_all();
                    }
                } else {
                    let row_indices: Vec<u32> = self
                        .active_extra()
                        .raw_cells
                        .keys()
                        .chain(self.active_extra().meta.keys())
                        .copied()
                        .filter(|&(r, c)| r >= bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3)
                        .map(|(r, _)| r)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let col_indices: Vec<u32> = self
                        .active_extra()
                        .raw_cells
                        .keys()
                        .chain(self.active_extra().meta.keys())
                        .copied()
                        .filter(|&(r, c)| r >= bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3)
                        .map(|(_, c)| c)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let mut kept: Vec<Vec<(u32, String, Option<CellMeta>)>> = Vec::new();
                    for &r in &row_indices {
                        let key_parts: Vec<String> = col_indices
                            .iter()
                            .map(|&c| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                            .collect();
                        if seen_keys.insert(key_parts.join("\u{1f}")) {
                            let row_cells: Vec<(u32, String, Option<CellMeta>)> = col_indices
                                .iter()
                                .filter_map(|&c| {
                                    let raw = self.active_extra().raw_cells.get(&(r, c)).cloned();
                                    let meta = self.active_extra().meta.get(&(r, c)).cloned();
                                    if raw.is_some() || meta.is_some() {
                                        Some((c, raw.unwrap_or_default(), meta))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            kept.push(row_cells);
                        } else {
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        self.push_undo();
                        let ex = self.active_extra_mut();
                        ex.raw_cells.retain(|&(r, c), _| !(r >= bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3));
                        ex.meta.retain(|&(r, c), _| !(r >= bounds.0 && r <= bounds.2 && c >= bounds.1 && c <= bounds.3));
                        for (r, row_cells) in row_indices.into_iter().zip(kept) {
                            for (c, v, m) in row_cells {
                                if !v.is_empty() {
                                    ex.raw_cells.insert((r, c), v);
                                }
                                if let Some(meta) = m {
                                    ex.meta.insert((r, c), meta);
                                }
                            }
                        }
                        self.dirty = true;
                        self.recalc_all();
                    }
                }
                msg = format!("Removed {} duplicate row(s)", removed);
            }
            "data.text_to_columns" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let delim = payload.get("delimiter").and_then(Value::as_str).unwrap_or(",");
                let (r0, c0, r1, _c1) = self.selection_bounds();
                let mut updates: Vec<(u32, Vec<String>)> = Vec::new();
                for r in r0..=r1 {
                    if let Some(raw) = self.active_extra().raw_cells.get(&(r, c0)).cloned() {
                        let parts: Vec<String> = raw.split(delim).map(|p| p.trim().to_owned()).collect();
                        if parts.len() > 1 {
                            updates.push((r, parts));
                        }
                    }
                }
                let split_count = updates.len();
                if split_count > 0 {
                    self.push_undo();
                    for (r, parts) in updates {
                        for (i, part) in parts.into_iter().enumerate() {
                            self.active_extra_mut().raw_cells.insert((r, c0 + i as u32), part);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                }
                msg = format!("Split {} row(s) by '{}'", split_count, delim);
            }
            "data.goal_seek" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let target_addr = payload.get("targetCell").and_then(Value::as_str).unwrap_or("C8");
                let target_val = match payload.get("targetValue") {
                    None => 400.0,
                    Some(v) => {
                        let parsed = v
                            .as_f64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()));
                        match parsed {
                            Some(n) if n.is_finite() => n,
                            _ => {
                                return Some(Err(
                                    "Invalid target value for Goal Seek (must be a finite number)"
                                        .to_owned(),
                                ));
                            }
                        }
                    }
                };
                let changing_addr = payload.get("changingCell").and_then(Value::as_str).unwrap_or("C2");
                let (Some(t_rc), Some(c_rc)) = (parse_a1(target_addr), parse_a1(changing_addr)) else {
                    return Some(Err("Invalid cell reference for Goal Seek".to_owned()));
                };
                let prev_raw_opt = self.active_extra().raw_cells.get(&c_rc).cloned();
                let orig = prev_raw_opt.clone().unwrap_or_else(|| "0".to_owned());
                let x0 = orig.parse::<f64>().unwrap_or(0.0);
                let eval_at = |x: f64| -> f64 {
                    self.active_extra_mut().raw_cells.insert(c_rc, format!("{}", x));
                    self.recalc_all();
                    match self.calc_cache.get(&self.active_sheet).and_then(|m| m.get(&t_rc)) {
                        Some(CellValue::Number(n)) => *n,
                        _ => f64::NAN,
                    }
                };
                let sol = analytics_solver::goal_seek(eval_at, target_val, x0, 1e-6, 100);
                match sol {
                    Ok(res) if res.is_finite() => {
                        let rounded = (res * 10000.0).round() / 10000.0;
                        let next_str = format!("{}", rounded);
                        self.active_extra_mut().raw_cells.insert(c_rc, next_str.clone());
                        let sheet = self.active_sheet.clone();
                        self.push_cell_delta(
                            sheet,
                            vec![(c_rc, prev_raw_opt, Some(next_str))],
                            Vec::new(),
                        );
                        self.recalc_all();
                        msg = format!("Goal Seek converged: {} = {}", changing_addr, rounded);
                    }
                    Ok(_) => {
                        match prev_raw_opt {
                            Some(v) => { self.active_extra_mut().raw_cells.insert(c_rc, v); }
                            None => { self.active_extra_mut().raw_cells.remove(&c_rc); }
                        }
                        self.recalc_all();
                        return Some(Err("Goal Seek failed: non-finite solution".to_owned()));
                    }
                    Err(e) => {
                        match prev_raw_opt {
                            Some(v) => { self.active_extra_mut().raw_cells.insert(c_rc, v); }
                            None => { self.active_extra_mut().raw_cells.remove(&c_rc); }
                        }
                        self.recalc_all();
                        return Some(Err(format!("Goal Seek failed: {:?}", e)));
                    }
                }
            }
            "data.subtotal" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                let sr = bounds.2 + 1;
                self.active_extra_mut().raw_cells.insert((sr, bounds.1), "Subtotal".to_owned());
                self.active_extra_mut().meta.entry((sr, bounds.1)).or_default().bold = true;
                for c in (bounds.1 + 1)..=bounds.3 {
                    let f = format!("=SUM({}:{})", addr_a1(bounds.0 + 1, c), addr_a1(bounds.2, c));
                    self.active_extra_mut().raw_cells.insert((sr, c), f);
                    let m = self.active_extra_mut().meta.entry((sr, c)).or_default();
                    m.bold = true;
                    m.border = "top_bottom".to_owned();
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted Subtotal row {}", sr + 1);
            }
            "data.import_csv" => {
                if let Err(e) = self.check_sheet_protected() {
                    return Some(Err(e));
                }
                let path = match payload.get("path").and_then(Value::as_str) {
                    Some(raw) => match Self::validate_file_path(raw, &["csv", "tsv"]) {
                        Ok(p) => Some(p),
                        Err(e) => return Some(Err(e)),
                    },
                    None => rfd::FileDialog::new()
                        .add_filter("CSV/TSV", &["csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string()),
                };
                let Some(path) = path else {
                    return Some(Ok(CommandResultDto { ok: true, message: "Import cancelled".to_owned(), snapshot: self.snapshot(), data: None }));
                };
                if let Err(e) = self.import_csv_into_sheet(&path) {
                    return Some(Err(e));
                }
                msg = format!("Imported {}", path);
            }
            "data.sql_run" => {
                let query = payload
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                if query.is_empty() {
                    return Some(Err("SQL query is empty.".to_owned()));
                }
                let target_sheet = payload
                    .get("targetSheet")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("SQL")
                    .to_owned();
                let save_name = payload
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
                let save_flag = payload.get("save").and_then(Value::as_bool).unwrap_or(false);
                let overwrite = payload.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
                let is_saved_refresh = !save_name.is_empty()
                    && self
                        .sql_queries
                        .iter()
                        .any(|q| q.name.eq_ignore_ascii_case(&save_name) && q.target_sheet == target_sheet);
                if let Some(existing) = self.extras.get(&target_sheet) {
                    if existing.protected {
                        return Some(Err(format!(
                            "Target sheet '{}' is protected. Unprotect before running SQL.",
                            target_sheet
                        )));
                    }
                    if !existing.raw_cells.is_empty() && !overwrite && !is_saved_refresh {
                        return Some(Err(format!(
                            "Target sheet '{}' is not empty. Choose another targetSheet or pass overwrite: true.",
                            target_sheet
                        )));
                    }
                }

                let pkg = self.to_workbook_package();
                let base_dir = self
                    .file_path
                    .as_deref()
                    .filter(|p| !Self::is_unc_or_network_path(p))
                    .and_then(|p| Path::new(p).parent());
                let res = match legacy_formats::execute_sql_workbook(&pkg, &query, base_dir) {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e.to_string())),
                };

                self.push_undo();
                if !self.sheets_order.iter().any(|s| s == &target_sheet) {
                    self.sheets_order.push(target_sheet.clone());
                }
                let mut ex = self
                    .extras
                    .get(&target_sheet)
                    .cloned()
                    .unwrap_or_default();
                ex.raw_cells.clear();
                ex.meta.clear();
                for (c, col_name) in res.columns.iter().enumerate() {
                    ex.raw_cells.insert((0, c as u32), col_name.clone());
                    let m = CellMeta {
                        bold: true,
                        border: "bottom".to_owned(),
                        ..Default::default()
                    };
                    ex.meta.insert((0, c as u32), m);
                }
                for (r_idx, row) in res.rows.iter().enumerate() {
                    let r = (r_idx + 1) as u32;
                    for (c_idx, val) in row.iter().enumerate() {
                        let txt = cell_value_to_string(val);
                        if !txt.is_empty() {
                            ex.raw_cells.insert((r, c_idx as u32), txt);
                        }
                    }
                }
                self.extras.insert(target_sheet.clone(), ex);
                self.active_sheet = target_sheet.clone();
                self.active_row = 0;
                self.active_col = 0;
                self.sel_r0 = 0;
                self.sel_c0 = 0;
                self.sel_r1 = res.rows.len() as u32;
                self.sel_c1 = res.columns.len().saturating_sub(1) as u32;
                if save_flag && !save_name.is_empty() {
                    if let Some(existing) = self
                        .sql_queries
                        .iter_mut()
                        .find(|q| q.name.eq_ignore_ascii_case(&save_name))
                    {
                        existing.target_sheet = target_sheet.clone();
                        existing.query = query.clone();
                    } else {
                        self.sql_queries.push(SavedSqlQuery {
                            name: save_name,
                            target_sheet: target_sheet.clone(),
                            query: query.clone(),
                        });
                    }
                }
                self.dirty = true;
                self.recalc_all();
                *extra_data = Some(json!({
                    "sheet": target_sheet,
                    "rows": res.rows.len(),
                    "cols": res.columns.len(),
                    "columns": res.columns,
                }));
                msg = format!(
                    "SQL returned {} row(s) x {} col(s) -> {}",
                    res.rows.len(),
                    res.columns.len(),
                    target_sheet
                );
            }
            "data.sql_save" => {
                let name = payload
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
                let target_sheet = payload
                    .get("targetSheet")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("SQL")
                    .to_owned();
                let query = payload
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                if name.is_empty() {
                    return Some(Err("SQL query name is required.".to_owned()));
                }
                if query.is_empty() {
                    return Some(Err("SQL query text is required.".to_owned()));
                }
                self.push_undo();
                if let Some(existing) = self
                    .sql_queries
                    .iter_mut()
                    .find(|q| q.name.eq_ignore_ascii_case(&name))
                {
                    existing.name = name.clone();
                    existing.target_sheet = target_sheet;
                    existing.query = query;
                } else {
                    self.sql_queries.push(SavedSqlQuery {
                        name: name.clone(),
                        target_sheet,
                        query,
                    });
                }
                self.dirty = true;
                msg = format!("Saved SQL query '{}'", name);
            }
            "data.sql_delete" => {
                let name = payload
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if name.is_empty() {
                    return Some(Err("SQL query name is required.".to_owned()));
                }
                if !self.sql_queries.iter().any(|q| q.name.eq_ignore_ascii_case(name)) {
                    return Some(Err(format!("SQL query not found: '{}'", name)));
                }
                self.push_undo();
                self.sql_queries.retain(|q| !q.name.eq_ignore_ascii_case(name));
                self.dirty = true;
                msg = format!("Deleted SQL query '{}'", name);
            }
            _ => return None,
        }
        Some(self.finish_cmd(msg, extra_data.take()))
    }
}
