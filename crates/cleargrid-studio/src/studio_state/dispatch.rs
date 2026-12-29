use super::*;

impl StudioState {
    pub fn dispatch(&mut self, cmd: &str, payload: Value) -> Result<CommandResultDto, String> {
        let mut extra_data: Option<Value> = None;
        let msg: String;

        if self.settings.macro_recording
            && !matches!(
                cmd,
                "automate.record_toggle" | "automate.replay" | "automate.clear" | "cell.select"
            )
        {
            self.settings.recorded_steps.push(format!("{} {}", cmd, payload));
        }

        match cmd {
            // === NAVIGATION / EDITING ===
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
                    return Err("Sheet is protected. Unprotect before editing.".to_owned());
                }
                let val = payload.get("value").and_then(Value::as_str).unwrap_or("").to_owned();
                let prev = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                let bypass = payload.get("bypassValidation").and_then(Value::as_bool).unwrap_or(false);
                if !bypass && prev != val {
                    let sheet = self.active_sheet.clone();
                    if let Err((rule, reason)) = self.validate_cell_value(&sheet, r, c, &val) {
                        return Ok(CommandResultDto {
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
                        });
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
                    return Err("Sheet is protected.".to_owned());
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

            // === FILE / BACKSTAGE ===
            "file.new_blank" | "file.new_budget" | "file.new_tracker" | "file.new_schedule" => {
                self.create_from_template(cmd);
                msg = format!("Created {}", self.file_name);
            }
            "file.open" => {
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .add_filter("Spreadsheets", &["xlsx", "cgrid", "csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Open cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.open_path(&path)?;
                msg = format!("Opened {}", self.file_name);
            }
            "file.save" => {
                let path = payload
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| self.file_path.clone())
                    .or_else(|| {
                        rfd::FileDialog::new()
                            .set_file_name(&self.file_name)
                            .add_filter("Excel Workbook", &["xlsx"])
                            .add_filter("ClearGrid Native", &["cgrid"])
                            .save_file()
                            .map(|p| p.to_string_lossy().to_string())
                    });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Save cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.save_path(&path)?;
                msg = format!("Saved {}", self.file_name);
            }
            "file.save_as" | "file.export_xlsx" | "file.export_cgrid" | "file.export_csv" | "file.export_tsv" => {
                let ext = match cmd {
                    "file.export_cgrid" => "cgrid",
                    "file.export_csv" => "csv",
                    "file.export_tsv" => "tsv",
                    _ => "xlsx",
                };
                let stem = self.file_name.split('.').next().unwrap_or("ClearGrid_Workbook");
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .set_file_name(&format!("{}.{}", stem, ext))
                        .add_filter(ext.to_uppercase(), &[ext])
                        .save_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto {
                        ok: true,
                        message: "Export cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    });
                };
                self.save_path(&path)?;
                extra_data = Some(json!({ "path": path }));
                msg = format!("Exported {}", path);
            }
            "file.print" => {
                extra_data = Some(json!({
                    "orientation": self.settings.page_orientation,
                    "size": self.settings.page_size,
                    "margins": self.settings.page_margins,
                    "scale": self.settings.page_scale,
                    "header": self.settings.header_text,
                    "footer": self.settings.footer_text,
                }));
                msg = "Print preview ready".to_owned();
            }
            "file.toggle_autosave" => {
                self.settings.autosave = !self.settings.autosave;
                self.persist_settings();
                msg = format!("AutoSave {}", if self.settings.autosave { "ON" } else { "OFF" });
            }
            "file.pin_recent" => {
                let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
                if let Some(rf) = self.recent_files.iter_mut().find(|r| r.path == path || r.name == path) {
                    rf.pinned = !rf.pinned;
                    msg = format!("{} {}", if rf.pinned { "Pinned" } else { "Unpinned" }, rf.name);
                } else {
                    return Err(format!("Recent file not found: {}", path));
                }
            }

            // === HOME: UNDO / REDO / CLIPBOARD ===
            "home.undo" => {
                let Some(frame) = self.undo_stack.pop() else {
                    return Ok(CommandResultDto { ok: true, message: "Nothing to undo".to_owned(), snapshot: self.snapshot(), data: None });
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
                    return Ok(CommandResultDto { ok: true, message: "Nothing to redo".to_owned(), snapshot: self.snapshot(), data: None });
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
                return Ok(CommandResultDto {
                    ok: true,
                    message: msg,
                    snapshot: self.snapshot(),
                    data: Some(json!({ "tsv": tsv })),
                });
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
                                        return Err(format!(
                                            "Cannot paste over spilled cell {} (from {})",
                                            addr_a1(nr, nc),
                                            addr_a1(or, oc)
                                        ));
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
                        return Ok(CommandResultDto {
                            ok: true,
                            message: format!("Pasted {} cell(s) from OS clipboard at {}", pasted_cells, addr_a1(tr, tc)),
                            snapshot: self.snapshot(),
                            data: None,
                        });
                    }
                }
                if self.clipboard.is_empty() {
                    return Ok(CommandResultDto { ok: true, message: "Clipboard is empty".to_owned(), snapshot: self.snapshot(), data: None });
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

            // === HOME: FONT / ALIGN / NUMBER / STYLES ===
            "home.bold" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.bold).unwrap_or(false);
                self.apply_to_selection(|m| m.bold = next);
                self.dirty = true;
                msg = format!("Bold {}", if next { "ON" } else { "OFF" });
            }
            "home.italic" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.italic).unwrap_or(false);
                self.apply_to_selection(|m| m.italic = next);
                self.dirty = true;
                msg = format!("Italic {}", if next { "ON" } else { "OFF" });
            }
            "home.underline" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.underline).unwrap_or(false);
                self.apply_to_selection(|m| m.underline = next);
                self.dirty = true;
                msg = format!("Underline {}", if next { "ON" } else { "OFF" });
            }
            "home.strike" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.strikethrough).unwrap_or(false);
                self.apply_to_selection(|m| m.strikethrough = next);
                self.dirty = true;
                msg = format!("Strikethrough {}", if next { "ON" } else { "OFF" });
            }
            "home.font_family" => {
                let fam = payload.get("value").and_then(Value::as_str).unwrap_or("Inter").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.font_family = fam.clone());
                self.dirty = true;
                msg = format!("Font set to {}", fam);
            }
            "home.font_size" => {
                let sz = payload.get("value").and_then(Value::as_u64).unwrap_or(11).clamp(6, 72) as u16;
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = sz);
                self.dirty = true;
                msg = format!("Font size {}pt", sz);
            }
            "home.font_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = (m.font_size + 1).min(72));
                self.dirty = true;
                msg = "Increased font size".to_owned();
            }
            "home.font_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.font_size = m.font_size.saturating_sub(1).max(6));
                self.dirty = true;
                msg = "Decreased font size".to_owned();
            }
            "home.fg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.fg_color = col.clone());
                self.dirty = true;
                msg = format!("Font color {}", if col.is_empty() { "Auto" } else { &col });
            }
            "home.bg_color" => {
                let col = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.bg_color = col.clone());
                self.dirty = true;
                msg = format!("Fill color {}", if col.is_empty() { "None" } else { &col });
            }
            "home.border" => {
                let b = payload.get("style").and_then(Value::as_str).unwrap_or("all").to_owned();
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_border_to_selection_styled(&b, &line_style, &color);
                self.dirty = true;
                msg = format!("Border: {}", b);
            }
            "home.border_edge" => {
                let row = payload.get("row").and_then(Value::as_u64).unwrap_or(self.active_row as u64) as u32;
                let col = payload.get("col").and_then(Value::as_u64).unwrap_or(self.active_col as u64) as u32;
                let edge = payload.get("edge").and_then(Value::as_str).unwrap_or("b").to_owned();
                let erase = payload.get("erase").and_then(Value::as_bool).unwrap_or(false);
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("thin").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                if erase || line_style == "none" {
                    self.clear_single_border_edge(row, col, &edge);
                    msg = "Erased border edge".to_owned();
                } else {
                    self.set_single_border_edge(row, col, &edge, &line_style, &color);
                    msg = format!("Border edge: {}", edge);
                }
                self.dirty = true;
            }
            "home.border_draw_range" => {
                let r0 = payload.get("r0").and_then(Value::as_u64).unwrap_or(self.sel_r0 as u64) as u32;
                let c0 = payload.get("c0").and_then(Value::as_u64).unwrap_or(self.sel_c0 as u64) as u32;
                let r1 = payload.get("r1").and_then(Value::as_u64).unwrap_or(self.sel_r1 as u64) as u32;
                let c1 = payload.get("c1").and_then(Value::as_u64).unwrap_or(self.sel_c1 as u64) as u32;
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("outside").to_owned();
                let line_style = payload.get("lineStyle").and_then(Value::as_str).unwrap_or("thin").to_owned();
                let color = payload.get("color").and_then(Value::as_str).unwrap_or("").to_owned();
                let (ra, rb) = (r0.min(r1), r0.max(r1));
                let (ca, cb) = (c0.min(c1), c0.max(c1));
                self.push_undo();
                self.apply_border_to_bounds(ra, ca, rb, cb, &mode, &line_style, &color);
                self.dirty = true;
                msg = format!("Border: {}", mode);
            }
            "home.align_h" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("left").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.h_align = a.clone());
                self.dirty = true;
                msg = format!("Align {}", a);
            }
            "home.align_v" => {
                let a = payload.get("value").and_then(Value::as_str).unwrap_or("middle").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| m.v_align = a.clone());
                self.dirty = true;
                msg = format!("Vertical align {}", a);
            }
            "home.indent_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = (m.indent + 1).min(8));
                self.dirty = true;
                msg = "Increased indent".to_owned();
            }
            "home.indent_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| m.indent = m.indent.saturating_sub(1));
                self.dirty = true;
                msg = "Decreased indent".to_owned();
            }
            "home.wrap" => {
                self.push_undo();
                let next = !self.active_extra().meta.get(&(self.active_row, self.active_col)).map(|m| m.wrap).unwrap_or(false);
                self.apply_to_selection(|m| m.wrap = next);
                self.dirty = true;
                msg = format!("Wrap Text {}", if next { "ON" } else { "OFF" });
            }
            "home.merge" => {
                let bounds = self.selection_bounds();
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("toggle");
                self.push_undo();
                match mode {
                    "unmerge" => {
                        let before = self.active_extra().merged.len();
                        self.active_extra_mut().merged.retain(|&(a, b, c, d)| {
                            !(a <= bounds.2 && c >= bounds.0 && b <= bounds.3 && d >= bounds.1)
                        });
                        if self.active_extra().merged.len() < before {
                            msg = "Unmerged cells".to_owned();
                        } else {
                            msg = "No merged cells in selection".to_owned();
                        }
                    }
                    "merge_across" => {
                        if bounds.1 < bounds.3 {
                            self.active_extra_mut().merged.retain(|&(a, b, c, d)| {
                                !(a <= bounds.2 && c >= bounds.0 && b <= bounds.3 && d >= bounds.1)
                            });
                            for r in bounds.0..=bounds.2 {
                                self.active_extra_mut().merged.push((r, bounds.1, r, bounds.3));
                            }
                            msg = format!("Merged across {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple columns to merge across".to_owned();
                        }
                    }
                    "merge_cells" => {
                        if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.active_extra_mut().merged.retain(|&(a, b, c, d)| {
                                !(a <= bounds.2 && c >= bounds.0 && b <= bounds.3 && d >= bounds.1)
                            });
                            self.active_extra_mut().merged.push(bounds);
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                    "merge_center" => {
                        if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.active_extra_mut().merged.retain(|&(a, b, c, d)| {
                                !(a <= bounds.2 && c >= bounds.0 && b <= bounds.3 && d >= bounds.1)
                            });
                            self.active_extra_mut().merged.push(bounds);
                            self.apply_to_selection(|m| m.h_align = "center".to_owned());
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                    _ => {
                        if let Some(pos) = self.active_extra().merged.iter().position(|&(a, b, c, d)| {
                            (a, b, c, d) == bounds
                                || (bounds.0 >= a && bounds.2 <= c && bounds.1 >= b && bounds.3 <= d)
                        }) {
                            self.active_extra_mut().merged.remove(pos);
                            msg = "Unmerged cells".to_owned();
                        } else if bounds.0 != bounds.2 || bounds.1 != bounds.3 {
                            self.active_extra_mut().merged.push(bounds);
                            self.apply_to_selection(|m| m.h_align = "center".to_owned());
                            msg = format!("Merged {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
                        } else {
                            msg = "Select multiple cells to merge".to_owned();
                        }
                    }
                }
                self.dirty = true;
            }
            "home.num_fmt" => {
                let fmt = payload.get("value").and_then(Value::as_str).unwrap_or("general").to_owned();
                let custom = payload.get("custom").and_then(Value::as_str).unwrap_or("").to_owned();
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = fmt.clone();
                    if !custom.is_empty() {
                        m.custom_fmt = custom.clone();
                    }
                });
                self.dirty = true;
                msg = format!("Format: {}", if !custom.is_empty() { &custom } else { &fmt });
            }
            "home.currency" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "currency".to_owned());
                self.dirty = true;
                msg = "Applied Accounting Currency".to_owned();
            }
            "home.percent" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "percent".to_owned());
                self.dirty = true;
                msg = "Applied Percent Style".to_owned();
            }
            "home.comma" => {
                self.push_undo();
                self.apply_to_selection(|m| m.num_fmt = "comma".to_owned());
                self.dirty = true;
                msg = "Applied Comma Style".to_owned();
            }
            "home.dec_inc" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "integer" | "number0" => "number2".to_owned(),
                        "percent" => "percent2".to_owned(),
                        _ => "number2".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Increased decimal places".to_owned();
            }
            "home.dec_dec" => {
                self.push_undo();
                self.apply_to_selection(|m| {
                    m.num_fmt = match m.num_fmt.as_str() {
                        "number2" | "comma" => "number0".to_owned(),
                        "percent2" | "percent1" => "percent".to_owned(),
                        _ => "integer".to_owned(),
                    };
                });
                self.dirty = true;
                msg = "Decreased decimal places".to_owned();
            }
            "home.cond_fmt_add" => {
                let preset = payload.get("preset").and_then(Value::as_str).unwrap_or("data_bar_blue").to_owned();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        range_a1(b.0, b.1, b.2, b.3)
                    });
                let threshold = payload.get("threshold").and_then(Value::as_str).unwrap_or("0").to_owned();
                self.push_undo();
                let id = self.next_id;
                self.next_id += 1;
                self.active_extra_mut().cond_rules.push(CondRuleDto { id, range: range.clone(), preset: preset.clone(), threshold });
                self.dirty = true;
                msg = format!("Added {} on {}", preset, range);
            }
            "home.cond_fmt_clear" => {
                self.push_undo();
                self.active_extra_mut().cond_rules.clear();
                self.dirty = true;
                msg = "Cleared conditional formatting".to_owned();
            }
            "home.format_table" | "insert.table" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                for c in bounds.1..=bounds.3 {
                    let m = self.active_extra_mut().meta.entry((bounds.0, c)).or_default();
                    m.bold = true;
                    m.fg_color = "#FFFFFF".to_owned();
                    m.bg_color = "#0F7643".to_owned();
                }
                for r in (bounds.0 + 1)..=bounds.2 {
                    if (r - bounds.0) % 2 == 0 {
                        for c in bounds.1..=bounds.3 {
                            let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                            m.bg_color = "#F0FDF4".to_owned();
                        }
                    }
                }
                self.active_extra_mut().filter_range = Some(bounds);
                self.dirty = true;
                msg = format!("Formatted table {}", range_a1(bounds.0, bounds.1, bounds.2, bounds.3));
            }
            "home.cell_style" => {
                let style = payload.get("style").and_then(Value::as_str).unwrap_or("accent");
                self.push_undo();
                self.apply_to_selection(|m| match style {
                    "good" => { m.bg_color = "#DCFCE7".to_owned(); m.fg_color = "#0F7643".to_owned(); m.bold = true; }
                    "bad" => { m.bg_color = "#FEE2E2".to_owned(); m.fg_color = "#DC2626".to_owned(); m.bold = true; }
                    "neutral" => { m.bg_color = "#FEF3C7".to_owned(); m.fg_color = "#92400E".to_owned(); }
                    "heading" => { m.bold = true; m.border = "bottom".to_owned(); m.font_size = 13; }
                    "total" => { m.bold = true; m.border = "top_bottom".to_owned(); m.bg_color = "#F3F4F6".to_owned(); }
                    _ => { m.bg_color = "#EFF6FF".to_owned(); m.fg_color = "#1D4ED8".to_owned(); }
                });
                self.dirty = true;
                msg = format!("Applied '{}' style", style);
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
            "home.apply_format" => {
                self.push_undo();
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.apply_to_selection(|m| {
                    if let Some(v) = payload.get("numFmt").and_then(Value::as_str) { m.num_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("customFmt").and_then(Value::as_str) { m.custom_fmt = v.to_owned(); }
                    if let Some(v) = payload.get("fontFamily").and_then(Value::as_str) { m.font_family = v.to_owned(); }
                    if let Some(v) = payload.get("fontSize").and_then(Value::as_u64) { m.font_size = v.clamp(6, 72) as u16; }
                    if let Some(v) = payload.get("bold").and_then(Value::as_bool) { m.bold = v; }
                    if let Some(v) = payload.get("italic").and_then(Value::as_bool) { m.italic = v; }
                    if let Some(v) = payload.get("underline").and_then(Value::as_bool) {
                        m.underline = v;
                        if !v {
                            m.underline_style = "none".to_owned();
                        } else if m.underline_style == "none" {
                            m.underline_style = "single".to_owned();
                        }
                    }
                    if let Some(v) = payload.get("underlineStyle").and_then(Value::as_str) {
                        m.underline_style = v.to_owned();
                        m.underline = v != "none" && !v.is_empty();
                    }
                    if let Some(v) = payload.get("strikethrough").and_then(Value::as_bool) { m.strikethrough = v; }
                    if let Some(v) = payload.get("superscript").and_then(Value::as_bool) { m.superscript = v; if v { m.subscript = false; } }
                    if let Some(v) = payload.get("subscript").and_then(Value::as_bool) { m.subscript = v; if v { m.superscript = false; } }
                    if let Some(v) = payload.get("fgColor").and_then(Value::as_str) { m.fg_color = v.to_owned(); }
                    if let Some(v) = payload.get("bgColor").and_then(Value::as_str) { m.bg_color = v.to_owned(); }
                    if let Some(v) = payload.get("patternType").and_then(Value::as_str) { m.pattern_type = v.to_owned(); }
                    if let Some(v) = payload.get("patternColor").and_then(Value::as_str) { m.pattern_color = v.to_owned(); }
                    if let Some(v) = payload.get("hAlign").and_then(Value::as_str) { m.h_align = v.to_owned(); }
                    if let Some(v) = payload.get("vAlign").and_then(Value::as_str) { m.v_align = v.to_owned(); }
                    if let Some(v) = payload.get("wrap").and_then(Value::as_bool) { m.wrap = v; }
                    if let Some(v) = payload.get("shrinkToFit").and_then(Value::as_bool) { m.shrink_to_fit = v; }
                    if let Some(v) = payload.get("indent").and_then(Value::as_u64) { m.indent = v.min(15) as u8; }
                    if let Some(v) = payload.get("textRotation").and_then(Value::as_i64) { m.text_rotation = v.clamp(-90, 90) as i16; }
                    if let Some(v) = payload.get("readingOrder").and_then(Value::as_str) { m.reading_order = v.to_owned(); }
                    if let Some(v) = payload.get("border").and_then(Value::as_str) { m.border = v.to_owned(); }
                    if let Some(v) = payload.get("locked").and_then(Value::as_bool) { m.locked = v; }
                    if let Some(v) = payload.get("hiddenFormula").and_then(Value::as_bool) { m.hidden_formula = v; }
                });
                if let Some(be) = payload.get("borderEdges").and_then(Value::as_object) {
                    let parse_edge = |key: &str| -> Option<BorderEdge> {
                        let obj = be.get(key)?.as_object()?;
                        let st = obj.get("style")?.as_str()?;
                        if st.is_empty() || st == "none" {
                            return None;
                        }
                        let col = obj.get("color").and_then(Value::as_str).unwrap_or("");
                        Some(BorderEdge {
                            style: st.to_owned(),
                            color: normalize_border_color(col),
                        })
                    };
                    let t_e = parse_edge("t");
                    let mh_e = parse_edge("mh");
                    let b_e = parse_edge("b");
                    let l_e = parse_edge("l");
                    let mv_e = parse_edge("mv");
                    let r_e = parse_edge("r");
                    let dd_e = parse_edge("dd");
                    let du_e = parse_edge("du");
                    let ex = self.active_extra_mut();
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            let m = ex.meta.entry((r, c)).or_default();
                            let mut full = BorderFull::default();
                            if r == r0 { full.t = t_e.clone(); } else { full.t = mh_e.clone(); }
                            if r == r1 { full.b = b_e.clone(); } else { full.b = mh_e.clone(); }
                            if c == c0 { full.l = l_e.clone(); } else { full.l = mv_e.clone(); }
                            if c == c1 { full.r = r_e.clone(); } else { full.r = mv_e.clone(); }
                            full.dd = dd_e.clone();
                            full.du = du_e.clone();
                            m.border = format_border_full(&full);
                        }
                    }
                }
                if let Some(merge_opt) = payload.get("mergeCells").and_then(Value::as_bool) {
                    let ex = self.active_extra_mut();
                    ex.merged.retain(|&(a, b, c, d)| !(a <= r1 && c >= r0 && b <= c1 && d >= c0));
                    if merge_opt && (r0 != r1 || c0 != c1) {
                        ex.merged.push((r0, c0, r1, c1));
                    }
                }
                self.dirty = true;
                msg = format!("Applied Format Cells to {}", range_a1(r0, c0, r1, c1));
            }

            // === INSERT ===
            "insert.pivot" | "data.pivot_config" => {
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
            "insert.chart_bar" | "insert.chart_line" | "insert.chart_pie" => {
                let ctype = match cmd {
                    "insert.chart_line" => "line",
                    "insert.chart_pie" => "pie",
                    _ => "bar",
                };
                let (r0, c0, r1, c1) = self.selection_bounds();
                let (dr0, dc0, dr1, dc1) = if r0 == r1 && c0 == c1 {
                    self.detect_table_bounds()
                } else {
                    (r0, c0, r1, c1)
                };
                let range = range_a1(dr0, dc0, dr1, dc1);
                let title = payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{} — {}", self.active_sheet, match ctype { "line" => "Trend", "pie" => "Share", _ => "Comparison" }));
                self.push_undo();
                let id = self.next_id;
                self.next_id += 1;
                let offset = (self.active_extra().charts.len() as f32) * 24.0;
                let sub = format!("{}!{}", self.active_sheet, range);
                self.active_extra_mut().charts.push(ChartSpecInternal {
                    id,
                    title,
                    subtitle: sub,
                    chart_type: ctype.to_owned(),
                    range: range.clone(),
                    x: 420.0 + offset,
                    y: 18.0 + offset,
                    w: 480.0,
                    h: 242.0,
                });
                self.dirty = true;
                msg = format!("Inserted {} chart ({})", ctype, range);
            }
            "insert.chart_delete" => {
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                self.push_undo();
                self.active_extra_mut().charts.retain(|c| c.id != id);
                self.dirty = true;
                msg = format!("Deleted chart #{}", id);
            }
            "insert.chart_move" => {
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                let sheet_name = self.active_sheet.clone();
                let mut updated = false;
                if let Some(ch) = self.active_extra_mut().charts.iter_mut().find(|c| c.id == id) {
                    if let Some(x) = payload.get("x").and_then(Value::as_f64) { ch.x = x as f32; updated = true; }
                    if let Some(y) = payload.get("y").and_then(Value::as_f64) { ch.y = y as f32; updated = true; }
                    if let Some(w) = payload.get("w").and_then(Value::as_f64) { ch.w = (w as f32).max(240.0); updated = true; }
                    if let Some(h) = payload.get("h").and_then(Value::as_f64) { ch.h = (h as f32).max(150.0); updated = true; }
                    if let Some(title) = payload.get("title").and_then(Value::as_str) {
                        let t = title.trim();
                        if !t.is_empty() { ch.title = t.to_owned(); updated = true; }
                    }
                    if let Some(ct) = payload.get("chartType").and_then(Value::as_str) {
                        ch.chart_type = ct.to_owned();
                        updated = true;
                    }
                    if let Some(rng) = payload.get("range").and_then(Value::as_str) {
                        let r = rng.trim();
                        if !r.is_empty() {
                            ch.range = r.to_owned();
                            ch.subtitle = format!("{}!{}", sheet_name, r);
                            updated = true;
                        }
                    }
                }
                if updated { self.dirty = true; }
                msg = format!("Updated chart #{}", id);
            }
            "insert.sparkline" => {
                let rng = payload.get("range").and_then(Value::as_str).unwrap_or("B2:B7").to_owned();
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                self.active_extra_mut().meta.entry((r, c)).or_default().sparkline_range = Some(rng.clone());
                self.dirty = true;
                msg = format!("Inserted sparkline ({}) at {}", rng, addr_a1(r, c));
            }
            "insert.checkbox" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                self.push_undo();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        self.active_extra_mut().meta.entry((r, c)).or_default().checkbox = Some(false);
                        self.active_extra_mut().raw_cells.insert((r, c), "FALSE".to_owned());
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted checkbox at {}", range_a1(r0, c0, r1, c1));
            }
            "insert.link" => {
                let url = payload.get("url").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let text = payload.get("text").and_then(Value::as_str).unwrap_or(&url).to_owned();
                if url.is_empty() {
                    return Err("URL cannot be empty".to_owned());
                }
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                m.hyperlink = Some(url.clone());
                m.fg_color = "#2563EB".to_owned();
                m.underline = true;
                self.active_extra_mut().raw_cells.insert((r, c), text);
                self.dirty = true;
                msg = format!("Inserted link {}", url);
            }
            "insert.symbol" => {
                let sym = payload.get("symbol").and_then(Value::as_str).unwrap_or("В±");
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let cur = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                self.active_extra_mut().raw_cells.insert((r, c), format!("{}{}", cur, sym));
                self.dirty = true;
                msg = format!("Inserted symbol {}", sym);
            }
            "insert.header_footer" => {
                if let Some(h) = payload.get("header").and_then(Value::as_str) {
                    self.settings.header_text = h.to_owned();
                }
                if let Some(f) = payload.get("footer").and_then(Value::as_str) {
                    self.settings.footer_text = f.to_owned();
                }
                msg = "Updated header / footer".to_owned();
            }
            "insert.sheet" => {
                self.push_undo();
                let mut idx = self.sheets_order.len() + 1;
                let mut name = format!("Sheet{}", idx);
                while self.sheets_order.contains(&name) {
                    idx += 1;
                    name = format!("Sheet{}", idx);
                }
                self.sheets_order.push(name.clone());
                self.extras.insert(name.clone(), SheetExtra::default());
                self.calc_cache.insert(name.clone(), BTreeMap::new());
                self.active_sheet = name.clone();
                self.active_row = 0;
                self.active_col = 0;
                self.sel_r0 = 0;
                self.sel_c0 = 0;
                self.sel_r1 = 0;
                self.sel_c1 = 0;
                self.dirty = true;
                msg = format!("Added sheet {}", name);
            }

            // === DRAW ===
            "draw.tool" => {
                self.draw_tool = payload.get("tool").and_then(Value::as_str).unwrap_or("select").to_owned();
                msg = format!("Draw tool: {}", self.draw_tool);
            }
            "draw.color" => {
                self.draw_color = payload.get("color").and_then(Value::as_str).unwrap_or("#0F7643").to_owned();
                msg = format!("Ink color: {}", self.draw_color);
            }
            "draw.stroke_add" => {
                let pts: Vec<(f32, f32)> = payload
                    .get("points")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                let x = p.get(0)?.as_f64()? as f32;
                                let y = p.get(1)?.as_f64()? as f32;
                                Some((x, y))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if pts.len() >= 2 {
                    let id = self.next_id;
                    self.next_id += 1;
                    let width = payload.get("width").and_then(Value::as_f64).unwrap_or(2.2) as f32;
                    let color = self.draw_color.clone();
                    let tool = self.draw_tool.clone();
                    self.active_extra_mut().strokes.push(DrawingStrokeDto { id, tool, color, width, points: pts });
                    self.dirty = true;
                }
                msg = "Added ink stroke".to_owned();
            }
            "draw.clear" => {
                self.push_undo();
                self.active_extra_mut().strokes.clear();
                self.dirty = true;
                msg = "Cleared all ink strokes".to_owned();
            }

            // === PAGE LAYOUT ===
            "page.orientation" => {
                let next = payload
                    .get("value")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| if self.settings.page_orientation == "portrait" { "landscape" } else { "portrait" }.to_owned());
                self.settings.page_orientation = next.clone();
                msg = format!("Orientation: {}", next);
            }
            "page.size" => {
                self.settings.page_size = payload.get("value").and_then(Value::as_str).unwrap_or("A4").to_owned();
                msg = format!("Paper size: {}", self.settings.page_size);
            }
            "page.margins" => {
                self.settings.page_margins = payload.get("value").and_then(Value::as_str).unwrap_or("normal").to_owned();
                msg = format!("Margins: {}", self.settings.page_margins);
            }
            "page.print_area" => {
                let rng = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        range_a1(b.0, b.1, b.2, b.3)
                    });
                self.settings.print_area = rng.clone();
                msg = format!("Print Area set to {}", rng);
            }
            "page.scale" => {
                let sc = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(25, 200) as u16;
                self.settings.page_scale = sc;
                msg = format!("Print scale {}%", sc);
            }

            // === FORMULAS ===
            "formulas.insert_fn" => {
                let expr = payload.get("formula").and_then(Value::as_str).unwrap_or("=SUM()");
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                self.active_extra_mut().raw_cells.insert((r, c), expr.to_owned());
                self.dirty = true;
                self.recalc_all();
                msg = format!("Inserted {} at {}", expr, addr_a1(r, c));
            }
            "formulas.define_name" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let refers = payload
                    .get("refersTo")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let b = self.selection_bounds();
                        format!("{}!{}", self.active_sheet, range_a1(b.0, b.1, b.2, b.3))
                    });
                if name.is_empty() {
                    return Err("Name cannot be empty".to_owned());
                }
                self.push_undo();
                if let Some(nr) = self.named_ranges.iter_mut().find(|n| n.name.eq_ignore_ascii_case(&name)) {
                    nr.refers_to = refers.clone();
                } else {
                    self.named_ranges.push(NamedRangeDto { name: name.clone(), refers_to: refers.clone() });
                }
                self.dirty = true;
                msg = format!("Defined name {} = {}", name, refers);
            }
            "formulas.delete_name" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                self.push_undo();
                self.named_ranges.retain(|n| !n.name.eq_ignore_ascii_case(name));
                self.dirty = true;
                msg = format!("Deleted name {}", name);
            }
            "formulas.trace_precedents" => {
                let raw = self.active_extra().raw_cells.get(&(self.active_row, self.active_col)).cloned().unwrap_or_default();
                self.trace_precedents = extract_cell_refs(&raw).into_iter().map(|(r, c)| addr_a1(r, c)).collect();
                self.trace_mode = "precedents".to_owned();
                msg = format!("Tracing {} precedent(s)", self.trace_precedents.len());
            }
            "formulas.trace_dependents" => {
                let target = (self.active_row, self.active_col);
                self.trace_dependents = self
                    .active_extra()
                    .raw_cells
                    .iter()
                    .filter(|(_, r)| r.starts_with('=') && extract_cell_refs(r).contains(&target))
                    .map(|(&(r, c), _)| addr_a1(r, c))
                    .collect();
                self.trace_mode = "dependents".to_owned();
                msg = format!("Tracing {} dependent(s)", self.trace_dependents.len());
            }
            "formulas.remove_arrows" => {
                self.trace_precedents.clear();
                self.trace_dependents.clear();
                self.trace_mode = "none".to_owned();
                msg = "Removed trace arrows".to_owned();
            }
            "formulas.show_formulas" => {
                self.settings.show_formulas = !self.settings.show_formulas;
                msg = format!("Show Formulas {}", if self.settings.show_formulas { "ON" } else { "OFF" });
            }
            "formulas.xray" | "formulas.heatmap" => {
                let rep = self.build_xray_report();
                extra_data = Some(serde_json::to_value(&rep).map_err(|e| e.to_string())?);
                msg = if cmd == "formulas.heatmap" {
                    format!("Recalc heatmap ready ({} hot cells)", rep.heatmap.len())
                } else {
                    format!("X-Ray trace ready for {}", rep.target)
                };
            }
            "formulas.recalc" => {
                self.recalc_all();
                msg = format!("Recalculated in {:.2} ms", self.active_eval_ms);
            }
            "formulas.calc_mode" => {
                let mode = payload.get("mode").and_then(Value::as_str).unwrap_or("auto");
                let _ = CalcMode::from_xml(mode);
                self.settings.calc_mode = mode.to_owned();
                msg = format!("Calculation mode: {}", mode);
            }

            // === DATA ===
            "data.sort_asc" | "data.sort_desc" => {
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
                let mut rows_data: Vec<(String, f64, Vec<(String, CellMeta)>)> = Vec::new();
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
                self.dirty = true;
                self.recalc_all();
                msg = format!("Sorted {} {}", col_to_letters(sort_col), if asc { "Aв†’Z" } else { "Zв†’A" });
            }
            "data.filter_toggle" => {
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
                self.push_undo();
                if let Some(col) = payload.get("col").and_then(Value::as_u64).map(|v| v as u32) {
                    self.active_extra_mut().filter_hidden.remove(&col);
                    self.active_extra_mut().filter_conditions.remove(&col);
                    msg = format!("Cleared filter on column {}", col_to_letters(col));
                } else {
                    self.active_extra_mut().filter_hidden.clear();
                    self.active_extra_mut().filter_conditions.clear();
                    msg = "Cleared column filters".to_owned();
                }
                self.dirty = true;
            }
            "data.validation_set" => {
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
                    ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations);
                    self.dirty = true;
                    msg = format!("Set {} validation on {}", kind, range_a1(nr0, nc0, nr1, nc1));
                } else {
                    return Err(format!("Invalid validation range: {}", range));
                }
            }
            "data.validation_clear" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let range = payload
                    .get("range")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| range_a1(r0, c0, r1, c1));
                if let Some((nr0, nc0, nr1, nc1)) = parse_range(&range) {
                    self.push_undo();
                    let ex = self.active_extra_mut();
                    clear_dv_for_bounds(&mut ex.data_validations, nr0, nc0, nr1, nc1);
                    ex.pkg_data_validations_xml = serialize_data_validations_xml(&ex.data_validations);
                    self.dirty = true;
                    msg = format!("Cleared validation on {}", range_a1(nr0, nc0, nr1, nc1));
                } else {
                    return Err(format!("Invalid validation range: {}", range));
                }
            }
            "data.dedupe" => {
                let (r0, c0, r1, c1) = self.selection_bounds();
                let bounds = if r0 == r1 && c0 == c1 { self.detect_table_bounds() } else { (r0, c0, r1, c1) };
                self.push_undo();
                let mut seen_keys = BTreeSet::new();
                let mut kept = Vec::new();
                let mut removed = 0usize;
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
                for r in bounds.0..=bounds.2 {
                    for c in bounds.1..=bounds.3 {
                        self.active_extra_mut().raw_cells.remove(&(r, c));
                    }
                }
                for (i, (vals, metas)) in kept.into_iter().enumerate() {
                    let r = bounds.0 + i as u32;
                    for (j, (v, m)) in vals.into_iter().zip(metas).enumerate() {
                        let c = bounds.1 + j as u32;
                        if !v.is_empty() {
                            self.active_extra_mut().raw_cells.insert((r, c), v);
                        }
                        self.active_extra_mut().meta.insert((r, c), m);
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Removed {} duplicate row(s)", removed);
            }
            "data.text_to_columns" => {
                let delim = payload.get("delimiter").and_then(Value::as_str).unwrap_or(",");
                let (r0, c0, r1, _c1) = self.selection_bounds();
                self.push_undo();
                let mut split_count = 0usize;
                for r in r0..=r1 {
                    if let Some(raw) = self.active_extra().raw_cells.get(&(r, c0)).cloned() {
                        let parts: Vec<&str> = raw.split(delim).collect();
                        if parts.len() > 1 {
                            for (i, part) in parts.iter().enumerate() {
                                self.active_extra_mut().raw_cells.insert((r, c0 + i as u32), part.trim().to_owned());
                            }
                            split_count += 1;
                        }
                    }
                }
                self.dirty = true;
                self.recalc_all();
                msg = format!("Split {} row(s) by '{}'", split_count, delim);
            }
            "data.goal_seek" => {
                let target_addr = payload.get("targetCell").and_then(Value::as_str).unwrap_or("C8");
                let target_val = payload.get("targetValue").and_then(Value::as_f64).unwrap_or(400.0);
                let changing_addr = payload.get("changingCell").and_then(Value::as_str).unwrap_or("C2");
                let (Some(t_rc), Some(c_rc)) = (parse_a1(target_addr), parse_a1(changing_addr)) else {
                    return Err("Invalid cell reference for Goal Seek".to_owned());
                };
                self.push_undo();
                let orig = self.active_extra().raw_cells.get(&c_rc).cloned().unwrap_or_else(|| "0".to_owned());
                let x0 = orig.parse::<f64>().unwrap_or(0.0);
                let mut eval_at = |x: f64| -> f64 {
                    self.active_extra_mut().raw_cells.insert(c_rc, format!("{}", x));
                    self.recalc_all();
                    match self.calc_cache.get(&self.active_sheet).and_then(|m| m.get(&t_rc)) {
                        Some(CellValue::Number(n)) => *n,
                        _ => f64::NAN,
                    }
                };
                let sol = analytics_solver::goal_seek(|x| eval_at(x), target_val, x0, 1e-6, 100);
                match sol {
                    Ok(res) => {
                        let rounded = (res * 10000.0).round() / 10000.0;
                        self.active_extra_mut().raw_cells.insert(c_rc, format!("{}", rounded));
                        self.dirty = true;
                        self.recalc_all();
                        msg = format!("Goal Seek converged: {} = {}", changing_addr, rounded);
                    }
                    Err(e) => {
                        self.active_extra_mut().raw_cells.insert(c_rc, orig);
                        self.recalc_all();
                        return Err(format!("Goal Seek failed: {:?}", e));
                    }
                }
            }
            "data.subtotal" => {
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
                let path = payload.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| {
                    rfd::FileDialog::new()
                        .add_filter("CSV/TSV", &["csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string())
                });
                let Some(path) = path else {
                    return Ok(CommandResultDto { ok: true, message: "Import cancelled".to_owned(), snapshot: self.snapshot(), data: None });
                };
                self.import_csv_into_sheet(&path)?;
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
                    return Err("SQL query is empty.".to_owned());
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

                let pkg = self.to_workbook_package();
                let base_dir = self
                    .file_path
                    .as_deref()
                    .and_then(|p| Path::new(p).parent());
                let res = legacy_formats::execute_sql_workbook(&pkg, &query, base_dir)
                    .map_err(|e| e.to_string())?;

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
                    let mut m = CellMeta::default();
                    m.bold = true;
                    m.border = "bottom".to_owned();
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
                extra_data = Some(json!({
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
                    return Err("SQL query name is required.".to_owned());
                }
                if query.is_empty() {
                    return Err("SQL query text is required.".to_owned());
                }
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
                    return Err("SQL query name is required.".to_owned());
                }
                let before = self.sql_queries.len();
                self.sql_queries.retain(|q| !q.name.eq_ignore_ascii_case(name));
                if self.sql_queries.len() == before {
                    return Err(format!("SQL query not found: '{}'", name));
                }
                self.dirty = true;
                msg = format!("Deleted SQL query '{}'", name);
            }

            // === REVIEW ===
            "review.comment_add" => {
                let text = payload.get("text").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                m.comment = if text.is_empty() { None } else { Some(text.clone()) };
                self.dirty = true;
                msg = format!("{} comment on {}", if text.is_empty() { "Removed" } else { "Saved" }, addr_a1(r, c));
            }
            "review.comment_delete" => {
                let addr = payload.get("addr").and_then(Value::as_str);
                let rc = addr.and_then(parse_a1).unwrap_or((self.active_row, self.active_col));
                self.push_undo();
                if let Some(m) = self.active_extra_mut().meta.get_mut(&rc) {
                    m.comment = None;
                }
                self.dirty = true;
                msg = format!("Deleted comment on {}", addr_a1(rc.0, rc.1));
            }
            "review.comments_toggle" => {
                self.settings.show_comments = !self.settings.show_comments;
                msg = format!("Comments {}", if self.settings.show_comments { "shown" } else { "hidden" });
            }
            "review.protect_toggle" => {
                let sh_name = self.active_sheet.clone();
                let ex = self.active_extra_mut();
                ex.protected = !ex.protected;
                let prot = ex.protected;
                msg = format!("Sheet {} {}", sh_name, if prot { "protected" } else { "unprotected" });
            }
            "review.risk_audit" => {
                let (score, label, findings) = self.compute_risk_findings();
                extra_data = Some(json!({ "score": score, "label": label, "findings": findings }));
                msg = format!("Risk Audit complete: {} findings ({})", findings.len(), label);
            }
            "review.pr_accept_all" => {
                self.push_undo();
                if let Some(br) = self.pr_branch.as_mut() {
                    let changes: Vec<_> = br.diffs.iter().filter(|d| d.accepted.is_none()).cloned().collect();
                    for d in &changes {
                        if let Some((r, c)) = parse_a1(&d.addr) {
                            self.extras.entry(d.sheet.clone()).or_default().raw_cells.insert((r, c), d.after.clone());
                        }
                    }
                    for d in &mut br.diffs {
                        if d.accepted.is_none() {
                            d.accepted = Some(true);
                        }
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Accepted {} agent change(s)", changes.len());
                } else {
                    msg = "No active agent PR branch".to_owned();
                }
            }
            "review.pr_reject_all" => {
                if let Some(br) = self.pr_branch.as_mut() {
                    for d in &mut br.diffs {
                        if d.accepted.is_none() {
                            d.accepted = Some(false);
                        }
                    }
                    msg = "Rejected all pending agent changes".to_owned();
                } else {
                    msg = "No active agent PR branch".to_owned();
                }
            }
            "review.pr_accept_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("").to_owned();
                let sheet = payload
                    .get("sheet")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_sheet.clone());
                self.push_undo();
                let mut applied = None;
                if let Some(br) = self.pr_branch.as_mut() {
                    if let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                        d.accepted = Some(true);
                        applied = Some((d.sheet.clone(), d.addr.clone(), d.after.clone()));
                    }
                }
                if let Some((sh, a, after)) = applied {
                    if let Some((r, c)) = parse_a1(&a) {
                        self.extras.entry(sh.clone()).or_default().raw_cells.insert((r, c), after);
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Accepted {}!{}", sh, a);
                } else {
                    return Err(format!("PR diff not found for {}!{}", sheet, addr));
                }
            }
            "review.pr_reject_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("");
                let sheet = payload.get("sheet").and_then(Value::as_str).unwrap_or(&self.active_sheet);
                if let Some(br) = self.pr_branch.as_mut() {
                    if let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                        d.accepted = Some(false);
                        msg = format!("Rejected {}!{}", sheet, addr);
                    } else {
                        return Err(format!("PR diff not found for {}!{}", sheet, addr));
                    }
                } else {
                    return Err("No active agent PR branch".to_owned());
                }
            }
            "review.pr_create_demo" => {
                self.seed_demo_pr_branch();
                msg = "Loaded agent branch PR #42".to_owned();
            }

            // === VIEW ===
            "view.mode" => {
                self.settings.view_mode = payload.get("mode").and_then(Value::as_str).unwrap_or("normal").to_owned();
                msg = format!("View mode: {}", self.settings.view_mode);
            }
            "view.gridlines" => {
                self.settings.show_gridlines = !self.settings.show_gridlines;
                msg = format!("Gridlines {}", if self.settings.show_gridlines { "ON" } else { "OFF" });
            }
            "view.headings" => {
                self.settings.show_headings = !self.settings.show_headings;
                msg = format!("Headings {}", if self.settings.show_headings { "ON" } else { "OFF" });
            }
            "view.formula_bar" => {
                self.settings.show_formula_bar = !self.settings.show_formula_bar;
                msg = format!("Formula bar {}", if self.settings.show_formula_bar { "ON" } else { "OFF" });
            }
            "view.ruler" => {
                self.settings.show_ruler = !self.settings.show_ruler;
                msg = format!("Ruler {}", if self.settings.show_ruler { "ON" } else { "OFF" });
            }
            "view.freeze_top_row" => {
                self.push_undo();
                self.active_extra_mut().freeze_rows = 1;
                self.active_extra_mut().freeze_cols = 0;
                msg = "Froze top row".to_owned();
            }
            "view.freeze_first_col" => {
                self.push_undo();
                self.active_extra_mut().freeze_rows = 0;
                self.active_extra_mut().freeze_cols = 1;
                msg = "Froze first column".to_owned();
            }
            "view.freeze_panes" => {
                let r = self.active_row;
                let c = self.active_col;
                self.push_undo();
                self.active_extra_mut().freeze_rows = r;
                self.active_extra_mut().freeze_cols = c;
                msg = format!("Froze panes at {}", addr_a1(r, c));
            }
            "view.unfreeze" => {
                self.push_undo();
                self.active_extra_mut().freeze_rows = 0;
                self.active_extra_mut().freeze_cols = 0;
                msg = "Unfroze panes".to_owned();
            }
            "view.zoom" => {
                let z = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(50, 200) as u16;
                self.zoom = z;
                msg = format!("Zoom {}%", z);
            }
            "view.theme" => {
                let next = payload
                    .get("theme")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| if self.settings.theme == "dark" { "light" } else { "dark" }.to_owned());
                let _ = ThemeMode::parse(&next);
                self.settings.theme = next.clone();
                self.persist_settings();
                msg = format!("Theme: {}", next);
            }

            // === AUTOMATE ===
            "automate.record_toggle" => {
                self.settings.macro_recording = !self.settings.macro_recording;
                msg = format!("Macro recording {}", if self.settings.macro_recording { "started" } else { "stopped" });
            }
            "automate.replay" => {
                let steps = self.settings.recorded_steps.clone();
                let was = self.settings.macro_recording;
                self.settings.macro_recording = false;
                let mut replayed = 0usize;
                for s in &steps {
                    if let Some((c, p)) = s.split_once(' ') {
                        let pv: Value = serde_json::from_str(p).unwrap_or(json!({}));
                        if self.dispatch(c, pv).is_ok() {
                            replayed += 1;
                        }
                    }
                }
                self.settings.macro_recording = was;
                msg = format!("Replayed {} recorded step(s)", replayed);
            }
            "automate.clear" => {
                self.settings.recorded_steps.clear();
                msg = "Cleared recorded steps".to_owned();
            }

            // === SHEETS ===
            "sheet.select" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                if !self.sheets_order.iter().any(|s| s == name) {
                    return Err(format!("Sheet not found: {}", name));
                }
                self.active_sheet = name.to_owned();
                self.trace_precedents.clear();
                self.trace_dependents.clear();
                self.trace_mode = "none".to_owned();
                self.sync_pivot_to_active_sheet();
                msg = format!("Switched to {}", name);
            }
            "sheet.rename" => {
                let old = payload.get("oldName").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                let new_name = payload.get("newName").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                if new_name.is_empty() || self.sheets_order.contains(&new_name) {
                    return Err("Invalid or duplicate sheet name".to_owned());
                }
                self.push_undo();
                if let Some(pos) = self.sheets_order.iter().position(|s| s == &old) {
                    self.sheets_order[pos] = new_name.clone();
                }
                if let Some(ex) = self.extras.remove(&old) {
                    self.extras.insert(new_name.clone(), ex);
                }
                if let Some(cc) = self.calc_cache.remove(&old) {
                    self.calc_cache.insert(new_name.clone(), cc);
                }
                if self.active_sheet == old {
                    self.active_sheet = new_name.clone();
                }
                self.dirty = true;
                msg = format!("Renamed {} to {}", old, new_name);
            }
            "sheet.delete" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                if self.sheets_order.len() <= 1 {
                    return Err("Cannot delete the last sheet".to_owned());
                }
                self.push_undo();
                self.sheets_order.retain(|s| s != &name);
                self.extras.remove(&name);
                self.calc_cache.remove(&name);
                if self.active_sheet == name {
                    self.active_sheet = self.sheets_order[0].clone();
                }
                self.dirty = true;
                msg = format!("Deleted sheet {}", name);
            }
            "sheet.move" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet);
                let delta = payload.get("delta").and_then(Value::as_i64).unwrap_or(0);
                if let Some(pos) = self.sheets_order.iter().position(|s| s == name) {
                    let next = (pos as i64 + delta).clamp(0, (self.sheets_order.len() - 1) as i64) as usize;
                    let item = self.sheets_order.remove(pos);
                    self.sheets_order.insert(next, item);
                    self.dirty = true;
                }
                msg = format!("Moved sheet {}", name);
            }

            // === SETTINGS ===
            "settings.save" => {
                if let Some(v) = payload.get("theme").and_then(Value::as_str) { self.settings.theme = ThemeMode::parse(v).as_str().to_owned(); }
                if let Some(v) = payload.get("defaultFont").and_then(Value::as_str) { self.settings.default_font = v.to_owned(); }
                if let Some(v) = payload.get("defaultFontSize").and_then(Value::as_u64) { self.settings.default_font_size = u16::from(settings_engine::clamp_font_size(v as u32)); }
                if let Some(v) = payload.get("sheetsInNew").and_then(Value::as_u64) { self.settings.sheets_in_new = u32::from(settings_engine::clamp_sheet_count(v as u32)); }
                if let Some(v) = payload.get("showMiniToolbar").and_then(Value::as_bool) { self.settings.show_mini_toolbar = v; }
                if let Some(v) = payload.get("calcMode").and_then(Value::as_str) { self.settings.calc_mode = CalcMode::from_xml(v).as_xml().to_owned(); }
                if let Some(v) = payload.get("iterative").and_then(Value::as_bool) { self.settings.iterative = v; }
                if let Some(v) = payload.get("maxIter").and_then(Value::as_u64) { self.settings.max_iter = v.clamp(1, 32_767) as u32; }
                if let Some(v) = payload.get("maxChange").and_then(Value::as_f64) { if v > 0.0 { self.settings.max_change = v; } }
                if let Some(v) = payload.get("refStyle").and_then(Value::as_str) {
                    let _ = if v == "R1C1" { RefStyle::R1C1 } else { RefStyle::A1 };
                    self.settings.ref_style = if v == "R1C1" { "R1C1" } else { "A1" }.to_owned();
                }
                if let Some(v) = payload.get("precisionAsDisplayed").and_then(Value::as_bool) { self.settings.precision_as_displayed = v; }
                if let Some(v) = payload.get("spellCheck").and_then(Value::as_bool) { self.settings.spell_check = v; }
                if let Some(v) = payload.get("autosave").and_then(Value::as_bool) { self.settings.autosave = v; }
                if let Some(v) = payload.get("autosaveInterval").and_then(Value::as_u64) { self.settings.autosave_interval = settings_engine::clamp_autosave_secs(v as u32); }
                if let Some(v) = payload.get("language").and_then(Value::as_str) {
                    if supported_locales().contains(&v) {
                        self.settings.language = v.to_owned();
                    }
                }
                if let Some(v) = payload.get("a11yHints").and_then(Value::as_bool) { self.settings.a11y_hints = v; }
                if let Some(v) = payload.get("allowPlugins").and_then(Value::as_bool) { self.settings.allow_plugins = v; }
                if let Some(v) = payload.get("riskBadgeEnabled").and_then(Value::as_bool) { self.settings.risk_badge_enabled = v; }
                if let Some(v) = payload.get("showGridlines").and_then(Value::as_bool) { self.settings.show_gridlines = v; }
                if let Some(v) = payload.get("showHeadings").and_then(Value::as_bool) { self.settings.show_headings = v; }
                if let Some(v) = payload.get("showFormulaBar").and_then(Value::as_bool) { self.settings.show_formula_bar = v; }
                if let Some(v) = payload.get("showRuler").and_then(Value::as_bool) { self.settings.show_ruler = v; }
                if let Some(v) = payload.get("showFormulas").and_then(Value::as_bool) { self.settings.show_formulas = v; }
                if let Some(v) = payload.get("zoom").and_then(Value::as_u64) { self.zoom = v.clamp(50, 200) as u16; }
                if let Some(v) = payload.get("csvDelimiter").and_then(Value::as_str) { self.settings.csv_delimiter = v.to_owned(); }
                if let Some(v) = payload.get("csvBom").and_then(Value::as_bool) { self.settings.csv_bom = v; }
                if let Some(v) = payload.get("autoFilterTables").and_then(Value::as_bool) { self.settings.auto_filter_tables = v; }
                if let Some(v) = payload.get("queryRowLimit").and_then(Value::as_u64) { self.settings.query_row_limit = v.clamp(100, 1_048_576) as u32; }
                if let Some(v) = payload.get("autoCorrect").and_then(Value::as_bool) { self.settings.auto_correct = v; }
                if let Some(v) = payload.get("flagDuplicates").and_then(Value::as_bool) { self.settings.flag_duplicates = v; }
                if let Some(v) = payload.get("backupOnSave").and_then(Value::as_bool) { self.settings.backup_on_save = v; }
                if let Some(v) = payload.get("defaultSaveFormat").and_then(Value::as_str) { self.settings.default_save_format = v.to_owned(); }
                if let Some(v) = payload.get("highContrast").and_then(Value::as_bool) { self.settings.high_contrast = v; }
                if let Some(v) = payload.get("reducedMotion").and_then(Value::as_bool) { self.settings.reduced_motion = v; }
                if let Some(v) = payload.get("ariaAnnouncements").and_then(Value::as_bool) { self.settings.aria_announcements = v; }
                if let Some(v) = payload.get("protectedView").and_then(Value::as_bool) { self.settings.protected_view = v; }
                if let Some(v) = payload.get("allowVba").and_then(Value::as_bool) { self.settings.allow_vba = v; }
                if let Some(v) = payload.get("allowUdf").and_then(Value::as_bool) { self.settings.allow_udf = v; }
                if let Some(arr) = payload.get("hiddenRibbonTabs").and_then(Value::as_array) {
                    self.settings.hidden_ribbon_tabs = arr.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                if let Some(arr) = payload.get("hiddenQatItems").and_then(Value::as_array) {
                    self.settings.hidden_qat_items = arr.iter().filter_map(Value::as_str).map(str::to_owned).collect();
                }
                self.persist_settings();
                msg = "Options saved".to_owned();
            }
            "settings.language" => {
                let code = payload.get("code").and_then(Value::as_str).unwrap_or("en");
                if !supported_locales().contains(&code) {
                    return Err(format!("Unsupported locale: {}", code));
                }
                self.settings.language = code.to_owned();
                self.persist_settings();
                msg = format!("Language set to {}", code);
            }
            "settings.reset" => {
                let prev = self.settings.recorded_steps.clone();
                let fresh = Self {
                    settings: SettingsDto {
                        theme: "light".to_owned(),
                        default_font: "Inter".to_owned(),
                        default_font_size: 11,
                        sheets_in_new: 1,
                        show_mini_toolbar: true,
                        calc_mode: "auto".to_owned(),
                        iterative: false,
                        max_iter: 100,
                        max_change: 0.001,
                        ref_style: "A1".to_owned(),
                        precision_as_displayed: false,
                        spell_check: true,
                        autosave: true,
                        autosave_interval: 60,
                        language: "en".to_owned(),
                        a11y_hints: true,
                        allow_plugins: true,
                        risk_badge_enabled: true,
                        show_gridlines: true,
                        show_headings: true,
                        show_formula_bar: true,
                        show_ruler: false,
                        show_comments: false,
                        show_formulas: false,
                        view_mode: "normal".to_owned(),
                        page_orientation: "landscape".to_owned(),
                        page_size: "A4".to_owned(),
                        page_margins: "normal".to_owned(),
                        print_area: String::new(),
                        page_scale: 100,
                        header_text: String::new(),
                        footer_text: "Page &P of &N".to_owned(),
                        macro_recording: false,
                        recorded_steps: prev,
                        csv_delimiter: ",".to_owned(),
                        csv_bom: true,
                        auto_filter_tables: true,
                        query_row_limit: 50_000,
                        auto_correct: true,
                        flag_duplicates: false,
                        backup_on_save: true,
                        default_save_format: "xlsx".to_owned(),
                        high_contrast: false,
                        reduced_motion: false,
                        aria_announcements: true,
                        protected_view: true,
                        allow_vba: false,
                        allow_udf: true,
                        hidden_ribbon_tabs: Vec::new(),
                        hidden_qat_items: Vec::new(),
                    },
                    ..Self::new_demo()
                };
                self.settings = fresh.settings;
                self.persist_settings();
                msg = "Options reset to defaults".to_owned();
            }

            other => {
                return Err(format!("Unknown command: {}", other));
            }
        }

        self.status_message = msg.clone();
        Ok(CommandResultDto {
            ok: true,
            message: msg,
            snapshot: self.snapshot(),
            data: extra_data,
        })
    }
}
