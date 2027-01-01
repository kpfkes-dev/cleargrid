use super::*;

impl StudioState {
    pub fn selection_bounds(&self) -> (u32, u32, u32, u32) {
        (
            self.sel_r0.min(self.sel_r1),
            self.sel_c0.min(self.sel_c1),
            self.sel_r0.max(self.sel_r1),
            self.sel_c0.max(self.sel_c1),
        )
    }

    pub(super) fn compute_stats(&self) -> SelectionStatsDto {
        let (r0, c0, r1, c1) = self.selection_bounds();
        let key = StatsCacheKey {
            generation: self.content_generation,
            sheet: self.active_sheet.clone(),
            r0,
            c0,
            r1,
            c1,
        };
        if let Some(entry) = self.stats_cache.borrow().as_ref()
            && entry.key == key
        {
            return entry.stats.clone();
        }
        let stats = self.compute_stats_uncached(r0, c0, r1, c1);
        *self.stats_cache.borrow_mut() = Some(StatsCacheEntry {
            key,
            stats: stats.clone(),
        });
        stats
    }

    fn compute_stats_uncached(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> SelectionStatsDto {
        const MAX_STATS_POPULATED: usize = 100_000;
        let mut count = 0usize;
        let mut num_count = 0usize;
        let mut sum = 0.0f64;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut truncated = false;
        let sheet = &self.active_sheet;
        if let Some(ex) = self.extras.get(sheet) {
            let cache = self.calc_cache.get(sheet);
            for (&(r, c), raw) in ex.raw_cells.range((r0, 0)..=(r1, u32::MAX)) {
                if c < c0 || c > c1 || raw.is_empty() {
                    continue;
                }
                if count >= MAX_STATS_POPULATED {
                    truncated = true;
                    break;
                }
                count += 1;
                if let Some(CellValue::Number(n)) = cache.and_then(|m| m.get(&(r, c)))
                    && n.is_finite()
                {
                    num_count += 1;
                    sum += *n;
                    min = min.min(*n);
                    max = max.max(*n);
                }
            }
        }
        SelectionStatsDto {
            count,
            num_count,
            sum,
            average: if num_count > 0 { sum / num_count as f64 } else { 0.0 },
            min: if num_count > 0 { min } else { 0.0 },
            max: if num_count > 0 { max } else { 0.0 },
            truncated,
        }
    }

    pub(super) fn compute_risk_findings(&self) -> Arc<(u32, String, Vec<RiskFindingDto>)> {
        if let Some(entry) = self.risk_cache.borrow().as_ref()
            && entry.generation == self.content_generation
            && entry.sheet == self.active_sheet
        {
            return Arc::clone(&entry.value);
        }
        let value = Arc::new(self.compute_risk_findings_uncached());
        *self.risk_cache.borrow_mut() = Some(RiskCacheEntry {
            generation: self.content_generation,
            sheet: self.active_sheet.clone(),
            value: Arc::clone(&value),
        });
        value
    }

    fn compute_risk_findings_uncached(&self) -> (u32, String, Vec<RiskFindingDto>) {
        let mut inputs = Vec::new();
        let mut eval_errors: Vec<(String, String, String)> = Vec::new();
        for s_name in &self.sheets_order {
            if let Some(ex) = self.extras.get(s_name) {
                let cells: Vec<(String, String)> = ex
                    .raw_cells
                    .iter()
                    .map(|(&(r, c), raw)| (addr_a1(r, c), raw.clone()))
                    .collect();
                let hidden = ex.pkg_visibility.eq_ignore_ascii_case("hidden")
                    || ex.pkg_visibility.eq_ignore_ascii_case("veryhidden");
                inputs.push(RiskSheetInput {
                    name: s_name.clone(),
                    hidden,
                    cells,
                });
            }
            if let Some(cache) = self.calc_cache.get(s_name) {
                for (&(r, c), val) in cache {
                    if let CellValue::Error(err) = val {
                        eval_errors.push((s_name.clone(), addr_a1(r, c), err.as_str().to_owned()));
                    }
                }
            }
        }
        let report = audit_workbook_risk_with_errors(&inputs, &eval_errors);
        let mut findings: Vec<RiskFindingDto> = report
            .findings
            .iter()
            .map(|f| {
                let (sh, cell) = f
                    .location
                    .split_once('!')
                    .unwrap_or((&self.active_sheet, &f.location));
                RiskFindingDto {
                    severity: match f.severity {
                        RiskSeverity::Critical => "HIGH",
                        RiskSeverity::Warning => "MED",
                        RiskSeverity::Info => "LOW",
                    }
                    .to_owned(),
                    message: f.message.clone(),
                    sheet: sh.to_owned(),
                    cell: cell.to_owned(),
                }
            })
            .collect();

        // Add unused named range detection
        for nr in &self.named_ranges {
            let needle = nr.name.to_ascii_uppercase();
            let used = self.extras.values().any(|ex| {
                ex.raw_cells
                    .values()
                    .any(|raw| raw.starts_with('=') && raw.to_ascii_uppercase().contains(&needle))
            });
            if !used {
                let (sh, cell) = nr
                    .refers_to
                    .split_once('!')
                    .unwrap_or((&self.active_sheet, &nr.refers_to));
                let first_cell = cell.split(':').next().unwrap_or("A1").replace('$', "");
                findings.push(RiskFindingDto {
                    severity: "LOW".to_owned(),
                    message: format!("Unused named range {}", nr.name),
                    sheet: sh.to_owned(),
                    cell: first_cell,
                });
            }
        }
        let score = report.risk_score as u32;
        let label = if findings.iter().any(|f| f.severity == "HIGH") {
            "Medium"
        } else if !findings.is_empty() {
            "Low"
        } else {
            "Clean"
        };
        let display_score = if findings.is_empty() { 0 } else { (findings.len() as u32).max(score / 10) };
        (display_score, label.to_owned(), findings)
    }

    fn build_chart_dto(&self, spec: &ChartSpecInternal) -> ChartDto {
        let mut labels = Vec::new();
        let mut series = Vec::new();
        let mut bounds = parse_range(&spec.range);
        if let Some((r0, c0, r1, c1)) = bounds {
            if r1 <= r0 || c1 <= c0 {
                bounds = Some(self.detect_table_bounds());
            }
        } else {
            bounds = Some(self.detect_table_bounds());
        }
        if let Some((r0, c0, r1, c1)) = bounds {
            let ex = self.active_extra();
            let cache = self.calc_cache.get(&self.active_sheet);
            let mut valid_rows = Vec::new();
            for r in (r0 + 1)..=r1 {
                let lbl = ex.raw_cells.get(&(r, c0)).cloned().unwrap_or_default();
                let low = lbl.to_ascii_lowercase();
                if lbl.trim().is_empty() || low.contains("subtotal") || low.contains("total") {
                    continue;
                }
                let has_any_num = ((c0 + 1)..=c1).any(|c| matches!(cache.and_then(|m| m.get(&(r, c))), Some(CellValue::Number(n)) if n.is_finite()));
                if has_any_num {
                    valid_rows.push((r, lbl));
                }
            }
            for (_, lbl) in &valid_rows {
                labels.push(lbl.clone());
            }
            let palette = ["#0F7643", "#2563EB", "#D97706", "#7C3AED", "#DC2626"];
            let mut si = 0usize;
            for c in (c0 + 1)..=c1 {
                let has_col_num = valid_rows
                    .iter()
                    .any(|(r, _)| matches!(cache.and_then(|m| m.get(&(*r, c))), Some(CellValue::Number(n)) if n.is_finite()));
                if !has_col_num {
                    continue;
                }
                let name = ex
                    .raw_cells
                    .get(&(r0, c))
                    .cloned()
                    .unwrap_or_else(|| format!("Series {}", si + 1));
                let vals: Vec<f64> = valid_rows
                    .iter()
                    .map(|(r, _)| match cache.and_then(|m| m.get(&(*r, c))) {
                        Some(CellValue::Number(n)) if n.is_finite() => *n,
                        _ => 0.0,
                    })
                    .collect();
                series.push(ChartSeriesDto {
                    name,
                    color: palette[si % palette.len()].to_owned(),
                    values: vals,
                });
                si += 1;
            }
        }
        ChartDto {
            id: spec.id,
            title: spec.title.clone(),
            subtitle: spec.subtitle.clone(),
            chart_type: spec.chart_type.clone(),
            range: spec.range.clone(),
            x: spec.x,
            y: spec.y,
            w: spec.w,
            h: spec.h,
            labels,
            series,
        }
    }

    fn locale_spec(&self) -> LocaleSpec {
        locale_spec(&self.settings.language)
    }

    fn build_locale_dto(loc: &LocaleSpec) -> LocaleInfoDto {
        let (name, native) = locale_display_names(loc.code);
        LocaleInfoDto {
            code: loc.code.to_owned(),
            name: name.to_owned(),
            native_name: native.to_owned(),
            direction: match loc.direction {
                Direction::Rtl => "rtl",
                Direction::Ltr => "ltr",
            }
            .to_owned(),
            decimal_sep: loc.separators.decimal.to_string(),
            arg_sep: loc.separators.argument.to_string(),
            thousands_sep: loc.separators.thousands.to_string(),
        }
    }

    fn ui_strings(&self, loc: &LocaleSpec) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        let en = locale_spec("en");
        for (k, v) in en.ui {
            map.insert((*k).to_owned(), (*v).to_owned());
        }
        for (k, v) in loc.ui {
            map.insert((*k).to_owned(), (*v).to_owned());
        }
        map
    }

