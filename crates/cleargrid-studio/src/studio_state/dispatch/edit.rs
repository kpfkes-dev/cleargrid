use super::super::*;

fn parse_bounded_coord(val: Option<&Value>, fallback: u32, limit: u32, label: &str) -> Result<u32, String> {
    let Some(v) = val else {
        return Ok(fallback);
    };
    if v.is_null() {
        return Ok(fallback);
    }
    let raw = v
        .as_u64()
        .ok_or_else(|| format!("Invalid {label} coordinate"))?;
    if raw >= limit as u64 {
        return Err(format!("{label} coordinate {raw} out of Excel bounds (0..{limit})"));
    }
    Ok(raw as u32)
}

fn shift_bounds_structural(
    b: (u32, u32, u32, u32),
    is_row: bool,
    at: u32,
    delta: i64,
) -> Option<(u32, u32, u32, u32)> {
    let (r0, c0, r1, c1) = b;
    if is_row {
        let lo = r0.min(r1);
        let hi = r0.max(r1);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            let max_r = MAX_EXCEL_ROWS - 1;
            if at <= lo {
                let nl = lo.checked_add(d)?;
                if nl > max_r {
                    return None;
                }
                (nl, hi.saturating_add(d).min(max_r))
            } else if at <= hi {
                (lo, hi.saturating_add(d).min(max_r))
            } else {
                (lo, hi)
            }
        } else {
            let d = (-delta) as u32;
            if at < lo {
                (lo.saturating_sub(d), hi.saturating_sub(d))
            } else if at <= hi {
                if lo == hi {
                    return None;
                }
                (lo, hi.saturating_sub(d).max(lo))
            } else {
                (lo, hi)
            }
        };
        Some((nlo, c0, nhi, c1))
    } else {
        let lo = c0.min(c1);
        let hi = c0.max(c1);
        let (nlo, nhi) = if delta > 0 {
            let d = delta as u32;
            let max_c = MAX_EXCEL_COLS - 1;
            if at <= lo {
                let nl = lo.checked_add(d)?;
                if nl > max_c {
                    return None;
                }
                (nl, hi.saturating_add(d).min(max_c))
            } else if at <= hi {
                (lo, hi.saturating_add(d).min(max_c))
            } else {
                (lo, hi)
            }
        } else {
            let d = (-delta) as u32;
            if at < lo {
                (lo.saturating_sub(d), hi.saturating_sub(d))
            } else if at <= hi {
                if lo == hi {
                    return None;
                }
                (lo, hi.saturating_sub(d).max(lo))
            } else {
                (lo, hi)
            }
        };
        Some((r0, nlo, r1, nhi))
    }
}

fn shift_single_coord_structural(
    r: u32,
    c: u32,
    is_row: bool,
    at: u32,
    delta: i64,
) -> Option<(u32, u32)> {
    if is_row {
        let nr = if delta > 0 && r >= at {
            let v = r.checked_add(delta as u32)?;
            (v < MAX_EXCEL_ROWS).then_some(v)?
        } else if delta < 0 && r == at {
            return None;
        } else if delta < 0 && r > at {
            r.saturating_sub((-delta) as u32)
        } else {
            r
        };
        Some((nr, c))
    } else {
        let nc = if delta > 0 && c >= at {
            let v = c.checked_add(delta as u32)?;
            (v < MAX_EXCEL_COLS).then_some(v)?
        } else if delta < 0 && c == at {
            return None;
        } else if delta < 0 && c > at {
            c.saturating_sub((-delta) as u32)
        } else {
            c
        };
        Some((r, nc))
    }
}

fn shift_coord_map<V>(
    map: &mut BTreeMap<CellCoord, V>,
    is_row: bool,
    at: u32,
    delta: i64,
    mut transform: impl FnMut(V) -> V,
) {
    *map = std::mem::take(map)
        .into_iter()
        .filter_map(|(coord, val)| {
            let (nr, nc) = shift_single_coord_structural(
                coord.row0().get(),
                coord.col0().get(),
                is_row,
                at,
                delta,
            )?;
            let r0 = Row0::new(nr).ok()?;
            let c0 = Col0::new(nc).ok()?;
            let ncoord = CellCoord::from_zero_based(r0, c0).ok()?;
            Some((ncoord, transform(val)))
        })
        .collect();
}

