use super::super::*;

/// Updates the `sheet` attribute of a `<sheetProtection .../>` element in place,
/// preserving all other attributes (algorithm, hashValue, saltValue, etc.).
fn set_sheet_protection_xml_flag(xml: &str, enabled: bool) -> String {
    let flag = if enabled { "1" } else { "0" };
    let Some(start) = xml.find("<sheetProtection") else {
        return if enabled {
            "<sheetProtection sheet=\"1\" objects=\"1\" scenarios=\"1\"/>".to_owned()
        } else {
            format!("<sheetProtection sheet=\"{flag}\"/>")
        };
    };
    let Some(rel_end) = xml[start..].find('>') else {
        return xml.to_owned();
    };
    let tag_end = start + rel_end + 1;
    let tag = &xml[start..tag_end];
    let new_tag = if let Some(pos) = tag.find("sheet=") {
        let after = &tag[pos + 6..];
        let quote = after.chars().next().unwrap_or('"');
        if quote == '"' || quote == '\'' {
            if let Some(close) = after[1..].find(quote) {
                let val_end = pos + 6 + 1 + close;
                format!("{}{quote}{flag}{quote}{}", &tag[..pos + 6], &tag[val_end + 1..])
            } else {
                tag.to_owned()
            }
        } else {
            let end = after
                .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
                .unwrap_or(after.len());
            format!("{}{flag}{}", &tag[..pos + 6], &after[end..])
        }
    } else {
        const TAG: &str = "<sheetProtection";
        format!("{} sheet=\"{flag}\"{}", &tag[..TAG.len()], &tag[TAG.len()..])
    };
    format!("{}{}{}", &xml[..start], new_tag, &xml[tag_end..])
}