    /// Returns the merged UI string table, rebuilding it only when the active
    /// language changes.
    fn cached_ui_strings(&self, loc: &LocaleSpec) -> Arc<BTreeMap<String, String>> {
        if let Some(entry) = self.ui_strings_cache.borrow().as_ref()
            && entry.language == self.settings.language
        {
            return Arc::clone(&entry.map);
        }
        let map = Arc::new(self.ui_strings(loc));
        *self.ui_strings_cache.borrow_mut() = Some(UiStringsCacheEntry {
            language: self.settings.language.clone(),
            map: Arc::clone(&map),
        });
        map
    }

    pub fn build_xray_report(&self) -> XRayReportDto {
        let sheet_name = self.active_sheet.clone();
        let target = format!("{}!{}", sheet_name, addr_a1(self.active_row, self.active_col));
        let raw = self
            .active_extra()
            .raw_cells
            .get(&(self.active_row, self.active_col))
            .cloned()
            .unwrap_or_default();
        let (display, _, _, _) = self.format_display(&sheet_name, (self.active_row, self.active_col));

        let mut env: BTreeMap<String, String> = BTreeMap::new();
        for (&rc, r) in &self.active_extra().raw_cells {
            env.insert(addr_a1(rc.0, rc.1), r.clone());
        }
        let get_val_f64 = |addr: &str| -> Option<f64> {
            let (r, c) = parse_a1(addr)?;
            match self.calc_cache.get(&sheet_name).and_then(|m| m.get(&(r, c))) {
                Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
                _ => None,
            }
        };
        let get_val_cv = |addr: &str| -> CellValue {
            if let Some((r, c)) = parse_a1(addr)
                && let Some(v) = self.calc_cache.get(&sheet_name).and_then(|m| m.get(&(r, c))) {
                    return v.clone();
                }
            CellValue::Empty
        };

        let mut steps = Vec::new();
        let mut precedents = Vec::new();
        let mut dependents = Vec::new();
        if raw.starts_with('=') {
            precedents = extract_cell_refs(&raw)
                .into_iter()
                .map(|(r, c)| addr_a1(r, c))
                .collect();
            let get_val_str = |addr: &str| -> Option<String> {
                let (r, c) = parse_a1(addr)?;
                self.calc_cache
                    .get(&sheet_name)
                    .and_then(|m| m.get(&(r, c)))
                    .map(cell_value_to_string)
            };
            let trace = xray_trace_formula(&raw, get_val_str, |expr| {
                let v = self.eval_formula_in_sheet(
                    self.sheets_order.iter().position(|s| s == &sheet_name).unwrap_or(0),
                    expr,
                );
                cell_value_to_string(&v)
            });
            let raw_steps = evaluate_formula_steps(&raw, get_val_f64);
            let is_arith_only = !raw_steps.is_empty()
                && !raw_steps.iter().any(|s| {
                    s.result == "#VALUE!"
                        && (s.underlined.contains(':')
                            || s.underlined.contains(',')
                            || s.underlined.contains('('))
                });
            if is_arith_only {
                for (i, step) in raw_steps.into_iter().enumerate() {
                    let is_err = step.result.starts_with('#');
                    steps.push(XRayStepDto {
                        index: i + 1,
                        label: step.expression,
                        detail: format!("Reduced: {}", step.underlined),
                        result: step.result,
                        is_error: is_err,
                        refs: precedents.clone(),
                    });
                }
            } else if !trace.steps.is_empty() {
                for (i, node) in trace.steps.iter().enumerate() {
                    steps.push(XRayStepDto {
                        index: i + 1,
                        label: node.expression.clone(),
                        detail: format!("Evaluated ({})", node.kind),
                        result: node.value.clone(),
                        is_error: node.error.is_some(),
                        refs: precedents.clone(),
                    });
                }
            } else {
                steps.push(XRayStepDto {
                    index: 1,
                    label: raw.clone(),
                    detail: format!("Result: {}", trace.final_value),
                    result: trace.final_value.clone(),
                    is_error: trace.error_origin.is_some(),
                    refs: precedents.clone(),
                });
            }
            let prec_vals: Vec<String> = precedents
                .iter()
                .map(|a| format!("{}={}", a, cell_value_to_string(&get_val_cv(a))))
                .collect();
            if !prec_vals.is_empty() {
                steps.insert(
                    0,
                    XRayStepDto {
                        index: 1,
                        label: format!("Resolve References ({})", precedents.len()),
                        detail: prec_vals.join(", "),
                        result: format!("{} inputs", precedents.len()),
                        is_error: false,
                        refs: precedents.clone(),
                    },
                );
                for (i, s) in steps.iter_mut().enumerate() {
                    s.index = i + 1;
                }
            }
        } else {
            steps.push(XRayStepDto {
                index: 1,
                label: "Literal Value".to_owned(),
                detail: format!("Cell {} holds a constant value.", target),
                result: display.clone(),
                is_error: false,
                refs: Vec::new(),
            });
        }

        let target_a1 = addr_a1(self.active_row, self.active_col);
        for (&rc, r) in &self.active_extra().raw_cells {
            if r.starts_with('=') && extract_cell_refs(r).contains(&(self.active_row, self.active_col)) {
                dependents.push(addr_a1(rc.0, rc.1));
            }
        }

        let risk = self.compute_risk_findings();

        // Heatmap: top slowest formula cells
        let mut heatmap = Vec::new();
        for (&rc, &us) in &self.active_extra().eval_us {
            let f = self.active_extra().raw_cells.get(&rc).cloned().unwrap_or_default();
            let up = f.to_ascii_uppercase();
            let volatile = up.contains("OFFSET(") || up.contains("INDIRECT(") || up.contains("NOW(") || up.contains("TODAY(") || up.contains("RAND");
            let dep_cnt = self
                .active_extra()
                .raw_cells
                .values()
                .filter(|r| r.starts_with('=') && extract_cell_refs(r).contains(&rc))
                .count();
            heatmap.push(HeatmapCellDto {
                addr: addr_a1(rc.0, rc.1),
                formula: f,
                eval_us: us,
                volatile,
                dependents: dep_cnt,
            });
        }
        heatmap.sort_by_key(|a| std::cmp::Reverse(a.eval_us));
        heatmap.truncate(12);

        let circular_ok = !self.detect_cycle_from(&sheet_name, (self.active_row, self.active_col));
        let _ = target_a1;

        XRayReportDto {
            target,
            formula: if raw.is_empty() { "(empty)".to_owned() } else { raw },
            result: display,
            eval_ms: self.active_eval_ms,
            circular_ok,
            precedents,
            dependents,
            steps,
            risk_score: risk.0,
            risk_label: risk.1.clone(),
            findings: risk.2.clone(),
            heatmap,
        }
    }