fn shift_index_map<V>(map: &mut BTreeMap<u32, V>, max_limit: u32, at: u32, delta: i64) {
    *map = std::mem::take(map)
        .into_iter()
        .filter_map(|(idx, val)| {
            let nidx = if delta > 0 && idx >= at {
                let v = idx.checked_add(delta as u32)?;
                (v < max_limit).then_some(v)?
            } else if delta < 0 && idx == at {
                return None;
            } else if delta < 0 && idx > at {
                idx.saturating_sub((-delta) as u32)
            } else {
                idx
            };
            Some((nidx, val))
        })
        .collect();
}

fn shift_index_set(set: &mut BTreeSet<u32>, max_limit: u32, at: u32, delta: i64) {
    *set = std::mem::take(set)
        .into_iter()
        .filter_map(|idx| {
            if delta > 0 && idx >= at {
                let v = idx.checked_add(delta as u32)?;
                (v < max_limit).then_some(v)
            } else if delta < 0 && idx == at {
                None
            } else if delta < 0 && idx > at {
                Some(idx.saturating_sub((-delta) as u32))
            } else {
                Some(idx)
            }
        })
        .collect();
}

fn shift_xml_ref_attr(xml: &str, is_row: bool, at: u32, delta: i64) -> String {
    let needle = "ref=\"";
    let Some(pos) = xml.find(needle) else {
        return xml.to_owned();
    };
    let val_start = pos + needle.len();
    let Some(rel_end) = xml[val_start..].find('"') else {
        return xml.to_owned();
    };
    let old_ref = &xml[val_start..val_start + rel_end];
    let Some(b) = parse_range(old_ref) else {
        return xml.to_owned();
    };
    let new_ref = match shift_bounds_structural(b, is_row, at, delta) {
        Some(nb) => range_a1(nb.0, nb.1, nb.2, nb.3),
        None => return xml.to_owned(),
    };
    let mut out = String::with_capacity(xml.len() + 8);
    out.push_str(&xml[..val_start]);
    out.push_str(&new_ref);
    out.push_str(&xml[val_start + rel_end..]);
    out
}