impl StudioState {
    pub(super) fn dispatch_files_review(
        &mut self,
        cmd: &str,
        payload: &Value,
        extra_data: &mut Option<Value>,
    ) -> Option<Result<CommandResultDto, String>> {
        let msg: String;
        match cmd {
            "file.new_blank" | "file.new_budget" | "file.new_tracker" | "file.new_schedule" => {
                if self.dirty && !payload.get("force").and_then(Value::as_bool).unwrap_or(false) {
                    return Some(Ok(CommandResultDto {
                        ok: false,
                        message: "Unsaved changes. Pass force: true to create a new workbook and discard them."
                            .to_owned(),
                        snapshot: self.snapshot(),
                        data: Some(json!({
                            "needsConfirmation": true,
                            "reason": "unsaved_changes",
                            "command": cmd,
                        })),
                    }));
                }
                self.create_from_template(cmd);
                msg = format!("Created {}", self.file_name);
            }
            "file.open" => {
                if self.dirty && !payload.get("force").and_then(Value::as_bool).unwrap_or(false) {
                    return Some(Ok(CommandResultDto {
                        ok: false,
                        message: "Unsaved changes. Pass force: true to open another workbook and discard them."
                            .to_owned(),
                        snapshot: self.snapshot(),
                        data: Some(json!({
                            "needsConfirmation": true,
                            "reason": "unsaved_changes",
                            "command": cmd,
                        })),
                    }));
                }
                let path = match payload.get("path").and_then(Value::as_str) {
                    Some(raw) => match Self::validate_file_path(raw, &["xlsx", "xltx", "cgrid", "csv", "tsv"]) {
                        Ok(p) => Some(p),
                        Err(e) => return Some(Err(e)),
                    },
                    None => rfd::FileDialog::new()
                        .add_filter("Spreadsheets", &["xlsx", "cgrid", "csv", "tsv"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().to_string()),
                };
                let Some(path) = path else {
                    return Some(Ok(CommandResultDto {
                        ok: true,
                        message: "Open cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    }));
                };
                if let Err(e) = self.open_path(&path) {
                    return Some(Err(e));
                }
                msg = format!("Opened {}", self.file_name);
            }
            "file.save" => {
                let path = match payload.get("path").and_then(Value::as_str) {
                    Some(raw) => match Self::validate_file_path(raw, &["xlsx", "cgrid", "csv", "tsv"]) {
                        Ok(p) => Some(p),
                        Err(e) => return Some(Err(e)),
                    },
                    None => self.file_path.clone().or_else(|| {
                        rfd::FileDialog::new()
                            .set_file_name(&self.file_name)
                            .add_filter("Excel Workbook", &["xlsx"])
                            .add_filter("ClearGrid Native", &["cgrid"])
                            .save_file()
                            .map(|p| p.to_string_lossy().to_string())
                    }),
                };
                let Some(path) = path else {
                    return Some(Ok(CommandResultDto {
                        ok: true,
                        message: "Save cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    }));
                };
                if let Err(e) = self.save_path(&path) {
                    return Some(Err(e));
                }
                msg = format!("Saved {}", self.file_name);
            }
            "file.save_as" => {
                let ext = "xlsx";
                let stem = Path::new(&self.file_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("ClearGrid_Workbook");
                let path = match payload.get("path").and_then(Value::as_str) {
                    Some(raw) => match Self::validate_file_path(raw, &[ext]) {
                        Ok(p) => Some(p),
                        Err(e) => return Some(Err(e)),
                    },
                    None => rfd::FileDialog::new()
                        .set_file_name(format!("{}.{}", stem, ext))
                        .add_filter("Excel Workbook", &["xlsx"])
                        .add_filter("ClearGrid Native", &["cgrid"])
                        .save_file()
                        .map(|p| p.to_string_lossy().to_string()),
                };
                let Some(path) = path else {
                    return Some(Ok(CommandResultDto {
                        ok: true,
                        message: "Save cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    }));
                };
                if let Err(e) = self.save_path(&path) {
                    return Some(Err(e));
                }
                msg = format!("Saved {}", self.file_name);
            }
            "file.export_xlsx" | "file.export_cgrid" | "file.export_csv" | "file.export_tsv" => {
                let ext = match cmd {
                    "file.export_cgrid" => "cgrid",
                    "file.export_csv" => "csv",
                    "file.export_tsv" => "tsv",
                    _ => "xlsx",
                };
                let stem = Path::new(&self.file_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("ClearGrid_Workbook");
                let path = match payload.get("path").and_then(Value::as_str) {
                    Some(raw) => match Self::validate_file_path(raw, &[ext]) {
                        Ok(p) => Some(p),
                        Err(e) => return Some(Err(e)),
                    },
                    None => rfd::FileDialog::new()
                        .set_file_name(format!("{}.{}", stem, ext))
                        .add_filter(ext.to_uppercase(), &[ext])
                        .save_file()
                        .map(|p| p.to_string_lossy().to_string()),
                };
                let Some(path) = path else {
                    return Some(Ok(CommandResultDto {
                        ok: true,
                        message: "Export cancelled".to_owned(),
                        snapshot: self.snapshot(),
                        data: None,
                    }));
                };
                if let Err(e) = self.export_copy(&path, ext) {
                    return Some(Err(e));
                }
                if ext == "cgrid" {
                    let mut omitted: Vec<&str> = Vec::new();
                    if self.extras.values().any(|e| !e.meta.is_empty()) {
                        omitted.push("styles");
                    }
                    if self.extras.values().any(|e| !e.cond_rules.is_empty()) {
                        omitted.push("conditional formatting");
                    }
                    if self
                        .extras
                        .values()
                        .any(|e| !e.data_validations.is_empty() || e.pkg_data_validations_xml.is_some())
                    {
                        omitted.push("data validation");
                    }
                    if self
                        .extras
                        .values()
                        .any(|e| e.protected || e.pkg_sheet_protection_xml.is_some())
                    {
                        omitted.push("sheet protection");
                    }
                    let lossy = if omitted.is_empty() {
                        String::new()
                    } else {
                        format!("; omitted: {}", omitted.join(", "))
                    };
                    msg = format!(
                        "Exported {} (.cgrid data only; source workbook preserved{lossy})",
                        path
                    );
                    *extra_data = Some(json!({
                        "path": path,
                        "exportOnly": true,
                        "sourcePreserved": true,
                        "lossy": !omitted.is_empty(),
                        "omitted": omitted,
                    }));
                } else {
                    msg = format!("Exported {}", path);
                    *extra_data = Some(json!({
                        "path": path,
                        "exportOnly": true,
                        "sourcePreserved": true,
                    }));
                }
            }
            "file.print" => {
                *extra_data = Some(json!({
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
                    return Some(Err(format!("Recent file not found: {}", path)));
                }
            }
            "formulas.insert_fn" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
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
                    return Some(Err("Name cannot be empty".to_owned()));
                }
                self.push_undo();
                let name_lo = name.to_lowercase();
                if let Some(nr) = self.named_ranges.iter_mut().find(|n| n.name.to_lowercase() == name_lo) {
                    nr.refers_to = refers.clone();
                } else {
                    self.named_ranges.push(NamedRangeDto { name: name.clone(), refers_to: refers.clone() });
                }
                if let Some(pn) = self.pkg_defined_names.iter_mut().find(|n| n.name.to_lowercase() == name_lo) {
                    pn.refers_to = refers.clone();
                } else {
                    self.pkg_defined_names.push(NamedRange::workbook(name.clone(), refers.clone()));
                }
                self.dirty = true;
                msg = format!("Defined name {} = {}", name, refers);
            }
            "formulas.delete_name" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                let name_lo = name.to_lowercase();
                let in_ui = self.named_ranges.iter().any(|n| n.name.to_lowercase() == name_lo);
                let in_pkg = self.pkg_defined_names.iter().any(|n| n.name.to_lowercase() == name_lo);
                if in_ui || in_pkg {
                    self.push_undo();
                    self.named_ranges.retain(|n| n.name.to_lowercase() != name_lo);
                    self.pkg_defined_names.retain(|n| n.name.to_lowercase() != name_lo);
                    self.dirty = true;
                    msg = format!("Deleted name {}", name);
                } else {
                    msg = format!("Name not found: {}", name);
                }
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
                let val = match serde_json::to_value(&rep) {
                    Ok(v) => v,
                    Err(e) => return Some(Err(e.to_string())),
                };
                *extra_data = Some(val);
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
            "review.comment_add" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let text = payload.get("text").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let (r, c) = (self.active_row, self.active_col);
                let next = if text.is_empty() { None } else { Some(text.clone()) };
                let prev = self.active_extra().meta.get(&(r, c)).and_then(|m| m.comment.clone());
                if prev != next {
                    self.push_undo();
                    let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                    m.comment = next;
                    self.dirty = true;
                }
                msg = format!("{} comment on {}", if text.is_empty() { "Removed" } else { "Saved" }, addr_a1(r, c));
            }
            "review.comment_delete" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let addr = payload.get("addr").and_then(Value::as_str);
                let rc = addr.and_then(parse_a1).unwrap_or((self.active_row, self.active_col));
                let has_comment = self.active_extra().meta.get(&rc).and_then(|m| m.comment.as_ref()).is_some();
                if has_comment {
                    self.push_undo();
                    if let Some(m) = self.active_extra_mut().meta.get_mut(&rc) {
                        m.comment = None;
                    }
                    self.dirty = true;
                }
                msg = format!("Deleted comment on {}", addr_a1(rc.0, rc.1));
            }
            "review.comments_toggle" => {
                self.settings.show_comments = !self.settings.show_comments;
                msg = format!("Comments {}", if self.settings.show_comments { "shown" } else { "hidden" });
            }
            "review.protect_toggle" => {
                let sh_name = self.active_sheet.clone();
                self.push_undo();
                let ex = self.active_extra_mut();
                ex.protected = !ex.protected;
                let prot = ex.protected;
                let existing = ex.pkg_sheet_protection_xml.take();
                ex.pkg_sheet_protection_xml = match existing {
                    Some(xml) => Some(Arc::new(set_sheet_protection_xml_flag(&xml, prot))),
                    None if prot => Some(Arc::new(
                        "<sheetProtection sheet=\"1\" objects=\"1\" scenarios=\"1\"/>".to_owned(),
                    )),
                    None => None,
                };
                self.dirty = true;
                msg = format!("Sheet {} {}", sh_name, if prot { "protected" } else { "unprotected" });
            }
            "review.risk_audit" => {
                let risk = self.compute_risk_findings();
                let (score, label, findings) = (&risk.0, &risk.1, &risk.2);
                *extra_data = Some(json!({ "score": score, "label": label, "findings": findings }));
                msg = format!("Risk Audit complete: {} findings ({})", findings.len(), label);
            }
            "review.pr_accept_all" => {
                if let Some(br) = self.pr_branch.as_ref()
                    && let Some(prot_diff) = br
                        .diffs
                        .iter()
                        .filter(|d| d.accepted.is_none())
                        .find(|d| self.extras.get(&d.sheet).is_some_and(|e| e.protected))
                    {
                        return Some(Err(format!(
                            "Sheet '{}' is protected. Unprotect before accepting changes.",
                            prot_diff.sheet
                        )));
                    }
                let pending = self
                    .pr_branch
                    .as_ref()
                    .map(|br| br.diffs.iter().filter(|d| d.accepted.is_none()).count())
                    .unwrap_or(0);
                if pending > 0 {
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
                } else {
                    msg = if self.pr_branch.is_some() {
                        "No pending agent changes".to_owned()
                    } else {
                        "No active agent PR branch".to_owned()
                    };
                }
            }
            "review.pr_reject_all" => {
                let pending = self
                    .pr_branch
                    .as_ref()
                    .map(|br| br.diffs.iter().filter(|d| d.accepted.is_none()).count())
                    .unwrap_or(0);
                if pending > 0 {
                    self.push_undo();
                    if let Some(br) = self.pr_branch.as_mut() {
                        for d in &mut br.diffs {
                            if d.accepted.is_none() {
                                d.accepted = Some(false);
                            }
                        }
                    }
                    msg = "Rejected all pending agent changes".to_owned();
                } else {
                    msg = if self.pr_branch.is_some() {
                        "No pending agent changes".to_owned()
                    } else {
                        "No active agent PR branch".to_owned()
                    };
                }
            }
            "review.pr_accept_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("").to_owned();
                let sheet = payload
                    .get("sheet")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_sheet.clone());
                let exists = self
                    .pr_branch
                    .as_ref()
                    .is_some_and(|br| br.diffs.iter().any(|d| d.addr == addr && d.sheet == sheet));
                if !exists {
                    return Some(Err(format!("PR diff not found for {}!{}", sheet, addr)));
                }
                if self.extras.get(&sheet).is_some_and(|e| e.protected) {
                    return Some(Err(format!(
                        "Sheet '{}' is protected. Unprotect before accepting changes.",
                        sheet
                    )));
                }
                self.push_undo();
                let mut applied = None;
                if let Some(br) = self.pr_branch.as_mut()
                    && let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                        d.accepted = Some(true);
                        applied = Some((d.sheet.clone(), d.addr.clone(), d.after.clone()));
                    }
                if let Some((sh, a, after)) = applied {
                    if let Some((r, c)) = parse_a1(&a) {
                        self.extras.entry(sh.clone()).or_default().raw_cells.insert((r, c), after);
                    }
                    self.dirty = true;
                    self.recalc_all();
                    msg = format!("Accepted {}!{}", sh, a);
                } else {
                    return Some(Err(format!("PR diff not found for {}!{}", sheet, addr)));
                }
            }
            "review.pr_reject_cell" => {
                let addr = payload.get("addr").and_then(Value::as_str).unwrap_or("").to_owned();
                let sheet = payload
                    .get("sheet")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_sheet.clone());
                if let Some(br) = self.pr_branch.as_ref() {
                    if !br.diffs.iter().any(|d| d.addr == addr && d.sheet == sheet) {
                        return Some(Err(format!("PR diff not found for {}!{}", sheet, addr)));
                    }
                    self.push_undo();
                    if let Some(br) = self.pr_branch.as_mut()
                        && let Some(d) = br.diffs.iter_mut().find(|d| d.addr == addr && d.sheet == sheet) {
                            d.accepted = Some(false);
                        }
                    msg = format!("Rejected {}!{}", sheet, addr);
                } else {
                    return Some(Err("No active agent PR branch".to_owned()));
                }
            }
            "review.pr_create_demo" => {
                self.seed_demo_pr_branch();
                msg = "Loaded agent branch PR #42".to_owned();
            }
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
            _ => return None,
        }
        Some(self.finish_cmd(msg, extra_data.take()))
    }
}
