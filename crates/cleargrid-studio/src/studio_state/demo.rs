use super::*;

impl StudioState {
    pub fn new_demo() -> Self {
        let settings = SettingsDto {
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
            header_text: "Q4 Budget 2026 вЂ” ClearGrid Studio".to_owned(),
            footer_text: "Page &P of &N".to_owned(),
            macro_recording: false,
            recorded_steps: Vec::new(),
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
        };

        let mut bridge = agent_bridge::BridgeSession::new();
        bridge.set_mode(agent_bridge::PermissionMode::ReadWrite);

        let mut st = Self {
            file_name: "Q4_Budget_2026.xlsx".to_owned(),
            file_path: None,
            dirty: false,
            sheets_order: vec!["Sales".to_owned(), "Forecast".to_owned(), "SQL".to_owned()],
            active_sheet: "Sales".to_owned(),
            extras: BTreeMap::new(),
            calc_cache: BTreeMap::new(),
            spill_origins: BTreeMap::new(),
            named_ranges: vec![
                NamedRangeDto {
                    name: "Q4_Plan".to_owned(),
                    refers_to: "Sales!$B$2:$B$7".to_owned(),
                },
                NamedRangeDto {
                    name: "Q4_Actual".to_owned(),
                    refers_to: "Sales!$C$2:$C$7".to_owned(),
                },
                NamedRangeDto {
                    name: "FY25_Legacy".to_owned(),
                    refers_to: "Forecast!$A$2:$B$4".to_owned(),
                },
            ],
            sql_queries: Vec::new(),
            active_row: 3,
            active_col: 2,
            sel_r0: 3,
            sel_c0: 2,
            sel_r1: 3,
            sel_c1: 2,
            active_eval_ms: 0.18,
            zoom: 100,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clipboard: Vec::new(),
            clip_origin: (0, 0),
            clip_is_cut: false,
            clip_tsv: String::new(),
            format_painter: None,
            pr_branch: None,
            pivot: PivotConfigDto {
                open: false,
                source_sheet: "Sales".to_owned(),
                source_range: "A1:E7".to_owned(),
                fields: vec![
                    "Segment".to_owned(),
                    "Region".to_owned(),
                    "Plan ($K)".to_owned(),
                    "Actual ($K)".to_owned(),
                    "Variance".to_owned(),
                ],
                row_field: "Segment".to_owned(),
                value_fields: vec!["Actual ($K)".to_owned(), "Plan ($K)".to_owned()],
                aggregation: "sum".to_owned(),
                total_primary: 374.5,
                attainment_pct: Some(101.8),
                row_count: 5,
            },
            recent_files: Self::load_recent_files(),
            settings,
            trace_mode: "none".to_owned(),
            trace_precedents: Vec::new(),
            trace_dependents: Vec::new(),
            status_message: "Ready".to_owned(),
            draw_tool: "select".to_owned(),
            draw_color: "#0F7643".to_owned(),
            next_id: 100,
            pkg_kind: PackageKind::Xlsx,
            pkg_date_system: DateSystem::Date1900,
            pkg_defined_names: Vec::new(),
            pkg_passthrough_parts: BTreeMap::new(),
            pkg_extra_content_types: Vec::new(),
            pkg_extra_workbook_rels: Vec::new(),
            pkg_extra_workbook_xml: Vec::new(),
            pkg_extra_workbook_xmlns: Vec::new(),
            pkg_passthrough_sheet_tags: Vec::new(),
            strict_xlsx_functions: false,
            cycle_nodes: BTreeSet::new(),
            bridge,
        };

        st.seed_demo_data();
        st.recalc_all();
        st.sync_pivot_to_active_sheet();
        st.seed_demo_pr_branch();
        st.load_persisted_settings();
        st
    }

