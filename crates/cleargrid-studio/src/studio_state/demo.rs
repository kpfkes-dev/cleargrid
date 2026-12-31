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
            header_text: "Monthly Budget - ClearGrid Studio".to_owned(),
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
            file_name: "Monthly_Budget.xlsx".to_owned(),
            file_path: None,
            dirty: false,
            sheets_order: Vec::new(),
            active_sheet: String::new(),
            extras: BTreeMap::new(),
            calc_cache: BTreeMap::new(),
            spill_origins: BTreeMap::new(),
            named_ranges: Vec::new(),
            sql_queries: Vec::new(),
            active_row: 0,
            active_col: 0,
            sel_r0: 0,
            sel_c0: 0,
            sel_r1: 0,
            sel_c1: 0,
            active_eval_ms: 0.18,
            zoom: 100,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            content_generation: 0,
            ui_strings_cache: RefCell::new(None),
            risk_cache: RefCell::new(None),
            stats_cache: RefCell::new(None),
            edit_rev: 0,
            saved_rev: Some(0),
            rev_seq: 0,
            clipboard: Vec::new(),
            clip_origin: (0, 0),
            clip_is_cut: false,
            clip_tsv: String::new(),
            format_painter: None,
            pr_branch: None,
            pivot: PivotConfigDto {
                open: false,
                source_sheet: String::new(),
                source_range: "A16:E25".to_owned(),
                fields: Vec::new(),
                row_field: String::new(),
                value_fields: Vec::new(),
                aggregation: "sum".to_owned(),
                total_primary: 0.0,
                attainment_pct: None,
                row_count: 0,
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

        st.load_persisted_settings();
        st.load_monthly_budget_template();

        let sheet_name = st.active_sheet.clone();
        let ru = st.settings.language.eq_ignore_ascii_case("ru");
        if ru {
            st.settings.header_text = "Месячный бюджет - ClearGrid Studio".to_owned();
        }
        st.named_ranges = vec![
            NamedRangeDto {
                name: "Budget_Income".to_owned(),
                refers_to: format!("{}!$B$9:$C$12", sheet_name),
            },
            NamedRangeDto {
                name: "Budget_Expenses".to_owned(),
                refers_to: format!("{}!$B$17:$C$25", sheet_name),
            },
        ];
        st.pkg_defined_names = st
            .named_ranges
            .iter()
            .map(|nr| NamedRange::workbook(nr.name.clone(), nr.refers_to.clone()))
            .collect();

        let fields: Vec<String> = if ru {
            ["Категория", "План", "Факт", "Отклонение", "%"]
        } else {
            ["Category", "Plan", "Actual", "Variance", "%"]
        }
        .into_iter()
        .map(str::to_owned)
        .collect();
        st.pivot.source_sheet = sheet_name;
        st.pivot.source_range = "A16:E25".to_owned();
        st.pivot.row_field = fields[0].clone();
        st.pivot.value_fields = vec![fields[2].clone(), fields[1].clone()];
        st.pivot.fields = fields;
        st.sync_pivot_to_active_sheet();
        st.seed_demo_pr_branch();
        st
    }

    pub(super) fn seed_demo_pr_branch(&mut self) {
        let ru = self.settings.language.eq_ignore_ascii_case("ru");
        let sheet = if self.sheets_order.iter().any(|s| s == "Budget" || s == "Бюджет") {
            if ru { "Бюджет" } else { "Budget" }.to_owned()
        } else {
            self.active_sheet.clone()
        };
        let (title, seg_act, seg_plan, seg_var, seg_pct) = if ru {
            (
                "PR #42 · Корректировка бюджета",
                "Продукты - Факт",
                "Продукты - План",
                "Продукты - Отклонение",
                "Продукты - %",
            )
        } else {
            (
                "PR #42 · Budget Adjustment",
                "Groceries - Actual",
                "Groceries - Plan",
                "Groceries - Variance",
                "Groceries - %",
            )
        };
        self.pr_branch = Some(PrBranchInternal {
            name: "pr-42-budget-adjust".to_owned(),
            title: title.to_owned(),
            diffs: vec![
                PrCellDiffDto {
                    addr: "C19".to_owned(),
                    sheet: sheet.clone(),
                    segment: seg_act.to_owned(),
                    before: "$615.00".to_owned(),
                    after: "645".to_owned(),
                    status: "Value Conflict".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "B19".to_owned(),
                    sheet: sheet.clone(),
                    segment: seg_plan.to_owned(),
                    before: "680".to_owned(),
                    after: "700".to_owned(),
                    status: "Clean Merge".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "D19".to_owned(),
                    sheet: sheet.clone(),
                    segment: seg_var.to_owned(),
                    before: "$65.00".to_owned(),
                    after: "=B19-C19".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
                PrCellDiffDto {
                    addr: "E19".to_owned(),
                    sheet,
                    segment: seg_pct.to_owned(),
                    before: "9.6%".to_owned(),
                    after: "=IF(B19=0,0,D19/B19)".to_owned(),
                    status: "Auto-Recalc".to_owned(),
                    accepted: None,
                },
            ],
        });
    }
}