    pub fn snapshot(&self) -> WorkbookSnapshotDto {
        let sheet_name = self.active_sheet.clone();
        let ex = self.active_extra();
        let cache = self.calc_cache.get(&sheet_name);

        // Precompute min/max for conditional formatting bars/icon sets
        type CondStat<'a> = (u32, (u32, u32, u32, u32), &'a str, f64, f64);
        let mut cond_stats: Vec<CondStat<'_>> = Vec::new();
        for rule in &ex.cond_rules {
            if let Some(b) = parse_range(&rule.range) {
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                if let Some(cm) = cache {
                    for (&(r, c), val) in cm {
                        if r >= b.0 && r <= b.2 && c >= b.1 && c <= b.3
                            && let CellValue::Number(n) = val
                                && n.is_finite() {
                                    mn = mn.min(*n);
                                    mx = mx.max(*n);
                                }
                    }
                }
                if !mn.is_finite() {
                    mn = 0.0;
                    mx = 1.0;
                }
                cond_stats.push((rule.id, b, rule.preset.as_str(), mn, mx));
            }
        }

        let risk = self.compute_risk_findings();
        let (risk_score, risk_label, risk_findings) = (&risk.0, &risk.1, &risk.2);
        let mut risk_map: BTreeMap<String, String> = BTreeMap::new();
        for f in risk_findings.iter() {
            if f.sheet == sheet_name {
                risk_map.insert(f.cell.clone(), f.severity.clone());
            }
        }

