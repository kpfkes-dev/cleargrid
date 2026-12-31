use super::super::*;

impl StudioState {
    pub(super) fn dispatch_sheets_view(
        &mut self,
        cmd: &str,
        payload: &Value,
        _extra_data: &mut Option<Value>,
    ) -> Option<Result<CommandResultDto, String>> {
        let msg: String = match cmd {
            "insert.chart_bar" | "insert.chart_line" | "insert.chart_pie" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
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
                format!("Inserted {} chart ({})", ctype, range)
            }
            "insert.chart_delete" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                if self.active_extra().charts.iter().any(|c| c.id == id) {
                    self.push_undo();
                    self.active_extra_mut().charts.retain(|c| c.id != id);
                    self.dirty = true;
                }
                format!("Deleted chart #{}", id)
            }
            "insert.chart_move" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let id = payload.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                let sheet_name = self.active_sheet.clone();
                let will_update = self.active_extra().charts.iter().find(|c| c.id == id).is_some_and(|ch| {
                    payload.get("x").and_then(Value::as_f64).is_some_and(|x| (x as f32) != ch.x)
                        || payload.get("y").and_then(Value::as_f64).is_some_and(|y| (y as f32) != ch.y)
                        || payload.get("w").and_then(Value::as_f64).is_some_and(|w| (w as f32).max(240.0) != ch.w)
                        || payload.get("h").and_then(Value::as_f64).is_some_and(|h| (h as f32).max(150.0) != ch.h)
                        || payload.get("title").and_then(Value::as_str).is_some_and(|t| {
                            let t = t.trim();
                            !t.is_empty() && t != ch.title
                        })
                        || payload.get("chartType").and_then(Value::as_str).is_some_and(|ct| ct != ch.chart_type)
                        || payload.get("range").and_then(Value::as_str).is_some_and(|r| {
                            let r = r.trim();
                            !r.is_empty() && r != ch.range
                        })
                });
                if will_update {
                    self.push_undo();
                    if let Some(ch) = self.active_extra_mut().charts.iter_mut().find(|c| c.id == id) {
                        if let Some(x) = payload.get("x").and_then(Value::as_f64) { ch.x = x as f32; }
                        if let Some(y) = payload.get("y").and_then(Value::as_f64) { ch.y = y as f32; }
                        if let Some(w) = payload.get("w").and_then(Value::as_f64) { ch.w = (w as f32).max(240.0); }
                        if let Some(h) = payload.get("h").and_then(Value::as_f64) { ch.h = (h as f32).max(150.0); }
                        if let Some(title) = payload.get("title").and_then(Value::as_str) {
                            let t = title.trim();
                            if !t.is_empty() { ch.title = t.to_owned(); }
                        }
                        if let Some(ct) = payload.get("chartType").and_then(Value::as_str) {
                            ch.chart_type = ct.to_owned();
                        }
                        if let Some(rng) = payload.get("range").and_then(Value::as_str) {
                            let r = rng.trim();
                            if !r.is_empty() {
                                ch.range = r.to_owned();
                                ch.subtitle = format!("{}!{}", sheet_name, r);
                            }
                        }
                    }
                    self.dirty = true;
                }
                format!("Updated chart #{}", id)
            }
            "insert.sparkline" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let rng = payload.get("range").and_then(Value::as_str).unwrap_or("B2:B7").to_owned();
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                self.active_extra_mut().meta.entry((r, c)).or_default().sparkline_range = Some(rng.clone());
                self.dirty = true;
                format!("Inserted sparkline ({}) at {}", rng, addr_a1(r, c))
            }
            "insert.checkbox" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let (r0, c0, r1, c1) = self.selection_bounds();
                let area = u64::from(r1.saturating_sub(r0).saturating_add(1))
                    .saturating_mul(u64::from(c1.saturating_sub(c0).saturating_add(1)));
                if area > 100_000 {
                    return Some(Err(format!(
                        "Selection too large for checkboxes ({area} cells; max 100,000)."
                    )));
                }
                self.push_undo();
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        self.active_extra_mut().meta.entry((r, c)).or_default().checkbox = Some(false);
                        self.active_extra_mut().raw_cells.insert((r, c), "FALSE".to_owned());
                    }
                }
                self.dirty = true;
                self.recalc_all();
                format!("Inserted checkbox at {}", range_a1(r0, c0, r1, c1))
            }
            "insert.link" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let url = payload.get("url").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                let text = payload.get("text").and_then(Value::as_str).unwrap_or(&url).to_owned();
                if url.is_empty() {
                    return Some(Err("URL cannot be empty".to_owned()));
                }
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let m = self.active_extra_mut().meta.entry((r, c)).or_default();
                m.hyperlink = Some(url.clone());
                m.fg_color = "#2563EB".to_owned();
                m.underline = true;
                self.active_extra_mut().raw_cells.insert((r, c), text);
                self.dirty = true;
                format!("Inserted link {}", url)
            }
            "insert.symbol" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                let sym = payload.get("symbol").and_then(Value::as_str).unwrap_or("±");
                let (r, c) = (self.active_row, self.active_col);
                self.push_undo();
                let cur = self.active_extra().raw_cells.get(&(r, c)).cloned().unwrap_or_default();
                self.active_extra_mut().raw_cells.insert((r, c), format!("{}{}", cur, sym));
                self.dirty = true;
                format!("Inserted symbol {}", sym)
            }
            "insert.header_footer" => {
                if let Some(h) = payload.get("header").and_then(Value::as_str) {
                    self.settings.header_text = h.to_owned();
                }
                if let Some(f) = payload.get("footer").and_then(Value::as_str) {
                    self.settings.footer_text = f.to_owned();
                }
                "Updated header / footer".to_owned()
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
                format!("Added sheet {}", name)
            }
            "draw.tool" => {
                self.draw_tool = payload.get("tool").and_then(Value::as_str).unwrap_or("select").to_owned();
                format!("Draw tool: {}", self.draw_tool)
            }
            "draw.color" => {
                self.draw_color = payload.get("color").and_then(Value::as_str).unwrap_or("#0F7643").to_owned();
                format!("Ink color: {}", self.draw_color)
            }
            "draw.stroke_add" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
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
                    self.push_undo();
                    let id = self.next_id;
                    self.next_id += 1;
                    let width = payload.get("width").and_then(Value::as_f64).unwrap_or(2.2) as f32;
                    let color = self.draw_color.clone();
                    let tool = self.draw_tool.clone();
                    self.active_extra_mut().strokes.push(DrawingStrokeDto { id, tool, color, width, points: pts });
                    self.dirty = true;
                }
                "Added ink stroke".to_owned()
            }
            "draw.clear" => {
                if let Err(e) = self.check_not_protected() {
                    return Some(Err(e));
                }
                if !self.active_extra().strokes.is_empty() {
                    self.push_undo();
                    self.active_extra_mut().strokes.clear();
                    self.dirty = true;
                }
                "Cleared all ink strokes".to_owned()
            }
            "page.orientation" => {
                let next = payload
                    .get("value")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| if self.settings.page_orientation == "portrait" { "landscape" } else { "portrait" }.to_owned());
                self.settings.page_orientation = next.clone();
                format!("Orientation: {}", next)
            }
            "page.size" => {
                self.settings.page_size = payload.get("value").and_then(Value::as_str).unwrap_or("A4").to_owned();
                format!("Paper size: {}", self.settings.page_size)
            }
            "page.margins" => {
                self.settings.page_margins = payload.get("value").and_then(Value::as_str).unwrap_or("normal").to_owned();
                format!("Margins: {}", self.settings.page_margins)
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
                format!("Print Area set to {}", rng)
            }
            "page.scale" => {
                let sc = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(25, 200) as u16;
                self.settings.page_scale = sc;
                format!("Print scale {}%", sc)
            }
            "view.mode" => {
                self.settings.view_mode = payload.get("mode").and_then(Value::as_str).unwrap_or("normal").to_owned();
                format!("View mode: {}", self.settings.view_mode)
            }
            "view.gridlines" => {
                self.settings.show_gridlines = !self.settings.show_gridlines;
                format!("Gridlines {}", if self.settings.show_gridlines { "ON" } else { "OFF" })
            }
            "view.headings" => {
                self.settings.show_headings = !self.settings.show_headings;
                format!("Headings {}", if self.settings.show_headings { "ON" } else { "OFF" })
            }
            "view.formula_bar" => {
                self.settings.show_formula_bar = !self.settings.show_formula_bar;
                format!("Formula bar {}", if self.settings.show_formula_bar { "ON" } else { "OFF" })
            }
            "view.ruler" => {
                self.settings.show_ruler = !self.settings.show_ruler;
                format!("Ruler {}", if self.settings.show_ruler { "ON" } else { "OFF" })
            }
            "view.freeze_top_row" => {
                if (self.active_extra().freeze_rows, self.active_extra().freeze_cols) != (1, 0) {
                    self.push_undo();
                    self.active_extra_mut().freeze_rows = 1;
                    self.active_extra_mut().freeze_cols = 0;
                    self.dirty = true;
                }
                "Froze top row".to_owned()
            }
            "view.freeze_first_col" => {
                if (self.active_extra().freeze_rows, self.active_extra().freeze_cols) != (0, 1) {
                    self.push_undo();
                    self.active_extra_mut().freeze_rows = 0;
                    self.active_extra_mut().freeze_cols = 1;
                    self.dirty = true;
                }
                "Froze first column".to_owned()
            }
            "view.freeze_panes" => {
                let r = self.active_row;
                let c = self.active_col;
                if (self.active_extra().freeze_rows, self.active_extra().freeze_cols) != (r, c) {
                    self.push_undo();
                    self.active_extra_mut().freeze_rows = r;
                    self.active_extra_mut().freeze_cols = c;
                    self.dirty = true;
                }
                format!("Froze panes at {}", addr_a1(r, c))
            }
            "view.unfreeze" => {
                if (self.active_extra().freeze_rows, self.active_extra().freeze_cols) != (0, 0) {
                    self.push_undo();
                    self.active_extra_mut().freeze_rows = 0;
                    self.active_extra_mut().freeze_cols = 0;
                    self.dirty = true;
                }
                "Unfroze panes".to_owned()
            }
            "view.zoom" => {
                let z = payload.get("value").and_then(Value::as_u64).unwrap_or(100).clamp(50, 200) as u16;
                self.zoom = z;
                format!("Zoom {}%", z)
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
                format!("Theme: {}", next)
            }
            "sheet.select" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                if !self.sheets_order.iter().any(|s| s == name) {
                    return Some(Err(format!("Sheet not found: {}", name)));
                }
                self.active_sheet = name.to_owned();
                self.trace_precedents.clear();
                self.trace_dependents.clear();
                self.trace_mode = "none".to_owned();
                self.sync_pivot_to_active_sheet();
                format!("Switched to {}", name)
            }
            "sheet.rename" => {
                let old = payload.get("oldName").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                if self.extras.get(&old).is_some_and(|e| e.protected) {
                    return Some(Err(format!(
                        "Sheet '{}' is protected. Unprotect before renaming.",
                        old
                    )));
                }
                let new_name = payload.get("newName").and_then(Value::as_str).unwrap_or("").trim().to_owned();
                if let Err(e) = self.validate_sheet_name(&new_name, Some(&old)) {
                    return Some(Err(e));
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
                if self.pivot.source_sheet.to_lowercase() == old.to_lowercase() {
                    self.pivot.source_sheet = new_name.clone();
                }
                self.rewrite_sheet_name_refs(&old, &new_name);
                self.dirty = true;
                self.recalc_all();
                format!("Renamed {} to {}", old, new_name)
            }
            "sheet.delete" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                if self.sheets_order.len() <= 1 {
                    return Some(Err("Cannot delete the last sheet".to_owned()));
                }
                if self.extras.get(&name).is_some_and(|e| e.protected) {
                    return Some(Err(format!(
                        "Sheet '{}' is protected. Unprotect before deleting.",
                        name
                    )));
                }
                self.push_undo();
                self.sheets_order.retain(|s| s != &name);
                self.extras.remove(&name);
                self.calc_cache.remove(&name);
                self.rewrite_deleted_sheet_refs(&name);
                if self.active_sheet == name {
                    self.active_sheet = self.sheets_order[0].clone();
                }
                self.dirty = true;
                self.recalc_all();
                format!("Deleted sheet {}", name)
            }
            "sheet.move" => {
                let name = payload.get("name").and_then(Value::as_str).unwrap_or(&self.active_sheet).to_owned();
                let delta = payload.get("delta").and_then(Value::as_i64).unwrap_or(0);
                if let Some(pos) = self.sheets_order.iter().position(|s| s == &name) {
                    let next = (pos as i64 + delta).clamp(0, (self.sheets_order.len() - 1) as i64) as usize;
                    if next != pos {
                        self.push_undo();
                        let item = self.sheets_order.remove(pos);
                        self.sheets_order.insert(next, item);
                        self.dirty = true;
                    }
                }
                format!("Moved sheet {}", name)
            }
            "settings.save" => {
                if let Some(v) = payload.get("theme").and_then(Value::as_str) { self.settings.theme = ThemeMode::parse(v).as_str().to_owned(); }
                if let Some(v) = payload.get("defaultFont").and_then(Value::as_str) { self.settings.default_font = v.to_owned(); }
                if let Some(v) = payload.get("defaultFontSize").and_then(Value::as_u64) { self.settings.default_font_size = u16::from(settings_engine::clamp_font_size(v as u32)); }
                if let Some(v) = payload.get("sheetsInNew").and_then(Value::as_u64) { self.settings.sheets_in_new = u32::from(settings_engine::clamp_sheet_count(v as u32)); }
                if let Some(v) = payload.get("showMiniToolbar").and_then(Value::as_bool) { self.settings.show_mini_toolbar = v; }
                if let Some(v) = payload.get("calcMode").and_then(Value::as_str) { self.settings.calc_mode = CalcMode::from_xml(v).as_xml().to_owned(); }
                if let Some(v) = payload.get("iterative").and_then(Value::as_bool) { self.settings.iterative = v; }
                if let Some(v) = payload.get("maxIter").and_then(Value::as_u64) { self.settings.max_iter = v.clamp(1, 32_767) as u32; }
                if let Some(v) = payload.get("maxChange").and_then(Value::as_f64) && v > 0.0 { self.settings.max_change = v; }
                if let Some(v) = payload.get("refStyle").and_then(Value::as_str) {
                    let _ = if v == "R1C1" { RefStyle::R1C1 } else { RefStyle::A1 };
                    self.settings.ref_style = if v == "R1C1" { "R1C1" } else { "A1" }.to_owned();
                }
                if let Some(v) = payload.get("precisionAsDisplayed").and_then(Value::as_bool) { self.settings.precision_as_displayed = v; }
                if let Some(v) = payload.get("spellCheck").and_then(Value::as_bool) { self.settings.spell_check = v; }
                if let Some(v) = payload.get("autosave").and_then(Value::as_bool) { self.settings.autosave = v; }
                if let Some(v) = payload.get("autosaveInterval").and_then(Value::as_u64) { self.settings.autosave_interval = settings_engine::clamp_autosave_secs(v as u32); }
                if let Some(v) = payload.get("language").and_then(Value::as_str)
                    && supported_locales().contains(&v) {
                        self.settings.language = v.to_owned();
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
                "Options saved".to_owned()
            }
            "settings.language" => {
                let code = payload.get("code").and_then(Value::as_str).unwrap_or("en");
                if !supported_locales().contains(&code) {
                    return Some(Err(format!("Unsupported locale: {}", code)));
                }
                self.settings.language = code.to_owned();
                self.persist_settings();
                format!("Language set to {}", code)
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
                "Options reset to defaults".to_owned()
            }
            _ => return None,
        };
        Some(self.finish_cmd(msg, None))
    }
}
