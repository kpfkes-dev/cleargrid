use super::*;

impl StudioState {
    pub(super) fn create_from_template(&mut self, cmd: &str) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.file_path = None;
        self.dirty = false;
        self.pr_branch = None;
        self.named_ranges.clear();
        self.sql_queries.clear();
        self.pivot.open = false;
        self.trace_precedents.clear();
        self.trace_dependents.clear();
        self.trace_mode = "none".to_owned();
        self.extras.clear();
        self.calc_cache.clear();
        self.pkg_kind = PackageKind::Xlsx;
        self.pkg_date_system = DateSystem::Date1900;
        self.pkg_defined_names.clear();
        self.pkg_passthrough_parts.clear();
        self.pkg_extra_content_types.clear();
        self.pkg_extra_workbook_rels.clear();
        self.pkg_extra_workbook_xml.clear();
        self.pkg_extra_workbook_xmlns.clear();
        self.pkg_passthrough_sheet_tags.clear();
        self.strict_xlsx_functions = false;
        self.cycle_nodes.clear();
        match cmd {
            "file.new_budget" => {
                *self = Self::new_demo();
                self.file_name = "Monthly_Budget.xlsx".to_owned();
            }
            "file.new_tracker" => {
                self.file_name = "Task_Tracker.xlsx".to_owned();
                self.sheets_order = vec!["Tasks".to_owned()];
                self.active_sheet = "Tasks".to_owned();
                let mut ex = SheetExtra::default();
                for (c, h) in ["Task", "Owner", "Status", "Done", "Hours"].iter().enumerate() {
                    ex.raw_cells.insert((0, c as u32), (*h).to_owned());
                    ex.meta.entry((0, c as u32)).or_default().bold = true;
                }
                let items = [("Q4 audit", "Alex", "In Progress", false, 8.0), ("Board slides", "Maya", "Done", true, 5.0), ("SQL sync", "Leo", "Open", false, 12.0)];
                for (i, (t, o, s, d, h)) in items.iter().enumerate() {
                    let r = (i + 1) as u32;
                    ex.raw_cells.insert((r, 0), (*t).to_owned());
                    ex.raw_cells.insert((r, 1), (*o).to_owned());
                    ex.raw_cells.insert((r, 2), (*s).to_owned());
                    ex.raw_cells.insert((r, 3), if *d { "TRUE" } else { "FALSE" }.to_owned());
                    ex.meta.entry((r, 3)).or_default().checkbox = Some(*d);
                    ex.raw_cells.insert((r, 4), format!("{}", h));
                }
                ex.raw_cells.insert((4, 0), "Total Hours".to_owned());
                ex.raw_cells.insert((4, 4), "=SUM(E2:E4)".to_owned());
                self.extras.insert("Tasks".to_owned(), ex);
                self.recalc_all();
            }
            "file.new_schedule" => {
                self.file_name = "Project_Schedule.xlsx".to_owned();
                self.sheets_order = vec!["Schedule".to_owned()];
                self.active_sheet = "Schedule".to_owned();
                let mut ex = SheetExtra::default();
                for (c, h) in ["Phase", "Start Day", "Duration", "End Day"].iter().enumerate() {
                    ex.raw_cells.insert((0, c as u32), (*h).to_owned());
                    ex.meta.entry((0, c as u32)).or_default().bold = true;
                }
                ex.raw_cells.insert((1, 0), "Discovery".to_owned());
                ex.raw_cells.insert((1, 1), "1".to_owned());
                ex.raw_cells.insert((1, 2), "5".to_owned());
                ex.raw_cells.insert((1, 3), "=B2+C2".to_owned());
                ex.raw_cells.insert((2, 0), "Build".to_owned());
                ex.raw_cells.insert((2, 1), "=D2".to_owned());
                ex.raw_cells.insert((2, 2), "14".to_owned());
                ex.raw_cells.insert((2, 3), "=B3+C3".to_owned());
                ex.raw_cells.insert((3, 0), "Launch".to_owned());
                ex.raw_cells.insert((3, 1), "=D3".to_owned());
                ex.raw_cells.insert((3, 2), "3".to_owned());
                ex.raw_cells.insert((3, 3), "=B4+C4".to_owned());
                self.extras.insert("Schedule".to_owned(), ex);
                self.recalc_all();
            }
            _ => {
                self.file_name = "Book1.xlsx".to_owned();
                self.sheets_order = vec!["Sheet1".to_owned()];
                self.active_sheet = "Sheet1".to_owned();
                self.extras.insert("Sheet1".to_owned(), SheetExtra::default());
                self.calc_cache.insert("Sheet1".to_owned(), BTreeMap::new());
            }
        }
        self.sync_pivot_to_active_sheet();
    }

    pub fn save_path(&mut self, path: &str) -> Result<(), String> {
        let lower = path.to_ascii_lowercase();
        let file_name = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("ClearGrid.xlsx")
            .to_owned();

        if lower.ends_with(".csv") || lower.ends_with(".tsv") {
            let sep = if lower.ends_with(".tsv") { '\t' } else { ',' };
            let ex = self.active_extra();
            let mut max_r = 0u32;
            let mut max_c = 0u32;
            for &(r, c) in ex.raw_cells.keys() {
                max_r = max_r.max(r);
                max_c = max_c.max(c);
            }
            let mut lines = Vec::new();
            for r in 0..=max_r {
                let mut row_s = Vec::new();
                for c in 0..=max_c {
                    let (disp, _, _, _) = self.format_display(&self.active_sheet, (r, c));
                    row_s.push(csv_escape(&disp, sep));
                }
                lines.push(row_s.join(&sep.to_string()));
            }
            std::fs::write(path, lines.join("\n")).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".cgrid") {
            let pkg = self.to_workbook_package();
            let text = export_cgrid(&pkg);
            std::fs::write(path, text).map_err(|e| e.to_string())?;
        } else {
            let pkg = self.to_workbook_package();
            let bytes = write_package(&pkg).map_err(|e| format!("{:?}", e))?;
            std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        }

        self.file_path = Some(path.to_owned());
        self.file_name = file_name.clone();
        self.dirty = false;
        self.push_recent(&file_name, path);
        Ok(())
    }

    pub fn open_path(&mut self, path: &str) -> Result<(), String> {
        let lower = path.to_ascii_lowercase();
        let file_name = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workbook.xlsx")
            .to_owned();

        if lower.ends_with(".csv") || lower.ends_with(".tsv") {
            self.create_from_template("file.new_blank");
            self.import_csv_into_sheet(path)?;
        } else if lower.ends_with(".cgrid") {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let pkg = import_cgrid(&text).map_err(|e| format!("{:?}", e))?;
            self.from_workbook_package(&pkg);
        } else {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let pkg = read_package(&bytes, &ZipLimits::default()).map_err(|e| format!("{:?}", e))?;
            self.from_workbook_package(&pkg);
        }

        self.file_path = Some(path.to_owned());
        self.file_name = file_name.clone();
        self.dirty = false;
        self.recalc_all();
        self.push_recent(&file_name, path);
        Ok(())
    }

    pub(super) fn import_csv_into_sheet(&mut self, path: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let sep = if path.to_ascii_lowercase().ends_with(".tsv") { '\t' } else { ',' };
        let rows = parse_delimited(&text, sep);
        self.push_undo();
        let ex = self.active_extra_mut();
        for (r, row) in rows.into_iter().enumerate() {
            for (c, val) in row.into_iter().enumerate() {
                if !val.is_empty() {
                    ex.raw_cells.insert((r as u32, c as u32), val);
                }
            }
        }
        self.dirty = true;
        self.recalc_all();
        Ok(())
    }

    pub(super) fn to_workbook_package(&self) -> WorkbookPackage {
        let mut sheets = Vec::new();
        for (s_idx, s_name) in self.sheets_order.iter().enumerate() {
            let ex = self.extras.get(s_name).cloned().unwrap_or_default();
            let cache = self.calc_cache.get(s_name);
            let mut cells = BTreeMap::new();
            for (&(r, c), raw) in &ex.raw_cells {
                let (formula, cached) = if raw.starts_with('=') {
                    let mut val = cache.and_then(|m| m.get(&(r, c))).cloned().unwrap_or(CellValue::Empty);
                    if self.settings.iterative && self.cycle_nodes.contains(&(s_idx, (r, c))) {
                        val = CellValue::Empty;
                    }
                    (Some(raw.trim_start_matches('=').to_owned()), val)
                } else {
                    (None, parse_raw_to_cell_value(raw))
                };
                if let (Ok(r0), Ok(c0)) = (Row0::new(r), Col0::new(c)) {
                    if let Ok(coord) = CellCoord::from_zero_based(r0, c0) {
                        cells.insert(coord, CellEntry { value: cached, formula });
                    }
                }
            }
            let comments: Vec<SheetComment> = ex
                .meta
                .iter()
                .filter_map(|(&(r, c), m)| {
                    m.comment.as_ref().map(|txt| SheetComment {
                        cell: addr_a1(r, c),
                        author: m.comment_author.clone(),
                        text: txt.clone(),
                    })
                })
                .collect();
            let cond_rules: Vec<SheetCondRule> = ex
                .cond_rules
                .iter()
                .map(|cr| SheetCondRule {
                    sqref: cr.range.clone(),
                    operator: "greaterThan".to_owned(),
                    value: cr.threshold.clone(),
                    preset: cr.preset.clone(),
                })
                .collect();
            let charts: Vec<SheetChartSpec> = ex
                .charts
                .iter()
                .map(|ch| {
                    let b = parse_range(&ch.range).unwrap_or((0, 0, 6, 2));
                    let sr = Row0::new(b.0).and_then(Row1::try_from).unwrap_or(Row1::MIN);
                    let sc = Col0::new(b.1).and_then(Col1::try_from).unwrap_or(Col1::MIN);
                    let er = Row0::new(b.2).and_then(Row1::try_from).unwrap_or(sr);
                    let ec = Col0::new(b.3).and_then(Col1::try_from).unwrap_or(sc);
                    SheetChartSpec {
                        title: ch.title.clone(),
                        chart_type: match ch.chart_type.as_str() {
                            "line" => 1,
                            "pie" => 2,
                            _ => 0,
                        },
                        range: CellRange1::new(sr, sc, er, ec),
                        pos_x: ch.x,
                        pos_y: ch.y,
                        width: ch.w,
                        height: ch.h,
                    }
                })
                .collect();
            let col_widths: BTreeMap<u32, f64> = ex
                .col_widths
                .iter()
                .filter_map(|(&c, &w)| {
                    let c1 = Col1::try_from(Col0::new(c).ok()?).ok()?;
                    Some((c1.get(), w as f64 / 7.5))
                })
                .collect();
            let mut cell_styles = BTreeMap::new();
            for (&(r, c), m) in &ex.meta {
                let nf_code = match m.num_fmt.as_str() {
                    "custom" => m.custom_fmt.clone(),
                    "currency" => "$#,##0.00".to_owned(),
                    "accounting" => "_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)".to_owned(),
                    "percent" => "0%".to_owned(),
                    "percent1" => "+0.0%;-0.0%;0.0%".to_owned(),
                    "percent2" => "0.00%".to_owned(),
                    "comma" => "#,##0.00".to_owned(),
                    "number0" => "#,##0".to_owned(),
                    "number2" => "0.00".to_owned(),
                    "integer" => "0".to_owned(),
                    "scientific" => "0.00E+00".to_owned(),
                    "date" | "short_date" => "d-mmm-yy".to_owned(),
                    "long_date" => "dddd, mmmm d, yyyy".to_owned(),
                    "fraction" => "# ?/?".to_owned(),
                    "text" => "@".to_owned(),
                    "time" => "hh:mm".to_owned(),
                    _ => String::new(),
                };
                let ha = if m.h_align == "auto" { String::new() } else { m.h_align.clone() };
                let va = if m.v_align == "middle" { String::new() } else { m.v_align.clone() };
                let spec = CellStyleSpec {
                    num_fmt: nf_code,
                    font_name: if m.font_family == "Inter" { String::new() } else { m.font_family.clone() },
                    font_size: if m.font_size == 11 { 0 } else { m.font_size },
                    bold: m.bold,
                    italic: m.italic,
                    underline: m.underline,
                    strikethrough: m.strikethrough,
                    border: if m.border == "none" { String::new() } else { m.border.clone() },
                    font_color: m.fg_color.clone(),
                    fill_color: m.bg_color.clone(),
                    h_align: ha,
                    v_align: va,
                    wrap: m.wrap,
                };
                if !spec.is_default() {
                    if let (Ok(r0), Ok(c0)) = (Row0::new(r), Col0::new(c)) {
                        if let Ok(coord) = CellCoord::from_zero_based(r0, c0) {
                            cell_styles.insert(coord, spec);
                        }
                    }
                }
            }
            sheets.push(SheetModel {
                name: s_name.clone(),
                visibility: ex.pkg_visibility.clone(),
                cells,
                cell_styles,
                merges: ex.merged.iter().map(|&(a, b, c, d)| range_a1(a, b, c, d)).collect(),
                hidden_rows: ex
                    .hidden_rows
                    .iter()
                    .filter_map(|&r| Row0::new(r).and_then(Row1::try_from).ok().map(Row1::get))
                    .collect(),
                auto_filter_hidden_rows: Vec::new(),
                hidden_cols: ex
                    .hidden_cols
                    .iter()
                    .filter_map(|&c| Col0::new(c).and_then(Col1::try_from).ok().map(Col1::get))
                    .collect(),
                col_widths,
                auto_filter: ex.filter_range.map(|(a, b, c, d)| range_a1(a, b, c, d)),
                freeze_rows: ex.freeze_rows,
                freeze_cols: ex.freeze_cols,
                comments,
                cond_rules,
                charts,
                row_heights: ex.pkg_row_heights_pt.clone(),
                sheet_protection_xml: ex.pkg_sheet_protection_xml.clone(),
                data_validations_xml: serialize_data_validations_xml(&ex.data_validations)
                    .or_else(|| ex.pkg_data_validations_xml.clone()),
                hyperlinks_xml: ex.pkg_hyperlinks_xml.clone(),
                table_parts_xml: ex.pkg_table_parts_xml.clone(),
                tables: ex.pkg_tables.clone(),
                extra_sheet_xml: ex.pkg_extra_sheet_xml.clone(),
                extra_sheet_xmlns: ex.pkg_extra_sheet_xmlns.clone(),
                rich_strings: ex.pkg_rich_strings.clone(),
                formula_xml: ex.pkg_formula_xml.clone(),
                shared_formulas: BTreeMap::new(),
                cell_cm: ex.pkg_cell_cm.clone(),
                extra_sheet_rels: ex.pkg_extra_sheet_rels.clone(),
                chart_series: ex.pkg_chart_series.clone(),
                chart_anchors: ex.pkg_chart_anchors.clone(),
            });
        }
        WorkbookPackage {
            kind: self.pkg_kind,
            date_system: self.pkg_date_system,
            sheets,
            defined_names: self.pkg_defined_names.clone(),
            sql_queries: self.sql_queries.clone(),
            passthrough_parts: self.pkg_passthrough_parts.clone(),
            extra_content_types: self.pkg_extra_content_types.clone(),
            extra_workbook_rels: self.pkg_extra_workbook_rels.clone(),
            extra_workbook_xml: self.pkg_extra_workbook_xml.clone(),
            extra_workbook_xmlns: self.pkg_extra_workbook_xmlns.clone(),
            raw_styles_xml: None,
            passthrough_sheet_tags: self.pkg_passthrough_sheet_tags.clone(),
        }
    }

    pub fn from_workbook_package(&mut self, pkg: &WorkbookPackage) {
        self.sheets_order.clear();
        self.extras.clear();
        self.pkg_kind = pkg.kind;
        self.pkg_date_system = pkg.date_system;
        self.pkg_defined_names = pkg.defined_names.clone();
        self.sql_queries = pkg.sql_queries.clone();
        self.pkg_passthrough_parts = pkg.passthrough_parts.clone();
        self.pkg_extra_content_types = pkg.extra_content_types.clone();
        self.pkg_extra_workbook_rels = pkg.extra_workbook_rels.clone();
        self.pkg_extra_workbook_xml = pkg.extra_workbook_xml.clone();
        self.pkg_extra_workbook_xmlns = pkg.extra_workbook_xmlns.clone();
        self.pkg_passthrough_sheet_tags = pkg.passthrough_sheet_tags.clone();
        self.strict_xlsx_functions = matches!(pkg.kind, PackageKind::Xlsx | PackageKind::Xltx);
        self.settings.iterative = false;
        self.settings.max_iter = 100;
        self.settings.max_change = 0.001;
        for raw in &pkg.extra_workbook_xml {
            if raw.trim_start().starts_with("<calcPr") {
                if let Some(v) = extract_xml_attr(raw, "iterate") {
                    self.settings.iterative = v == "1" || v.eq_ignore_ascii_case("true");
                }
                if let Some(v) = extract_xml_attr(raw, "iterateCount") {
                    if let Ok(n) = v.parse::<u32>() {
                        if n > 0 {
                            self.settings.max_iter = n;
                        }
                    }
                }
                if let Some(v) = extract_xml_attr(raw, "iterateDelta") {
                    if let Ok(f) = v.parse::<f64>() {
                        if f.is_finite() && f >= 0.0 {
                            self.settings.max_change = f;
                        }
                    }
                }
            }
        }
        for sh in &pkg.sheets {
            let mut ex = SheetExtra::default();
            ex.pkg_visibility = sh.visibility.clone();
            ex.pkg_row_heights_pt = sh.row_heights.clone();
            ex.pkg_sheet_protection_xml = sh.sheet_protection_xml.clone();
            ex.pkg_data_validations_xml = sh.data_validations_xml.clone();
            if let Some(xml) = &sh.data_validations_xml {
                ex.data_validations = parse_data_validations_xml(xml);
            }
            ex.pkg_hyperlinks_xml = sh.hyperlinks_xml.clone();
            ex.pkg_table_parts_xml = sh.table_parts_xml.clone();
            ex.pkg_tables = sh.tables.clone();
            ex.pkg_extra_sheet_xml = sh.extra_sheet_xml.clone();
            ex.pkg_extra_sheet_xmlns = sh.extra_sheet_xmlns.clone();
            ex.pkg_rich_strings = sh.rich_strings.clone();
            ex.pkg_formula_xml = sh.formula_xml.clone();
            ex.pkg_cell_cm = sh.cell_cm.clone();
            ex.pkg_extra_sheet_rels = sh.extra_sheet_rels.clone();
            ex.pkg_chart_series = sh.chart_series.clone();
            ex.pkg_chart_anchors = sh.chart_anchors.clone();
            for (coord, entry) in &sh.cells {
                let formula_text = entry
                    .formula
                    .clone()
                    .or_else(|| sh.shared_formulas.get(coord).cloned());
                let raw = if let Some(f) = &formula_text {
                    format!("={}", f.trim_start_matches('='))
                } else {
                    cell_value_to_string(&entry.value)
                };
                if !raw.is_empty() {
                    ex.raw_cells.insert((coord.row0().get(), coord.col0().get()), raw);
                }
            }
            for (coord, st) in &sh.cell_styles {
                let r = coord.row0().get();
                let c = coord.col0().get();
                let m = ex.meta.entry((r, c)).or_default();
                if !st.num_fmt.is_empty() {
                    match st.num_fmt.as_str() {
                        "$#,##0.00" => m.num_fmt = "currency".to_owned(),
                        "_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)" => m.num_fmt = "accounting".to_owned(),
                        "0%" => m.num_fmt = "percent".to_owned(),
                        "+0.0%;-0.0%;0.0%" => m.num_fmt = "percent1".to_owned(),
                        "0.00%" => m.num_fmt = "percent2".to_owned(),
                        "#,##0.00" => m.num_fmt = "comma".to_owned(),
                        "#,##0" => m.num_fmt = "number0".to_owned(),
                        "0.00" => m.num_fmt = "number2".to_owned(),
                        "0" => m.num_fmt = "integer".to_owned(),
                        "0.00E+00" => m.num_fmt = "scientific".to_owned(),
                        "d-mmm-yy" => m.num_fmt = "date".to_owned(),
                        "dddd, mmmm d, yyyy" => m.num_fmt = "long_date".to_owned(),
                        "# ?/?" => m.num_fmt = "fraction".to_owned(),
                        "@" => m.num_fmt = "text".to_owned(),
                        "hh:mm" => m.num_fmt = "time".to_owned(),
                        other => {
                            m.num_fmt = "custom".to_owned();
                            m.custom_fmt = other.to_owned();
                        }
                    }
                }
                if !st.font_name.is_empty() {
                    m.font_family = st.font_name.clone();
                }
                if st.font_size > 0 {
                    m.font_size = st.font_size;
                }
                m.bold = st.bold;
                m.italic = st.italic;
                m.underline = st.underline;
                m.strikethrough = st.strikethrough;
                if !st.border.is_empty() {
                    m.border = st.border.clone();
                }
                if !st.font_color.is_empty() {
                    let fc = st.font_color.trim_start_matches('#');
                    let rgb = if fc.len() == 8 { &fc[2..] } else { fc };
                    m.fg_color = format!("#{rgb}");
                }
                if !st.fill_color.is_empty() {
                    let bg = st.fill_color.trim_start_matches('#');
                    let rgb = if bg.len() == 8 { &bg[2..] } else { bg };
                    m.bg_color = format!("#{rgb}");
                }
                if !st.h_align.is_empty() {
                    m.h_align = st.h_align.clone();
                }
                if !st.v_align.is_empty() {
                    m.v_align = st.v_align.clone();
                }
                m.wrap = st.wrap;
            }
            for cm in &sh.comments {
                if let Some((r, c)) = parse_a1(&cm.cell) {
                    let m = ex.meta.entry((r, c)).or_default();
                    m.comment = Some(cm.text.clone());
                    m.comment_author = cm.author.clone();
                }
            }
            for (i, cr) in sh.cond_rules.iter().enumerate() {
                ex.cond_rules.push(CondRuleDto {
                    id: (i + 1) as u32,
                    range: cr.sqref.clone(),
                    preset: cr.preset.clone(),
                    threshold: cr.value.clone(),
                });
            }
            for (i, ch) in sh.charts.iter().enumerate() {
                let ctype = match ch.chart_type {
                    1 => "line",
                    2 => "pie",
                    _ => "bar",
                };
                let (sr0, er0) = ch.range.row_bounds_0_inclusive();
                let (sc0, ec0) = ch.range.col_bounds_0_inclusive();
                ex.charts.push(ChartSpecInternal {
                    id: (i + 1) as u32,
                    title: ch.title.clone(),
                    subtitle: sh.name.clone(),
                    chart_type: ctype.to_owned(),
                    range: range_a1(sr0.get(), sc0.get(), er0.get(), ec0.get()),
                    x: ch.pos_x,
                    y: ch.pos_y,
                    w: ch.width.max(260.0),
                    h: ch.height.max(160.0),
                });
            }
            for (&c1, &w) in &sh.col_widths {
                if let Ok(col1) = Col1::new(c1) {
                    let c0 = Col0::from(col1).get();
                    ex.col_widths.insert(c0, (w * 7.5).round().clamp(40.0, 480.0) as u32);
                }
            }
            for &r1 in &sh.hidden_rows {
                if let Ok(row1) = Row1::new(r1) {
                    ex.hidden_rows.insert(Row0::from(row1).get());
                }
            }
            for &c1 in &sh.hidden_cols {
                if let Ok(col1) = Col1::new(c1) {
                    ex.hidden_cols.insert(Col0::from(col1).get());
                }
            }
            for m in &sh.merges {
                if let Some((r0, c0, r1, c1)) = parse_range(m) {
                    if let (Ok(sr), Ok(sc), Ok(er), Ok(ec)) = (
                        Row0::new(r0).and_then(Row1::try_from),
                        Col0::new(c0).and_then(Col1::try_from),
                        Row0::new(r1).and_then(Row1::try_from),
                        Col0::new(c1).and_then(Col1::try_from),
                    ) {
                        let range = CellRange1::new(sr, sc, er, ec);
                        let (nr0, nr1) = range.row_bounds_0_inclusive();
                        let (nc0, nc1) = range.col_bounds_0_inclusive();
                        let bounds = (nr0.get(), nc0.get(), nr1.get(), nc1.get());
                        if !ex.merged.contains(&bounds) {
                            ex.merged.push(bounds);
                        }
                    }
                }
            }
            ex.filter_range = sh.auto_filter.as_deref().and_then(parse_range);
            ex.freeze_rows = sh.freeze_rows;
            ex.freeze_cols = sh.freeze_cols;
            self.sheets_order.push(sh.name.clone());
            self.extras.insert(sh.name.clone(), ex);
        }
        if self.sheets_order.is_empty() {
            self.sheets_order.push("Sheet1".to_owned());
            self.extras.insert("Sheet1".to_owned(), SheetExtra::default());
        }
        self.active_sheet = self.sheets_order[0].clone();
        self.sync_pivot_to_active_sheet();
    }

    fn push_recent(&mut self, name: &str, path: &str) {
        let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("xlsx").to_ascii_lowercase();
        let folder = Path::new(path).parent().and_then(|p| p.to_str()).unwrap_or("Local").to_owned();
        self.recent_files.retain(|r| r.path != path);
        self.recent_files.insert(
            0,
            RecentFileDto {
                name: name.to_owned(),
                path: path.to_owned(),
                folder,
                ext,
                modified: "Just now".to_owned(),
                pinned: false,
            },
        );
        self.recent_files.truncate(12);
        self.persist_recent_files();
    }

    #[cfg(not(test))]
    fn config_dir() -> Option<std::path::PathBuf> {
        #[cfg(target_os = "windows")]
        {
            let base = std::env::var_os("APPDATA")
                .or_else(|| std::env::var_os("HOME"))
                .map(std::path::PathBuf::from)?;
            return Some(base.join("ClearGrid"));
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
            return Some(home.join("Library").join("Application Support").join("ClearGrid"));
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
                return Some(std::path::PathBuf::from(xdg).join("ClearGrid"));
            }
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
            Some(home.join(".config").join("ClearGrid"))
        }
    }

    #[cfg(not(test))]
    fn settings_file_path() -> Option<std::path::PathBuf> {
        Some(Self::config_dir()?.join("studio_settings.kv"))
    }

    #[cfg(not(test))]
    fn recent_file_path() -> Option<std::path::PathBuf> {
        Some(Self::config_dir()?.join("studio_recent.tsv"))
    }

    pub(super) fn load_persisted_settings(&mut self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::settings_file_path() else { return };
            let Ok(raw) = std::fs::read_to_string(p) else { return };
            let app = settings_engine::AppSettings::from_kv(&raw);
            if supported_locales().contains(&app.locale.as_str()) {
                self.settings.language = app.locale;
            }
            self.settings.theme = app.theme.as_str().to_owned();
            self.settings.default_font = app.default_font;
            self.settings.default_font_size = u16::from(app.default_font_size);
            self.settings.sheets_in_new = u32::from(app.default_sheet_count);
            self.settings.autosave = app.autosave_enabled;
            self.settings.autosave_interval = app.autosave_interval_secs;
        }
    }

    pub(super) fn persist_settings(&self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::settings_file_path() else { return };
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let app = settings_engine::AppSettings {
                locale: self.settings.language.clone(),
                theme: ThemeMode::parse(&self.settings.theme),
                default_font: self.settings.default_font.clone(),
                default_font_size: settings_engine::clamp_font_size(u32::from(self.settings.default_font_size)),
                default_sheet_count: settings_engine::clamp_sheet_count(self.settings.sheets_in_new),
                autosave_enabled: self.settings.autosave,
                autosave_interval_secs: settings_engine::clamp_autosave_secs(self.settings.autosave_interval),
            };
            let _ = std::fs::write(p, app.to_kv());
        }
    }

    pub(super) fn load_recent_files() -> Vec<RecentFileDto> {
        #[cfg(test)]
        {
            return Vec::new();
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::recent_file_path() else { return Vec::new() };
            let Ok(raw) = std::fs::read_to_string(p) else { return Vec::new() };
            raw.lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(3, '\t');
                    let pinned = parts.next()? == "1";
                    let name = parts.next()?.to_owned();
                    let path = parts.next()?.to_owned();
                    if path.is_empty() || !Path::new(&path).exists() {
                        return None;
                    }
                    let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("xlsx").to_ascii_lowercase();
                    let folder = Path::new(&path).parent().and_then(|d| d.to_str()).unwrap_or("Local").to_owned();
                    Some(RecentFileDto {
                        name,
                        path,
                        folder,
                        ext,
                        modified: "Local".to_owned(),
                        pinned,
                    })
                })
                .collect()
        }
    }

    fn persist_recent_files(&self) {
        #[cfg(test)]
        {
            return;
        }
        #[cfg(not(test))]
        {
            let Some(p) = Self::recent_file_path() else { return };
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let body: String = self
                .recent_files
                .iter()
                .map(|r| format!("{}\t{}\t{}\n", if r.pinned { "1" } else { "0" }, r.name.replace('\t', " "), r.path.replace('\t', " ")))
                .collect();
            let _ = std::fs::write(p, body);
        }
    }
}