        let mut pr_map: BTreeMap<String, String> = BTreeMap::new();
        if let Some(br) = &self.pr_branch {
            for d in &br.diffs {
                if d.sheet == sheet_name && d.accepted.is_none() {
                    pr_map.insert(d.addr.clone(), d.status.clone());
                }
            }
        }

        let spill_map = self.spill_origins.get(&sheet_name);
        let mut cells = Vec::new();
        let mut seen: BTreeSet<(u32, u32)> = BTreeSet::new();
        let empty_spill: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
        let spill_iter = spill_map.unwrap_or(&empty_spill);
        for &rc in ex.raw_cells.keys().chain(ex.meta.keys()).chain(spill_iter.keys()) {
            if !seen.insert(rc) {
                continue;
            }
            let addr = addr_a1(rc.0, rc.1);
            let raw = ex.raw_cells.get(&rc).cloned().unwrap_or_default();
            let (display, kind, is_formula, is_error) = self.format_display(&sheet_name, rc);
            let m = ex.meta.get(&rc).cloned().unwrap_or_default();
            let num_val = match cache.and_then(|cm| cm.get(&rc)) {
                Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
                _ => None,
            };

            let mut data_bar_pct = None;
            let mut data_bar_color = None;
            let mut icon_tier = None;
            let mut cond_fg = None;
            let mut cond_bg = None;
            for (_, b, preset, mn, mx) in &cond_stats {
                if rc.0 >= b.0 && rc.0 <= b.2 && rc.1 >= b.1 && rc.1 <= b.3
                    && let Some(nv) = num_val {
                        match *preset {
                            "data_bar_blue" => {
                                data_bar_pct = Some(cond_bar_fraction(nv, 0.0_f64.min(*mn), (*mx).max(0.01)));
                                data_bar_color = Some("#93C5FD".to_owned());
                            }
                            "data_bar_green" => {
                                data_bar_pct = Some(cond_bar_fraction(nv, 0.0_f64.min(*mn), (*mx).max(0.01)));
                                data_bar_color = Some("#86EFAC".to_owned());
                            }
                            "icon_set_arrows" => {
                                icon_tier = Some(if nv > 0.02 { 1 } else if nv < -0.02 { -1 } else { 0 });
                                cond_fg = Some(if nv > 0.02 {
                                    "#0F7643".to_owned()
                                } else if nv < -0.02 {
                                    "#DC2626".to_owned()
                                } else {
                                    "#D97706".to_owned()
                                });
                            }
                            "negative_red" if nv < 0.0 => {
                                cond_fg = Some("#DC2626".to_owned());
                                cond_bg = Some("#FEE2E2".to_owned());
                            }
                            "greater_than" if nv > 100.0 => {
                                cond_fg = Some("#0F7643".to_owned());
                                cond_bg = Some("#DCFCE7".to_owned());
                            }
                            _ => {}
                        }
                    }
            }

            let sparkline = m.sparkline_range.as_deref().and_then(|rng| {
                let (sr0, sc0, sr1, sc1) = parse_range(rng)?;
                let mut pts = Vec::new();
                if let Some(cm) = cache {
                    for (&(sr, sc), val) in cm {
                        if sr >= sr0 && sr <= sr1 && sc >= sc0 && sc <= sc1
                            && let CellValue::Number(n) = val
                                && n.is_finite() {
                                    pts.push(*n);
                                }
                    }
                }
                if pts.is_empty() { None } else { Some(pts) }
            });

            let merged_span = ex
                .merged
                .iter()
                .find(|m| m.0 == rc.0 && m.1 == rc.1)
                .and_then(|m| {
                    let rs = m.2.saturating_sub(m.0).saturating_add(1);
                    let cs = m.3.saturating_sub(m.1).saturating_add(1);
                    (u64::from(rs).saturating_mul(u64::from(cs)) <= 100_000).then_some((rs, cs))
                });

            let in_filter_row = ex
                .filter_range
                .map(|fr| rc.0 == fr.0 && rc.1 >= fr.1 && rc.1 <= fr.3)
                .unwrap_or(false);

            let trace_role = if self.trace_precedents.contains(&addr) {
                Some("precedent".to_owned())
            } else if self.trace_dependents.contains(&addr) {
                Some("dependent".to_owned())
            } else {
                None
            };

            cells.push(CellDto {
                row: rc.0,
                col: rc.1,
                addr: addr.clone(),
                raw,
                display,
                kind,
                is_formula,
                is_error,
                bold: m.bold,
                italic: m.italic,
                underline: m.underline,
                strikethrough: m.strikethrough,
                font_family: m.font_family,
                font_size: m.font_size,
                fg_color: m.fg_color,
                bg_color: m.bg_color,
                h_align: m.h_align,
                v_align: m.v_align,
                wrap: m.wrap,
                indent: m.indent,
                border: m.border,
                num_fmt: m.num_fmt,
                custom_fmt: m.custom_fmt,
                comment: m.comment,
                hyperlink: m.hyperlink,
                sparkline,
                checkbox: m.checkbox,
                data_bar_pct,
                data_bar_color,
                icon_tier,
                cond_fg,
                cond_bg,
                merged_span,
                in_filter_row,
                trace_role,
                pr_status: pr_map.get(&addr).cloned(),
                eval_us: ex.eval_us.get(&rc).copied(),
                has_risk: risk_map.get(&addr).cloned(),
                spill_origin: spill_iter.get(&rc).map(|&(or, oc)| addr_a1(or, oc)),
                underline_style: m.underline_style,
                superscript: m.superscript,
                subscript: m.subscript,
                text_rotation: m.text_rotation,
                shrink_to_fit: m.shrink_to_fit,
                reading_order: m.reading_order,
                pattern_type: m.pattern_type,
                pattern_color: m.pattern_color,
                locked: m.locked,
                hidden_formula: m.hidden_formula,
            });
        }