    fn seed_demo_data(&mut self) {
        let mut sales = SheetExtra::default();
        sales.col_widths.insert(0, 124);
        sales.col_widths.insert(1, 96);
        sales.col_widths.insert(2, 102);
        sales.col_widths.insert(3, 120);
        sales.col_widths.insert(4, 98);

        let headers = ["Segment", "Plan ($K)", "Actual ($K)", "Attainment", "Variance"];
        for (c, h) in headers.iter().enumerate() {
            sales.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            if c >= 1 {
                m.h_align = "right".to_owned();
            }
            m.border = "bottom".to_owned();
            sales.meta.insert((0, c as u32), m);
        }

        let rows: &[(&str, f64, f64)] = &[
            ("Enterprise", 100.0, 105.0),
            ("Mid-Market", 120.0, 125.0),
        ];
        for (i, (seg, plan, act)) in rows.iter().enumerate() {
            let r = (i + 1) as u32;
            sales.raw_cells.insert((r, 0), (*seg).to_owned());
            sales.raw_cells.insert((r, 1), format!("{}", plan));
            sales.raw_cells.insert((r, 2), format!("{}", act));
            sales.raw_cells.insert((r, 3), format!("=C{}/B{}", r + 1, r + 1));
            sales.raw_cells.insert((r, 4), format!("=(C{}-B{})/B{}", r + 1, r + 1, r + 1));
            Self::style_sales_row(&mut sales, r, false);
        }

        // Row 4 (index 3): Core Subtotal
        sales.raw_cells.insert((3, 0), "Core Subtotal".to_owned());
        sales.raw_cells.insert((3, 1), "=SUM(B2:B3)".to_owned());
        sales.raw_cells.insert((3, 2), "=SUM(C2:C3)".to_owned());
        sales.raw_cells.insert((3, 3), "=C4/B4".to_owned());
        sales.raw_cells.insert((3, 4), "=(C4-B4)/B4".to_owned());
        Self::style_sales_row(&mut sales, 3, true);

        let more_rows: &[(&str, f64, f64)] = &[
            ("Self-Serve", 65.0, 58.0),
            ("Channel", 45.0, 44.5),
            ("Services", 38.0, 42.0),
        ];
        for (i, (seg, plan, act)) in more_rows.iter().enumerate() {
            let r = (i + 4) as u32;
            sales.raw_cells.insert((r, 0), (*seg).to_owned());
            sales.raw_cells.insert((r, 1), format!("{}", plan));
            sales.raw_cells.insert((r, 2), format!("{}", act));
            sales.raw_cells.insert((r, 3), format!("=C{}/B{}", r + 1, r + 1));
            sales.raw_cells.insert((r, 4), format!("=(C{}-B{})/B{}", r + 1, r + 1, r + 1));
            Self::style_sales_row(&mut sales, r, false);
        }

        // Row 8 (index 7): Q4 Total
        sales.raw_cells.insert((7, 0), "Q4 Total".to_owned());
        sales.raw_cells.insert((7, 1), "=SUM(B2:B3)+SUM(B5:B7)".to_owned());
        sales.raw_cells.insert((7, 2), "=SUM(C2:C3)+SUM(C5:C7)".to_owned());
        sales.raw_cells.insert((7, 3), "=C8/B8".to_owned());
        sales.raw_cells.insert((7, 4), "=(C8-B8)/B8".to_owned());
        Self::style_sales_row(&mut sales, 7, true);

        // Comment on C2
        if let Some(m) = sales.meta.get_mut(&(1, 2)) {
            m.comment = Some("Enterprise actuals verified against closed-won ledger.".to_owned());
            m.comment_author = "Finance Ops".to_owned();
        }

        // Conditional formatting rules matching Stitch screen
        sales.cond_rules.push(CondRuleDto {
            id: 1,
            range: "D2:D8".to_owned(),
            preset: "data_bar_blue".to_owned(),
            threshold: "0".to_owned(),
        });
        sales.cond_rules.push(CondRuleDto {
            id: 2,
            range: "E2:E8".to_owned(),
            preset: "icon_set_arrows".to_owned(),
            threshold: "0".to_owned(),
        });

        // Embedded Revenue vs Plan Bar Chart
        sales.charts.push(ChartSpecInternal {
            id: 1,
            title: "Revenue vs Plan".to_owned(),
            subtitle: "Q4 FY2026 ($K)".to_owned(),
            chart_type: "bar".to_owned(),
            range: "A1:C7".to_owned(),
            x: 602.0,
            y: 12.0,
            w: 500.0,
            h: 242.0,
        });

        self.extras.insert("Sales".to_owned(), sales);

        // Forecast sheet (with volatile OFFSET formula for real Risk Audit findings)
        let mut fc = SheetExtra::default();
        fc.col_widths.insert(0, 128);
        fc.col_widths.insert(1, 100);
        fc.col_widths.insert(2, 100);
        fc.col_widths.insert(3, 120);
        for (c, h) in ["Period", "Base ($K)", "Upside ($K)", "Dynamic Offset"].iter().enumerate() {
            fc.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            fc.meta.insert((0, c as u32), m);
        }
        let fc_rows = [("Q1 2027", 380.0, 412.0), ("Q2 2027", 405.0, 448.0), ("Q3 2027", 430.0, 476.0)];
        for (i, (p, b, u)) in fc_rows.iter().enumerate() {
            let r = (i + 1) as u32;
            fc.raw_cells.insert((r, 0), (*p).to_owned());
            fc.raw_cells.insert((r, 1), format!("{}", b));
            fc.raw_cells.insert((r, 2), format!("{}", u));
            fc.raw_cells.insert((r, 3), format!("=OFFSET(B{},0,1)", r + 1));
            for c in [1u32, 2, 3] {
                let mut m = CellMeta::default();
                m.num_fmt = "currency".to_owned();
                fc.meta.insert((r, c), m);
            }
        }
        fc.raw_cells.insert((11, 3), "=OFFSET(B2,1,0)".to_owned());
        self.extras.insert("Forecast".to_owned(), fc);

        // SQL sheet
        let mut sql = SheetExtra::default();
        sql.col_widths.insert(0, 110);
        sql.col_widths.insert(1, 110);
        sql.col_widths.insert(2, 95);
        sql.col_widths.insert(3, 95);
        for (c, h) in ["Region", "Account", "ARR ($K)", "Margin"].iter().enumerate() {
            sql.raw_cells.insert((0, c as u32), (*h).to_owned());
            let mut m = CellMeta::default();
            m.bold = true;
            sql.meta.insert((0, c as u32), m);
        }
        let sql_rows = [
            ("AMER", "Acme Corp", 120.0, 0.78),
            ("EMEA", "Nordic AB", 94.0, 0.74),
            ("APAC", "Kuro Labs", 82.0, 0.81),
            ("AMER", "Solis Inc", 68.0, 0.72),
        ];
        for (i, (reg, acc, arr, mar)) in sql_rows.iter().enumerate() {
            let r = (i + 1) as u32;
            sql.raw_cells.insert((r, 0), (*reg).to_owned());
            sql.raw_cells.insert((r, 1), (*acc).to_owned());
            sql.raw_cells.insert((r, 2), format!("{}", arr));
            sql.raw_cells.insert((r, 3), format!("{}", mar));
            let mut mc = CellMeta::default();
            mc.num_fmt = "currency".to_owned();
            sql.meta.insert((r, 2), mc);
            let mut md = CellMeta::default();
            md.num_fmt = "percent".to_owned();
            sql.meta.insert((r, 3), md);
        }
        self.extras.insert("SQL".to_owned(), sql);
    }

