use super::super::*;

impl StudioState {
    pub(super) fn dispatch_edit(
        &mut self,
        cmd: &str,
        payload: &Value,
        _extra_data: &mut Option<Value>,
    ) -> Option<Result<CommandResultDto, String>> {
        let msg: String;
        match cmd {
            "cell.select" => {
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                if let Some(sh) = payload.get("sheet").and_then(Value::as_str) {
                    if self.sheets_order.iter().any(|s| s == sh) {
                        self.active_sheet = sh.to_owned();
                    }
                }
                let r2 = payload.get("rowEnd").and_then(Value::as_u64).unwrap_or(r as u64) as u32;
                let c2 = payload.get("colEnd").and_then(Value::as_u64).unwrap_or(c as u64) as u32;
                self.active_row = r;
                self.active_col = c;
                self.sel_r0 = r.min(r2);
                self.sel_c0 = c.min(c2);
                self.sel_r1 = r.max(r2);
                self.sel_c1 = c.max(c2);
                msg = format!("Selected {}", range_a1(self.sel_r0, self.sel_c0, self.sel_r1, self.sel_c1));
            }
            "cell.set" => {
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let is_locked = self.active_extra().meta.get(&(r, c)).map(|m| m.locked).unwrap_or(true);
                if self.active_extra().protected && is_locked {
                    return Some(Err("Sheet is protected. Unprotect before editing.".to_owned()));
                }
                let val = payload.get("value").and_then(Value::as_str).unwrap_or("").to_owned();
                let prev = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                let bypass = payload.get("bypassValidation").and_then(Value::as_bool).unwrap_or(false);
                if !bypass && prev != val {
                    let sheet = self.active_sheet.clone();
                    if let Err((rule, reason)) = self.validate_cell_value(&sheet, r, c, &val) {
                        return Some(Ok(CommandResultDto {
                            ok: false,
                            message: reason.clone(),
                            snapshot: self.snapshot(),
                            data: Some(json!({
                                "validationError": {
                                    "row": r,
                                    "col": c,
                                    "addr": addr_a1(r, c),
                                    "attempted": val,
                                    "previous": prev,
                                    "rule": rule,
                                    "message": reason,
                                }
                            })),
                        }));
                    }
                }
                if prev != val {
                    self.push_undo();
                    if val.is_empty() {
                        self.active_extra_mut().raw_cells.remove(&(r, c));
                    } else {
                        self.active_extra_mut().raw_cells.insert((r, c), val.clone());
                    }
                    self.dirty = true;
                    if self.settings.calc_mode != "manual" {
                        self.recalc_all();
                    }
                    msg = format!("Updated {} to {}", addr_a1(r, c), if val.is_empty() { "(empty)" } else { &val });
                } else {
                    msg = "No change".to_owned();
                }
            }
            "cell.toggle_checkbox" => {
                if self.active_extra().protected {
                    return Some(Err("Sheet is protected.".to_owned()));
                }
                let r = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let c = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                let next = !m.checkbox.unwrap_or(false);
                m.checkbox = Some(next);
                self.active_extra_mut().raw_cells.insert((r, c), if next { "TRUE" } else { "FALSE" }.to_owned());
                self.dirty = true;
                self.recalc_all();
                msg = format!("Checkbox {} = {}", addr_a1(r, c), next);
            }
            "home.undo" => {
                let Some(frame) = self.undo_stack.pop() else {
                    return Some(Ok(CommandResultDto { ok: true, message: "Nothing to undo".to_owned(), snapshot: self.snapshot(), data: None }));
                };
                self.redo_stack.push(UndoFrame {
                    sheets_order: self.sheets_order.clone(),
                    active_sheet: self.active_sheet.clone(),
                    extras: self.extras.clone(),
                    named_ranges: self.named_ranges.clone(),
                });
                self.sheets_order = frame.sheets_order;
                self.active_sheet = frame.active_sheet;
                self.extras = frame.extras;
                self.named_ranges = frame.named_ranges;
                self.recalc_all();
                self.dirty = true;
                msg = "Undid last action".to_owned();
            }
            "home.redo" => {
                let Some(frame) = self.redo_stack.pop() else {
                    return Some(Ok(CommandResultDto { ok: true, message: "Nothing to redo".to_owned(), snapshot: self.snapshot(), data: None }));
                };
                self.undo_stack.push(UndoFrame {
                    sheets_order: self.sheets_order.clone(),
                    active_sheet: self.active_sheet.clone(),
                    extras: self.extras.clone(),
                    named_ranges: self.named_ranges.clone(),
                });
                self.sheets_order = frame.sheets_order;
                self.active_sheet = frame.active_sheet;
                self.extras = frame.extras;
                self.named_ranges = frame.named_ranges;
                self.recalc_all();
                self.dirty = true;
                msg = "Redid action".to_owned();
            }
            "home.copy" | "home.cut" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let is_cut = cmd == "home.cut";
                if is_cut {
                    self.push_undo();
                }
                let mut buf = Vec::new();
                let mut tsv_lines = Vec::new();
                let sheet = self.active_sheet.clone();
                for r in r0..=r1 {
                    let mut row_cols = Vec::new();
                    for c in c0..=c1 {
                        let raw = self.extras.get(&sheet).and_then(|e| e.raw_cells.get(&(r, c))).cloned().unwrap_or_default();
                        let (display, _, _, _) = self.format_display(&sheet, (r, c));
                        let num_val = match self.calc_cache.get(&sheet).and_then(|m| m.get(&(r, c))) {
                            Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
                            _ => None,
                        };
                        let source_col_w = self.extras.get(&sheet).and_then(|e| e.col_widths.get(&c).copied());
                        let meta = self.extras.get(&sheet).and_then(|e| e.meta.get(&(r, c))).cloned().unwrap_or_default();
                        row_cols.push(display.replace(['\t', '\r', '\n'], " "));
                        buf.push(ClipboardCell {
                            dr: r - r0,
                            dc: c - c0,
                            raw,
                            display,
                            num_val,
                            source_sheet: sheet.clone(),
                            source_r: r,
                            source_c: c,
                            source_col_w,
                            meta,
                        });
                        if is_cut {
                            self.active_extra_mut().raw_cells.remove(&(r, c));
                        }
                    }
                    tsv_lines.push(row_cols.join("\t"));
                }
                let tsv = tsv_lines.join("\n");
                self.clipboard = buf;
                self.clip_origin = (r0, c0);
                self.clip_is_cut = is_cut;
                self.clip_tsv = tsv.clone();
                if is_cut {
                    self.dirty = true;
                    self.recalc_all();
                }
                msg = format!("{} {}", if is_cut { "Cut" } else { "Copied" }, range_a1(r0, c0, r1, c1));
                return Some(Ok(CommandResultDto {
                    ok: true,
                    message: msg,
                    snapshot: self.snapshot(),
                    data: Some(json!({ "tsv": tsv })),
                }));
            }
            "home.paste"
            | "home.paste_values"
            | "home.paste_values_numfmt"
            | "home.paste_values_source_fmt"
            | "home.paste_formulas"
            | "home.paste_formulas_numfmt"
            | "home.paste_keep_source_fmt"
            | "home.paste_no_borders"
            | "home.paste_keep_col_widths"
            | "home.paste_format"
            | "home.paste_link"
            | "home.paste_transpose" => {
                let (tr, tc) = (self.active_row, self.active_col);
                let (sr0, sc0, sr1, sc1) = self.selection_bounds();
                let skip_blanks = payload.get("skipBlanks").and_then(Value::as_bool).unwrap_or(false);
                let operation = payload.get("operation").and_then(Value::as_str).unwrap_or("none");
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or(cmd);
                let transpose = mode == "home.paste_transpose" || mode == "transpose" || payload.get("transpose").and_then(Value::as_bool).unwrap_or(false);
                if let Some(ext_raw) = payload.get("externalText").and_then(Value::as_str) {
                    let norm = ext_raw.replace("\r\n", "\n").replace('\r', "\n");
                    let norm = norm.strip_suffix('\n').unwrap_or(&norm);
                    let use_internal = !self.clipboard.is_empty() && norm == self.clip_tsv;
                    if !use_internal && !norm.is_empty() {
                        let rows = parse_delimited(norm, '\t');
                        if let Some(spill_map) = self.spill_origins.get(&self.active_sheet) {
                            for (dr, cols) in rows.iter().enumerate() {
                                for (dc, val) in cols.iter().enumerate() {
                                    if skip_blanks && val.is_empty() {
                                        continue;
                                    }
                                    let (nr, nc) = if transpose {
                                        (tr + dc as u32, tc + dr as u32)
                                    } else {
                                        (tr + dr as u32, tc + dc as u32)
                                    };
                                    if let Some(&(or, oc)) = spill_map.get(&(nr, nc)) {
                                        return Some(Err(format!(
                                            "Cannot paste over spilled cell {} (from {})",
                                            addr_a1(nr, nc),
                                            addr_a1(or, oc)
                                        )));
                                    }
                                }
                            }
                        }
                        self.push_undo();
                        let mut pasted_cells = 0usize;
                        for (dr, cols) in rows.iter().enumerate() {
                            for (dc, val) in cols.iter().enumerate() {
                                if skip_blanks && val.is_empty() {
                                    continue;
                                }
                                let (nr, nc) = if transpose {
                                    (tr + dc as u32, tc + dr as u32)
                                } else {
                                    (tr + dr as u32, tc + dc as u32)
                                };
                                if val.is_empty() {
                                    self.active_extra_mut().raw_cells.remove(&(nr, nc));
                                } else {
                                    self.active_extra_mut().raw_cells.insert((nr, nc), val.clone());
                                }
                                pasted_cells += 1;
                            }
                        }
                        self.clip_is_cut = false;
                        self.dirty = true;
                        self.recalc_all();
                        return Some(Ok(CommandResultDto {
                            ok: true,
                            message: format!("Pasted {} cell(s) from OS clipboard at {}", pasted_cells, addr_a1(tr, tc)),
                            snapshot: self.snapshot(),
                            data: None,
                        }));
                    }
                }
                if self.clipboard.is_empty() {
                    return Some(Ok(CommandResultDto { ok: true, message: "Clipboard is empty".to_owned(), snapshot: self.snapshot(), data: None }));
                }
                self.push_undo();
                let items = self.clipboard.clone();
                let is_cut = self.clip_is_cut;
                let active_sheet = self.active_sheet.clone();
                let origin = self.clip_origin;
                // Replicate single copied cell across an entire multi-cell selection with relative ref shift.
                let targets: Vec<(&ClipboardCell, u32, u32)> = if items.len() == 1 && (sr1 > sr0 || sc1 > sc0) {
                    let single = &items[0];
                    let mut list = Vec::new();
                    for nr in sr0..=sr1 {
                        for nc in sc0..=sc1 {
                            list.push((single, nr, nc));
                        }
                    }
                    list
                } else {
                    items
                        .iter()
                        .map(|item| {
                            let (nr, nc) = if transpose {
                                (tr + item.dc, tc + item.dr)
                            } else {
                                (tr + item.dr, tc + item.dc)
                            };
                            (item, nr, nc)
                        })
                        .collect()
                };
                let norm_mode = match mode {
                    "home.paste_values" | "values" => "values",
                    "home.paste_values_numfmt" | "values_numfmt" => "values_numfmt",
                    "home.paste_values_source_fmt" | "values_source_fmt" => "values_source_fmt",
                    "home.paste_formulas" | "formulas" => "formulas",
                    "home.paste_formulas_numfmt" | "formulas_numfmt" => "formulas_numfmt",
                    "home.paste_keep_source_fmt" | "keep_source_fmt" => "keep_source_fmt",
                    "home.paste_no_borders" | "no_borders" => "no_borders",
                    "home.paste_keep_col_widths" | "keep_col_widths" => "keep_col_widths",
                    "home.paste_format" | "format" => "format",
                    "home.paste_link" | "link" => "link",
                    _ => "all",
                };
                let single_fill = items.len() == 1 && (sr1 > sr0 || sc1 > sc0);
                for (item, nr, nc) in targets {
                    if skip_blanks && item.raw.is_empty() {
                        continue;
                    }
                    let (drow, dcol) = if single_fill {
                        (nr as i64 - origin.0 as i64, nc as i64 - origin.1 as i64)
                    } else {
                        (tr as i64 - origin.0 as i64, tc as i64 - origin.1 as i64)
                    };
                    let val_str = || -> String {
                        if let Some(n) = item.num_val {
                            format_plain_number(n)
                        } else {
                            item.display.clone()
                        }
                    };
                    let formula_str = || -> String {
                        if !is_cut && item.raw.starts_with('=') {
                            shift_formula_refs(&item.raw, drow, dcol)
                        } else {
                            item.raw.clone()
                        }
                    };
                    let apply_op = |state: &StudioState, nr: u32, nc: u32, src_num: Option<f64>| -> Option<String> {
                        if operation == "none" {
                            return None;
                        }
                        let s = src_num?;
                        let dst = match state.calc_cache.get(&active_sheet).and_then(|m| m.get(&(nr, nc))) {
                            Some(CellValue::Number(n)) if n.is_finite() => *n,
                            _ => state
                                .extras
                                .get(&active_sheet)
                                .and_then(|e| e.raw_cells.get(&(nr, nc)))
                                .and_then(|r| parse_numeric_text(r))
                                .unwrap_or(0.0),
                        };
                        let out = match operation {
                            "add" => dst + s,
                            "sub" => dst - s,
                            "mul" => dst * s,
                            "div" => {
                                if s.abs() < 1e-15 {
                                    return Some("#DIV/0!".to_owned());
                                }
                                dst / s
                            }
                            _ => return None,
                        };
                        Some(format_plain_number(out))
                    };
                    let write_raw = |st: &mut StudioState, r: u32, c: u32, val: String| {
                        if val.is_empty() {
                            st.active_extra_mut().raw_cells.remove(&(r, c));
                        } else {
                            st.active_extra_mut().raw_cells.insert((r, c), val);
                        }
                    };
                    match norm_mode {
                        "values" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(val_str);
                            write_raw(self, nr, nc, val);
                        }
                        "values_numfmt" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(val_str);
                            write_raw(self, nr, nc, val);
                            let m = self.active_extra_mut().meta.entry((nr, nc)).or_default();
                            m.num_fmt = item.meta.num_fmt.clone();
                            m.custom_fmt = item.meta.custom_fmt.clone();
                        }
                        "values_source_fmt" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(val_str);
                            write_raw(self, nr, nc, val);
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                        }
                        "format" => {
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                        }
                        "formulas" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(formula_str);
                            write_raw(self, nr, nc, val);
                        }
                        "formulas_numfmt" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(formula_str);
                            write_raw(self, nr, nc, val);
                            let m = self.active_extra_mut().meta.entry((nr, nc)).or_default();
                            m.num_fmt = item.meta.num_fmt.clone();
                            m.custom_fmt = item.meta.custom_fmt.clone();
                        }
                        "no_borders" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(formula_str);
                            write_raw(self, nr, nc, val);
                            let mut m = item.meta.clone();
                            m.border = "none".to_owned();
                            self.active_extra_mut().meta.insert((nr, nc), m);
                        }
                        "keep_col_widths" => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(formula_str);
                            write_raw(self, nr, nc, val);
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                            if let Some(w) = item.source_col_w {
                                self.active_extra_mut().col_widths.insert(nc, w);
                            }
                        }
                        "link" => {
                            let src_ref = addr_a1(item.source_r, item.source_c);
                            let formula = if item.source_sheet != active_sheet {
                                let sn = if item.source_sheet.contains(' ') {
                                    format!("'{}'", item.source_sheet.replace('\'', "''"))
                                } else {
                                    item.source_sheet.clone()
                                };
                                format!("={sn}!{src_ref}")
                            } else {
                                format!("={src_ref}")
                            };
                            write_raw(self, nr, nc, formula);
                        }
                        _ => {
                            let val = apply_op(self, nr, nc, item.num_val).unwrap_or_else(formula_str);
                            write_raw(self, nr, nc, val);
                            self.active_extra_mut().meta.insert((nr, nc), item.meta.clone());
                        }
                    }
                }
                self.clip_is_cut = false;
                self.dirty = true;
                self.recalc_all();
                msg = format!("Pasted at {}", addr_a1(tr, tc));
            }
            "home.format_painter" => {
                if let Some(fp) = self.format_painter.take() {
                    self.push_undo();
                    self.apply_to_selection(|m| *m = fp.clone());
                    self.dirty = true;
                    msg = "Applied painted format".to_owned();
                } else {
                    let cur = self.active_extra().meta.get(&(self.active_row, self.active_col)).cloned().unwrap_or_default();
                    self.format_painter = Some(cur);
                    msg = "Format Painter active вЂ” select target cell and click again".to_owned();
                }
            }
            "home.insert_row" => {
                self.push_undo();
                let at = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .map(|((r, c), v)| ((if r >= at { r + 1 } else { r }, c), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .map(|((r, c), v)| ((if r >= at { r + 1 } else { r }, c), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, true, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted row {}", at + 1);
            }
            "home.delete_row" => {
                self.push_undo();
                let at = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter(|((r, _), _)| *r != at)
                    .map(|((r, c), v)| ((if r > at { r - 1 } else { r }, c), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter(|((r, _), _)| *r != at)
                    .map(|((r, c), v)| ((if r > at { r - 1 } else { r }, c), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, true, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted row {}", at + 1);
            }
            "home.insert_col" => {
                self.push_undo();
                let at = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .map(|((r, c), v)| ((r, if c >= at { c + 1 } else { c }), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .map(|((r, c), v)| ((r, if c >= at { c + 1 } else { c }), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, false, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted column {}", col_to_letters(at));
            }
            "home.delete_col" => {
                self.push_undo();
                let at = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter(|((_, c), _)| *c != at)
                    .map(|((r, c), v)| ((r, if c > at { c - 1 } else { c }), v))
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter(|((_, c), _)| *c != at)
                    .map(|((r, c), v)| ((r, if c > at { c - 1 } else { c }), v))
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                self.rewrite_formulas_structural(&active, false, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted column {}", col_to_letters(at));
            }
            "home.clear_all" | "home.clear_contents" | "home.clear_formats" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.push_undo();
                let ex = self.active_extra_mut();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        if cmd != "home.clear_formats" {
                            ex.raw_cells.remove(&(r, c));
                        }
                        if cmd != "home.clear_contents" {
                            ex.meta.remove(&(r, c));
                        }
                    }
                }
                if cmd == "home.clear_all" {
                    clear_dv_for_bounds(&mut ex.data_validations, r0, c0, r1, c1);
                    ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations);
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Cleared {}", range_a1(r0, c0, r1, c1));
            }
            "home.fill_series" => {
                let sr0 = payload.get("sr0").and_then(Value::as_u64).unwrap_or(self.sel_r0 as u64) as u32;
                let sc0 = payload.get("sc0").and_then(Value::as_u64).unwrap_or(self.sel_c0 as u64) as u32;
                let sr1 = payload.get("sr1").and_then(Value::as_u64).unwrap_or(self.sel_r1 as u64) as u32;
                let sc1 = payload.get("sc1").and_then(Value::as_u64).unwrap_or(self.sel_c1 as u64) as u32;
                let tr1 = payload.get("tr1").and_then(Value::as_u64).unwrap_or(sr1 as u64) as u32;
                let tc1 = payload.get("tc1").and_then(Value::as_u64).unwrap_or(sc1 as u64) as u32;
                if tr1 > sr1 {
                    self.push_undo();
                    for c in sc0..=sc1 {
                        let seed_count = (sr1 - sr0 + 1) as usize;
                        let seeds: Vec<String> = (sr0..=sr1)
                            .map(|r| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                            .collect();
                        let nums: Vec<f64> = seeds.iter().filter_map(|s| s.trim().parse::<f64>().ok()).collect();
                        let is_linear = nums.len() == seed_count && seed_count >= 2;
                        let step = if is_linear { nums[1] - nums[0] } else { 0.0 };
                        for r in (sr1 + 1)..=tr1 {
                            let val = if is_linear {
                                let n = nums[nums.len() - 1] + step * ((r - sr1) as f64);
                                if (n - n.round()).abs() < 1e-12 { format!("{}", n.round() as i64) } else { format!("{n}") }
                            } else {
                                let idx = ((r - sr1 - 1) as usize) % seed_count;
                                let src = &seeds[idx];
                                if src.starts_with('=') {
                                    shift_formula_refs(src, (r - (sr0 + idx as u32)) as i64, 0)
                                } else {
                                    src.clone()
                                }
                            };
                            self.active_extra_mut().raw_cells.insert((r, c), val);
                        }
                    }
                    self.sel_r0 = sr0;
                    self.sel_c0 = sc0;
                    self.sel_r1 = tr1;
                    self.sel_c1 = sc1;
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled series {}", range_a1(sr0, sc0, tr1, sc1));
                } else if tc1 > sc1 {
                    self.push_undo();
                    for r in sr0..=sr1 {
                        let src = self.active_extra().raw_cells.get(&(r, sc1)).cloned().unwrap_or_default();
                        for c in (sc1 + 1)..=tc1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c - sc1) as i64) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.sel_r0 = sr0;
                    self.sel_c0 = sc0;
                    self.sel_r1 = sr1;
                    self.sel_c1 = tc1;
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled right {}", range_a1(sr0, sc0, sr1, tc1));
                } else {
                    msg = "Nothing to fill".to_owned();
                }
            }
            "home.fill_down" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                if r1 > r0 {
                    self.push_undo();
                    for c in c0..=c1 {
                        let src = self.active_extra().raw_cells.get(&(r0, c)).cloned().unwrap_or_default();
                        for r in (r0 + 1)..=r1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, (r - r0) as i64, 0) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled down {}", range_a1(r0, c0, r1, c1));
                } else {
                    msg = "Select at least 2 rows to fill down".to_owned();
                }
            }
            "home.fill_right" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                if c1 > c0 {
                    self.push_undo();
                    for r in r0..=r1 {
                        let src = self.active_extra().raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                        for c in (c0 + 1)..=c1 {
                            let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c - c0) as i64) } else { src.clone() };
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Filled right {}", range_a1(r0, c0, r1, c1));
                } else {
                    msg = "Select at least 2 columns to fill right".to_owned();
                }
            }
            "home.autosum" => {
                let func = payload.get("func").and_then(Value::as_str).unwrap_or("SUM").to_ascii_uppercase();
                let (r0, c0, r1, _c1) = self.selection_bounds();
                self.push_undo();
                let (tr, tc, formula) = if r1 > r0 {
                    (r1 + 1, c0, format!("={}({}:{})", func, addr_a1(r0, c0), addr_a1(r1, c0)))
                } else if r0 > 0 {
                    let mut start = r0 - 1;
                    while start > 0 && self.active_extra().raw_cells.contains_key(&(start - 1, c0)) {
                        start -= 1;
                    }
                    (r0, c0, format!("={}({}:{})", func, addr_a1(start, c0), addr_a1(r0 - 1, c0)))
                } else {
                    (r0, c0, format!("={}(0)", func))
                };
                self.active_extra_mut().raw_cells.insert((tr, tc), formula.clone());
                self.active_row = tr;
                self.active_col = tc;
                self.sel_r0 = tr;
                self.sel_c0 = tc;
                self.sel_r1 = tr;
                self.sel_c1 = tc;
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted {} in {}", formula, addr_a1(tr, tc));
            }
            "home.autofit_col" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let sheet = self.active_sheet.clone();
                let rows: Vec<u32> = self.active_extra().raw_cells.keys().filter(|(_, c)| *c == col).map(|(r, _)| *r).collect();
                let mut max_len = 6usize;
                for r in rows {
                    let (disp, _, _, _) = self.format_display(&sheet, (r, col));
                    max_len = max_len.max(disp.chars().count());
                }
                let width = ((max_len as u32) * 7 + 28).clamp(56, 360);
                self.push_undo();
                self.active_extra_mut().col_widths.insert(col, width);
                self.dirty = true;
                msg = format!("AutoFit column {} to {}px", col_to_letters(col), width);
            }
            "home.set_col_width" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let w = payload.get("width").and_then(Value::as_u64).unwrap_or(DEFAULT_COL_W as u64).clamp(40, 480) as u32;
                self.push_undo();
                self.active_extra_mut().col_widths.insert(col, w);
                self.dirty = true;
                msg = format!("Column {} width {}px", col_to_letters(col), w);
            }
            "home.set_row_height" => {
                let row = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let h = payload.get("height").and_then(Value::as_u64).unwrap_or(DEFAULT_ROW_H as u64).clamp(16, 160) as u32;
                self.push_undo();
                self.active_extra_mut().row_heights.insert(row, h);
                self.dirty = true;
                msg = format!("Row {} height {}px", row + 1, h);
            }
            "home.hide_row" => {
                let row = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                self.push_undo();
                self.active_extra_mut().hidden_rows.insert(row);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Row {} hidden", row + 1);
            }
            "home.hide_col" => {
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                self.push_undo();
                self.active_extra_mut().hidden_cols.insert(col);
                self.dirty = true;
                msg = format!("Column {} hidden", col_to_letters(col));
            }
            _ => return None,
        }
        Some(self.finish_cmd(msg, None))
    }
}