        let sheets: Vec<SheetSummaryDto> = self
            .sheets_order
            .iter()
            .map(|name| {
                let sex = self.extras.get(name);
                let cell_count = sex.map(|e| e.raw_cells.len()).unwrap_or(0);
                let formula_count = sex
                    .map(|e| e.raw_cells.values().filter(|r| r.starts_with('=')).count())
                    .unwrap_or(0);
                let error_count = self
                    .calc_cache
                    .get(name)
                    .map(|cm| cm.values().filter(|v| matches!(v, CellValue::Error(_))).count())
                    .unwrap_or(0);
                SheetSummaryDto {
                    name: name.clone(),
                    cell_count,
                    formula_count,
                    error_count,
                }
            })
            .collect();

        let mut filter_columns = Vec::new();
        let mut hidden_rows = ex.hidden_rows.clone();
        if let Some((fr0, fc0, fr1, fc1)) = ex.filter_range {
            for col in fc0..=fc1 {
                let label = ex.raw_cells.get(&(fr0, col)).cloned().unwrap_or_else(|| col_to_letters(col));
                let mut uniq = BTreeSet::new();
                let mut num_vals: Vec<f64> = Vec::new();
                let mut text_count = 0usize;
                for row in (fr0 + 1)..=fr1 {
                    let (disp, kind, _, _) = self.format_display(&sheet_name, (row, col));
                    uniq.insert(disp.clone());
                    if !disp.trim().is_empty() {
                        if let Some(CellValue::Number(n)) = cache.and_then(|cm| cm.get(&(row, col))) {
                            if n.is_finite() {
                                num_vals.push(*n);
                            }
                        } else if kind == "number" {
                            if let Some(n) = parse_numeric_text(&disp) {
                                num_vals.push(n);
                            }
                        } else if let Some(n) = parse_numeric_text(&disp) {
                            num_vals.push(n);
                        } else {
                            text_count += 1;
                        }
                    }
                }
                let data_type = if !num_vals.is_empty() && text_count == 0 {
                    "number".to_owned()
                } else {
                    "text".to_owned()
                };
                let avg = if num_vals.is_empty() {
                    0.0
                } else {
                    num_vals.iter().sum::<f64>() / num_vals.len() as f64
                };
                let top10_cutoff = if num_vals.is_empty() {
                    f64::INFINITY
                } else {
                    let mut sorted = num_vals.clone();
                    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
                    let k = 10usize.min(sorted.len());
                    sorted[k - 1]
                };
                let hidden = ex.filter_hidden.get(&col).cloned().unwrap_or_default();
                let condition = ex.filter_conditions.get(&col).cloned();
                let active = !hidden.is_empty() || condition.is_some();
                for row in (fr0 + 1)..=fr1 {
                    let (disp, _, _, _) = self.format_display(&sheet_name, (row, col));
                    if hidden.contains(&disp) {
                        hidden_rows.insert(row);
                        continue;
                    }
                    if let Some(cond) = &condition {
                        let cv = cache.and_then(|cm| cm.get(&(row, col)));
                        if !matches_filter_condition(cond, cv, &disp, avg, top10_cutoff) {
                            hidden_rows.insert(row);
                        }
                    }
                }
                filter_columns.push(FilterColumnDto {
                    col,
                    label,
                    unique_values: uniq.into_iter().collect(),
                    hidden_values: hidden.into_iter().collect(),
                    data_type,
                    active,
                    condition,
                });
            }
        }