    fn style_sales_row(sales: &mut SheetExtra, r: u32, bold: bool) {
        let mut m0 = CellMeta::default();
        m0.bold = bold;
        if bold {
            m0.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 0), m0);

        for c in [1u32, 2] {
            let mut m = CellMeta::default();
            m.bold = bold;
            m.num_fmt = "currency".to_owned();
            m.h_align = "right".to_owned();
            if bold {
                m.border = "top_bottom".to_owned();
            }
            sales.meta.insert((r, c), m);
        }
        let mut m3 = CellMeta::default();
        m3.bold = bold;
        m3.num_fmt = "percent".to_owned();
        m3.h_align = "right".to_owned();
        if bold {
            m3.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 3), m3);

        let mut m4 = CellMeta::default();
        m4.bold = bold;
        m4.num_fmt = "percent1".to_owned();
        m4.h_align = "right".to_owned();
        if bold {
            m4.border = "top_bottom".to_owned();
        }
        sales.meta.insert((r, 4), m4);
    }

    pub(super) fn seed_demo_pr_branch(&mut self) {
        self.pr_branch = Some(PrBranchInternal {
            name: "pr-42-q4-forecast".to_owned(),
            title: "PR #42 В· Q4 Forecast Update".to_owned(),
            diffs: vec![
                PrCellDiffDto {
                    addr: "C5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Actual".to_owned(),
                    before: "$58.00".to_owned(),
                    after: "=Forecast!C2*0.145".to_owned(),
                    status: "Formula Conflict".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "B5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Plan".to_owned(),
                    before: "65".to_owned(),
                    after: "68".to_owned(),
                    status: "Clean Merge".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "D5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Attainment".to_owned(),
                    before: "89%".to_owned(),
                    after: "=C5/B5".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "E5".to_owned(),
                    sheet: "Sales".to_owned(),
                    segment: "Self-Serve - Variance".to_owned(),
                    before: "-10.8%".to_owned(),
                    after: "=(C5-B5)/B5".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
            ],
        });
    }
}