fn shift_sheet_metadata_structural(ex: &mut SheetExtra, is_row: bool, at: u32, delta: i64) {
    ex.merged = std::mem::take(&mut ex.merged)
        .into_iter()
        .filter_map(|b| shift_bounds_structural(b, is_row, at, delta))
        .collect();
    ex.filter_range = ex
        .filter_range
        .and_then(|b| shift_bounds_structural(b, is_row, at, delta));
    let mut dv_changed = false;
    ex.data_validations = std::mem::take(&mut ex.data_validations)
        .into_iter()
        .filter_map(|mut dv| {
            let Some(b) = parse_range(&dv.range) else {
                return Some(dv);
            };
            dv_changed = true;
            let nb = shift_bounds_structural(b, is_row, at, delta)?;
            dv.range = range_a1(nb.0, nb.1, nb.2, nb.3);
            Some(dv)
        })
        .collect();
    if dv_changed {
        ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations).map(Arc::new);
    }

    // Shift OOXML coordinate-keyed metadata
    shift_coord_map(Arc::make_mut(&mut ex.pkg_formula_xml), is_row, at, delta, |xml| {
        shift_xml_ref_attr(&xml, is_row, at, delta)
    });
    shift_coord_map(Arc::make_mut(&mut ex.pkg_rich_strings), is_row, at, delta, |v| v);
    shift_coord_map(Arc::make_mut(&mut ex.pkg_cell_cm), is_row, at, delta, |v| v);

    // Shift row / column properties, filters, and freeze panes
    if is_row {
        shift_index_set(&mut ex.hidden_rows, MAX_EXCEL_ROWS, at, delta);
        shift_index_map(&mut ex.row_heights, MAX_EXCEL_ROWS, at, delta);
        shift_index_map(&mut ex.pkg_row_heights_pt, MAX_EXCEL_ROWS + 1, at + 1, delta);
        if delta > 0 && at < ex.freeze_rows {
            ex.freeze_rows = ex.freeze_rows.saturating_add(delta as u32).min(MAX_EXCEL_ROWS);
        } else if delta < 0 && at < ex.freeze_rows {
            ex.freeze_rows = ex.freeze_rows.saturating_sub((-delta) as u32);
        }
    } else {
        shift_index_set(&mut ex.hidden_cols, MAX_EXCEL_COLS, at, delta);
        shift_index_map(&mut ex.col_widths, MAX_EXCEL_COLS, at, delta);
        shift_index_map(&mut ex.filter_hidden, MAX_EXCEL_COLS, at, delta);
        shift_index_map(&mut ex.filter_conditions, MAX_EXCEL_COLS, at, delta);
        if delta > 0 && at < ex.freeze_cols {
            ex.freeze_cols = ex.freeze_cols.saturating_add(delta as u32).min(MAX_EXCEL_COLS);
        } else if delta < 0 && at < ex.freeze_cols {
            ex.freeze_cols = ex.freeze_cols.saturating_sub((-delta) as u32);
        }
    }

    // Shift conditional formatting rules
    ex.cond_rules = std::mem::take(&mut ex.cond_rules)
        .into_iter()
        .filter_map(|mut cr| {
            let Some(b) = parse_range(&cr.range) else {
                return Some(cr);
            };
            let nb = shift_bounds_structural(b, is_row, at, delta)?;
            cr.range = range_a1(nb.0, nb.1, nb.2, nb.3);
            Some(cr)
        })
        .collect();

    // Shift chart ranges
    for ch in &mut ex.charts {
        if let Some(b) = parse_range(&ch.range)
            && let Some(nb) = shift_bounds_structural(b, is_row, at, delta) {
                let new_rng = range_a1(nb.0, nb.1, nb.2, nb.3);
                if ch.subtitle.contains(&ch.range) {
                    ch.subtitle = ch.subtitle.replace(&ch.range, &new_rng);
                }
                ch.range = new_rng;
            }
    }

    // Shift OOXML table definitions
    ex.pkg_tables = std::mem::take(&mut ex.pkg_tables)
        .into_iter()
        .filter_map(|mut tbl| {
            let (r0, r1) = tbl.range.row_bounds_0_inclusive();
            let (c0, c1) = tbl.range.col_bounds_0_inclusive();
            let (nr0, nc0, nr1, nc1) =
                shift_bounds_structural((r0.get(), c0.get(), r1.get(), c1.get()), is_row, at, delta)?;
            let sr = Row0::new(nr0).and_then(Row1::try_from).ok()?;
            let sc = Col0::new(nc0).and_then(Col1::try_from).ok()?;
            let er = Row0::new(nr1).and_then(Row1::try_from).ok()?;
            let ec = Col0::new(nc1).and_then(Col1::try_from).ok()?;
            tbl.range = CellRange1::new(sr, sc, er, ec);
            Some(tbl)
        })
        .collect();
}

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
                let r = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let c = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                if let Some(sh) = payload.get("sheet").and_then(Value::as_str)
                    && self.sheets_order.iter().any(|s| s == sh) {
                        self.active_sheet = sh.to_owned();
                    }
                let r2 = match parse_bounded_coord(payload.get("rowEnd"), r, MAX_EXCEL_ROWS, "rowEnd") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let c2 = match parse_bounded_coord(payload.get("colEnd"), c, MAX_EXCEL_COLS, "colEnd") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                self.active_row = r;
                self.active_col = c;
                self.sel_r0 = r.min(r2);
                self.sel_c0 = c.min(c2);
                self.sel_r1 = r.max(r2);
                self.sel_c1 = c.max(c2);
                msg = format!("Selected {}", range_a1(self.sel_r0, self.sel_c0, self.sel_r1, self.sel_c1));
            }
            "cell.set" => {
                let r = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let c = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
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
                let r = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let c = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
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
                let Some(frame) = self.undo_stack.pop_back() else {
                    return Some(Ok(CommandResultDto { ok: true, message: "Nothing to undo".to_owned(), snapshot: self.snapshot(), data: None }));
                };
                let redo_frame = self.capture_undo_frame();
                self.redo_stack.push_back(redo_frame);
                self.restore_undo_frame(frame);
                self.recalc_all();
                msg = "Undid last action".to_owned();
            }
            "home.redo" => {
                let Some(frame) = self.redo_stack.pop_back() else {
                    return Some(Ok(CommandResultDto { ok: true, message: "Nothing to redo".to_owned(), snapshot: self.snapshot(), data: None }));
                };
                let undo_frame = self.capture_undo_frame();
                self.undo_stack.push_back(undo_frame);
                self.restore_undo_frame(frame);
                self.recalc_all();
                msg = "Redid action".to_owned();
            }
            "home.copy" | "home.cut" => {
                const MAX_CLIPBOARD_CELLS: u64 = 250_000;
                let (r0, c0, r1, c1) = self.selection_bounds();
                let is_cut = cmd == "home.cut";
                let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                    .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
                if area > MAX_CLIPBOARD_CELLS {
                    return Some(Err(format!(
                        "Selection too large to {} ({area} cells; max {}).",
                        if is_cut { "cut" } else { "copy" },
                        MAX_CLIPBOARD_CELLS
                    )));
                }
                if is_cut {
                    if let Err(e) = self.check_not_protected() {
                        return Some(Err(e));
                    }
                    self.push_undo();
                }
                let mut buf = Vec::new();
                let mut tsv_lines = Vec::new();
                let sheet = self.active_sheet.clone();
                for r in r0..=r1 {
                    let mut row_cols = Vec::with_capacity((c1 - c0 + 1) as usize);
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
                            let ex = self.active_extra_mut();
                            ex.raw_cells.remove(&(r, c));
                            ex.meta.remove(&(r, c));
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
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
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
                let single_fill_preview = self.clipboard.len() == 1 && (sr1 > sr0 || sc1 > sc0);
                if single_fill_preview {
                    let area = u64::from(sr1.saturating_sub(sr0).saturating_add(1))
                        .saturating_mul(u64::from(sc1.saturating_sub(sc0).saturating_add(1)));
                    if area > 100_000 {
                        return Some(Err(format!(
                            "Selection too large to paste ({area} cells; max 100,000)."
                        )));
                    }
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
                if self.format_painter.is_some() {
                    if let Err(e) = self.check_not_protected() {
                        return Some(Err(e));
                    }
                    let fp = self.format_painter.take().unwrap();
                    self.push_undo();
                    self.apply_to_selection(|m| *m = fp.clone());
                    self.dirty = true;
                    msg = "Applied painted format".to_owned();
                } else {
                    let cur = self.active_extra().meta.get(&(self.active_row, self.active_col)).cloned().unwrap_or_default();
                    self.format_painter = Some(cur);
                    msg = "Format Painter active — select target cell and click again".to_owned();
                }
            }
            "home.insert_row" => {
                if let Err(e) = self.check_sheet_protected() {
                    return Some(Err(e));
                }
                let at = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                self.push_undo();
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter_map(|((r, c), v)| {
                        let nr = if r >= at { r.checked_add(1)? } else { r };
                        (nr < MAX_EXCEL_ROWS).then_some(((nr, c), v))
                    })
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter_map(|((r, c), v)| {
                        let nr = if r >= at { r.checked_add(1)? } else { r };
                        (nr < MAX_EXCEL_ROWS).then_some(((nr, c), v))
                    })
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                shift_sheet_metadata_structural(ex, true, at, 1);
                self.rewrite_formulas_structural(&active, true, at, 1);
                self.rewrite_named_ranges_structural(&active, true, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted row {}", at + 1);
            }
            "home.delete_row" => {
                if let Err(e) = self.check_sheet_protected() {
                    return Some(Err(e));
                }
                let at = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                self.push_undo();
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
                shift_sheet_metadata_structural(ex, true, at, -1);
                self.rewrite_formulas_structural(&active, true, at, -1);
                self.rewrite_named_ranges_structural(&active, true, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted row {}", at + 1);
            }
            "home.insert_col" => {
                if let Err(e) = self.check_sheet_protected() {
                    return Some(Err(e));
                }
                let at = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                self.push_undo();
                let active = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                let moved_raw: BTreeMap<_, _> = std::mem::take(&mut ex.raw_cells)
                    .into_iter()
                    .filter_map(|((r, c), v)| {
                        let nc = if c >= at { c.checked_add(1)? } else { c };
                        (nc < MAX_EXCEL_COLS).then_some(((r, nc), v))
                    })
                    .collect();
                let moved_meta: BTreeMap<_, _> = std::mem::take(&mut ex.meta)
                    .into_iter()
                    .filter_map(|((r, c), v)| {
                        let nc = if c >= at { c.checked_add(1)? } else { c };
                        (nc < MAX_EXCEL_COLS).then_some(((r, nc), v))
                    })
                    .collect();
                ex.raw_cells = moved_raw;
                ex.meta = moved_meta;
                shift_sheet_metadata_structural(ex, false, at, 1);
                self.rewrite_formulas_structural(&active, false, at, 1);
                self.rewrite_named_ranges_structural(&active, false, at, 1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted column {}", col_to_letters(at));
            }
            "home.delete_col" => {
                if let Err(e) = self.check_sheet_protected() {
                    return Some(Err(e));
                }
                let at = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                self.push_undo();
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
                shift_sheet_metadata_structural(ex, false, at, -1);
                self.rewrite_formulas_structural(&active, false, at, -1);
                self.rewrite_named_ranges_structural(&active, false, at, -1);
                self.dirty = true;
                self.recalc_all();
                msg = format!("Deleted column {}", col_to_letters(at));
            }
            "home.clear_all" | "home.clear_contents" | "home.clear_formats" => {
                if self.active_extra().protected {
                    return Some(Err("Sheet is protected. Unprotect before editing.".to_owned()));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let clear_contents = cmd != "home.clear_formats";
                let clear_formats = cmd != "home.clear_contents";
                let in_sel = |&(r, c): &(u32, u32)| r >= r0 && r <= r1 && c >= c0 && c <= c1;
                let has_raw = clear_contents && self.active_extra().raw_cells.keys().any(in_sel);
                let has_meta = clear_formats && self.active_extra().meta.keys().any(in_sel);
                let next_dv = if cmd == "home.clear_all" && !self.active_extra().data_validations.is_empty() {
                    let mut preview = self.active_extra().data_validations.clone();
                    clear_dv_for_bounds(&mut preview, r0, c0, r1, c1);
                    (preview != self.active_extra().data_validations).then_some(preview)
                } else {
                    None
                };
                if has_raw || has_meta || next_dv.is_some() {
                    self.push_undo();
                    let ex = self.active_extra_mut();
                    if has_raw {
                        ex.raw_cells.retain(|k, _| !in_sel(k));
                    }
                    if has_meta {
                        ex.meta.retain(|k, _| !in_sel(k));
                    }
                    if let Some(dv) = next_dv {
                        ex.data_validations = dv;
                        ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations).map(Arc::new);
                    }
                    self.dirty = true;
                    if has_raw {
                        self.recalc_all();
                    }
                }
                msg = format!("Cleared {}", range_a1(r0, c0, r1, c1));
            }
            "home.fill_series" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let sr0 = match parse_bounded_coord(payload.get("sr0"), self.sel_r0, MAX_EXCEL_ROWS, "sr0") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let sc0 = match parse_bounded_coord(payload.get("sc0"), self.sel_c0, MAX_EXCEL_COLS, "sc0") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let sr1 = match parse_bounded_coord(payload.get("sr1"), self.sel_r1, MAX_EXCEL_ROWS, "sr1") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let sc1 = match parse_bounded_coord(payload.get("sc1"), self.sel_c1, MAX_EXCEL_COLS, "sc1") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let tr0 = match parse_bounded_coord(payload.get("tr0"), sr0, MAX_EXCEL_ROWS, "tr0") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let tc0 = match parse_bounded_coord(payload.get("tc0"), sc0, MAX_EXCEL_COLS, "tc0") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let tr1 = match parse_bounded_coord(payload.get("tr1"), sr1, MAX_EXCEL_ROWS, "tr1") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let tc1 = match parse_bounded_coord(payload.get("tc1"), sc1, MAX_EXCEL_COLS, "tc1") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                // Normalise the target rectangle so it always contains the seed selection.
                let tr0 = tr0.min(sr0);
                let tc0 = tc0.min(sc0);
                let tr1 = tr1.max(sr1);
                let tc1 = tc1.max(sc1);
                let extends_up = tr0 < sr0;
                let extends_down = tr1 > sr1;
                let extends_left = tc0 < sc0;
                let extends_right = tc1 > sc1;
                if !(extends_up || extends_down || extends_left || extends_right) {
                    msg = "Nothing to fill".to_owned();
                } else {
                    let area = u64::from(tr1.saturating_sub(tr0).saturating_add(1))
                        .saturating_mul(u64::from(tc1.saturating_sub(tc0).saturating_add(1)));
                    if area > 100_000 {
                        return Some(Err(format!(
                            "Selection too large to fill ({area} cells; max 100,000)."
                        )));
                    }
                    self.push_undo();
                    // Vertical fill (series-aware) across the seed columns.
                    if extends_down {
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
                    }
                    if extends_up {
                        for c in sc0..=sc1 {
                            let seed_count = (sr1 - sr0 + 1) as usize;
                            let seeds: Vec<String> = (sr0..=sr1)
                                .map(|r| self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default())
                                .collect();
                            let nums: Vec<f64> = seeds.iter().filter_map(|s| s.trim().parse::<f64>().ok()).collect();
                            let is_linear = nums.len() == seed_count && seed_count >= 2;
                            let step = if is_linear { nums[1] - nums[0] } else { 0.0 };
                            for r in tr0..sr0 {
                                let val = if is_linear {
                                    let n = nums[0] + step * ((r as f64) - (sr0 as f64));
                                    if (n - n.round()).abs() < 1e-12 { format!("{}", n.round() as i64) } else { format!("{n}") }
                                } else {
                                    let above = (sr0 - 1 - r) as usize;
                                    let idx = seed_count - 1 - (above % seed_count);
                                    let src = &seeds[idx];
                                    if src.starts_with('=') {
                                        shift_formula_refs(src, (r as i64) - ((sr0 + idx as u32) as i64), 0)
                                    } else {
                                        src.clone()
                                    }
                                };
                                self.active_extra_mut().raw_cells.insert((r, c), val);
                            }
                        }
                    }
                    // Horizontal fill across all target rows (including corners).
                    if extends_right {
                        for r in tr0..=tr1 {
                            let src = self.active_extra().raw_cells.get(&(r, sc1)).cloned().unwrap_or_default();
                            for c in (sc1 + 1)..=tc1 {
                                let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c - sc1) as i64) } else { src.clone() };
                                self.active_extra_mut().raw_cells.insert((r, c), v);
                            }
                        }
                    }
                    if extends_left {
                        for r in tr0..=tr1 {
                            let src = self.active_extra().raw_cells.get(&(r, sc0)).cloned().unwrap_or_default();
                            for c in tc0..sc0 {
                                let v = if src.starts_with('=') { shift_formula_refs(&src, 0, (c as i64) - (sc0 as i64)) } else { src.clone() };
                                self.active_extra_mut().raw_cells.insert((r, c), v);
                            }
                        }
                    }
                    self.sel_r0 = tr0;
                    self.sel_c0 = tc0;
                    self.sel_r1 = tr1;
                    self.sel_c1 = tc1;
                    self.dirty = true;
                    self.recalc_all();
                    msg = if extends_up || extends_down {
                        format!("Filled series {}", range_a1(tr0, tc0, tr1, tc1))
                    } else if extends_left {
                        format!("Filled left {}", range_a1(tr0, tc0, tr1, tc1))
                    } else {
                        format!("Filled right {}", range_a1(tr0, tc0, tr1, tc1))
                    };
                }
            }
            "home.fill_down" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                if r1 > r0 {
                    let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                        .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
                    if area > 100_000 {
                        return Some(Err(format!(
                            "Selection too large to fill down ({area} cells; max 100,000)."
                        )));
                    }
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
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                if c1 > c0 {
                    let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                        .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
                    if area > 100_000 {
                        return Some(Err(format!(
                            "Selection too large to fill right ({area} cells; max 100,000)."
                        )));
                    }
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
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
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
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let col = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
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
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let col = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let w = payload.get("width").and_then(Value::as_u64).unwrap_or(DEFAULT_COL_W as u64).clamp(40, 480) as u32;
                if self.active_extra().col_widths.get(&col).copied() != Some(w) {
                    self.push_undo();
                    self.active_extra_mut().col_widths.insert(col, w);
                    self.dirty = true;
                }
                msg = format!("Column {} width {}px", col_to_letters(col), w);
            }
            "home.set_row_height" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let row = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                let h = payload.get("height").and_then(Value::as_u64).unwrap_or(DEFAULT_ROW_H as u64).clamp(16, 160) as u32;
                if self.active_extra().row_heights.get(&row).copied() != Some(h) {
                    self.push_undo();
                    self.active_extra_mut().row_heights.insert(row, h);
                    self.dirty = true;
                }
                msg = format!("Row {} height {}px", row + 1, h);
            }
            "home.hide_row" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let row = match parse_bounded_coord(payload.get("row"), self.active_row, MAX_EXCEL_ROWS, "row") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                if !self.active_extra().hidden_rows.contains(&row) {
                    self.push_undo();
                    self.active_extra_mut().hidden_rows.insert(row);
                    self.dirty = true;
                    self.recalc_all();
                }
                msg = format!("Row {} hidden", row + 1);
            }
            "home.hide_col" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let col = match parse_bounded_coord(payload.get("col"), self.active_col, MAX_EXCEL_COLS, "col") {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e)),
                };
                if !self.active_extra().hidden_cols.contains(&col) {
                    self.push_undo();
                    self.active_extra_mut().hidden_cols.insert(col);
                    self.dirty = true;
                }
                msg = format!("Column {} hidden", col_to_letters(col));
            }
            _ => return None,
        }
        Some(self.finish_cmd(msg, None))
    }
}