        let comments: Vec<CommentDto> = ex
            .meta
            .iter()
            .filter_map(|(&rc, m)| {
                m.comment.as_ref().map(|txt| CommentDto {
                    addr: addr_a1(rc.0, rc.1),
                    text: txt.clone(),
                    author: m.comment_author.clone(),
                })
            })
            .collect();

        let charts: Vec<ChartDto> = ex.charts.iter().map(|c| self.build_chart_dto(c)).collect();

        let pr_branch = self.pr_branch.as_ref().map(|b| {
            let conflicts = b.diffs.iter().filter(|d| d.status.contains("Conflict") && d.accepted.is_none()).count();
            let pending = b.diffs.iter().filter(|d| d.accepted.is_none()).count();
            PrBranchDto {
                name: b.name.clone(),
                title: b.title.clone(),
                total: pending,
                conflicts,
                diffs: b.diffs.clone(),
            }
        });

        let (r0, c0, r1, c1) = self.selection_bounds();
        let active_meta = ex.meta.get(&(self.active_row, self.active_col));
        let is_hidden_formula = ex.protected && active_meta.map(|m| m.hidden_formula).unwrap_or(false);
        let active_raw = ex
            .raw_cells
            .get(&(self.active_row, self.active_col))
            .cloned()
            .or_else(|| {
                spill_iter
                    .get(&(self.active_row, self.active_col))
                    .and_then(|o| ex.raw_cells.get(o).cloned())
            })
            .unwrap_or_default();
        let active_formula = if is_hidden_formula && active_raw.starts_with('=') {
            String::new()
        } else {
            active_raw
        };
        let (active_display, _, _, _) = self.format_display(&sheet_name, (self.active_row, self.active_col));

        let loc = self.locale_spec();
        let locales: Vec<LocaleInfoDto> = supported_locales()
            .iter()
            .map(|code| Self::build_locale_dto(&locale_spec(code)))
            .collect();

        WorkbookSnapshotDto {
            file_name: self.file_name.clone(),
            file_path: self.file_path.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            dirty: self.dirty,
            active_sheet: sheet_name,
            sheets,
            active_row: self.active_row,
            active_col: self.active_col,
            active_addr: addr_a1(self.active_row, self.active_col),
            sel_r0: r0,
            sel_c0: c0,
            sel_r1: r1,
            sel_c1: c1,
            sel_range: range_a1(r0, c0, r1, c1),
            active_formula,
            active_display,
            active_eval_ms: self.active_eval_ms,
            cells,
            col_widths: ex.col_widths.clone(),
            row_heights: ex.row_heights.clone(),
            hidden_rows: hidden_rows.into_iter().collect(),
            hidden_cols: ex.hidden_cols.iter().copied().collect(),
            freeze_rows: ex.freeze_rows,
            freeze_cols: ex.freeze_cols,
            filter_range: ex.filter_range.map(|(a, b, c, d)| range_a1(a, b, c, d)),
            filter_columns,
            data_validations: ex.data_validations.clone(),
            charts,
            cond_rules: ex.cond_rules.clone(),
            comments,
            named_ranges: self.named_ranges.clone(),
            sql_queries: self
                .sql_queries
                .iter()
                .map(|q| SavedSqlQueryDto {
                    name: q.name.clone(),
                    target_sheet: q.target_sheet.clone(),
                    query: q.query.clone(),
                })
                .collect(),
            strokes: ex.strokes.clone(),
            protected: ex.protected,
            zoom: self.zoom,
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            stats: self.compute_stats(),
            risk_score: *risk_score,
            risk_count: risk_findings.len(),
            risk_label: risk_label.clone(),
            pr_branch,
            pivot: self.pivot.clone(),
            recent_files: self.recent_files.clone(),
            settings: self.settings.clone(),
            locale: Self::build_locale_dto(&loc),
            locales,
            content_generation: self.content_generation,
            trace_mode: self.trace_mode.clone(),
            trace_precedents: self.trace_precedents.clone(),
            trace_dependents: self.trace_dependents.clone(),
            status_message: self.status_message.clone(),
            fn_count: fn_catalog::FUNCTION_CATALOG.len(),
            draw_tool: self.draw_tool.clone(),
            draw_color: self.draw_color.clone(),
            date1904: self.pkg_date_system == DateSystem::Date1904,
        }
    }

    pub fn i18n_bundle(&self) -> I18nBundleDto {
        let loc = self.locale_spec();
        let locales: Vec<LocaleInfoDto> = supported_locales()
            .iter()
            .map(|code| Self::build_locale_dto(&locale_spec(code)))
            .collect();
        let ui_strings = self.cached_ui_strings(&loc);
        I18nBundleDto {
            locale: Self::build_locale_dto(&loc),
            locales,
            ui_strings,
        }
    }

    pub fn selection_delta(&self) -> SelectionDeltaDto {
        let sheet_name = self.active_sheet.clone();
        let ex = self.active_extra();
        let empty_spill: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
        let spill_iter = self.spill_origins.get(&sheet_name).unwrap_or(&empty_spill);
        let (r0, c0, r1, c1) = self.selection_bounds();
        let active_meta = ex.meta.get(&(self.active_row, self.active_col));
        let is_hidden_formula = ex.protected && active_meta.map(|m| m.hidden_formula).unwrap_or(false);
        let active_raw = ex
            .raw_cells
            .get(&(self.active_row, self.active_col))
            .cloned()
            .or_else(|| {
                spill_iter
                    .get(&(self.active_row, self.active_col))
                    .and_then(|o| ex.raw_cells.get(o).cloned())
            })
            .unwrap_or_default();
        let active_formula = if is_hidden_formula && active_raw.starts_with('=') {
            String::new()
        } else {
            active_raw
        };
        let (active_display, _, _, _) = self.format_display(&sheet_name, (self.active_row, self.active_col));
        SelectionDeltaDto {
            active_sheet: sheet_name,
            active_row: self.active_row,
            active_col: self.active_col,
            active_addr: addr_a1(self.active_row, self.active_col),
            sel_r0: r0,
            sel_c0: c0,
            sel_r1: r1,
            sel_c1: c1,
            sel_range: range_a1(r0, c0, r1, c1),
            active_formula,
            active_display,
            active_eval_ms: self.active_eval_ms,
            stats: self.compute_stats(),
            status_message: self.status_message.clone(),
        }
    }

    pub fn viewport_patch(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> ViewportPatchDto {
        let lo_r = r0.min(r1);
        let hi_r = r0.max(r1);
        let lo_c = c0.min(c1);
        let hi_c = c0.max(c1);
        let snap = self.snapshot();
        let cells = snap
            .cells
            .into_iter()
            .filter(|cell| {
                let (rs, cs) = cell.merged_span.unwrap_or((1, 1));
                let cr1 = cell.row.saturating_add(rs.saturating_sub(1));
                let cc1 = cell.col.saturating_add(cs.saturating_sub(1));
                cell.row <= hi_r && cr1 >= lo_r && cell.col <= hi_c && cc1 >= lo_c
            })
            .collect();
        ViewportPatchDto {
            sheet: snap.active_sheet,
            generation: self.content_generation,
            cells,
        }
    }
}
