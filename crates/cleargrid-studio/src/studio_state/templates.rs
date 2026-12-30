use super::*;

// Excel 1900 date serial (with Lotus 1900-02-29 leap-year bug slot 60).
fn date_serial_1900(year: i64, month: u32, day: u32) -> i64 {
    let m = month as i64;
    let d = day as i64;
    let (y, mp) = if m <= 2 { (year - 1, m + 9) } else { (year, m - 3) };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_1970 = era * 146_097 + doe - 719_468;
    let serial = days_since_1970 + 25_568;
    if serial >= 60 { serial + 1 } else { serial }
}

// Unified ClearGrid template palette (light OOXML values; canvas_paint adapts light fills & borders for dark mode).
const C_TITLE_BG: &str = "#13342A";
const C_SUBTITLE_BG: &str = "#1B4336";
const C_SECTION_BG: &str = "#1E3F35";
const C_HEADER_BG: &str = "#264D40";
const C_WHITE: &str = "#FFFFFF";
const C_SUBTITLE_FG: &str = "#C7E5D8";
const C_KPI_LBL_BG: &str = "#EBF4F0";
const C_KPI_LBL_FG: &str = "#2D5A49";
const C_KPI_VAL_BG: &str = "#F4F9F6";
const C_KPI_VAL_FG: &str = "#0F5132";
const C_ZEBRA_BG: &str = "#F3F7F5";
const C_TOTAL_BG: &str = "#E5EFEA";
const C_TOTAL_FG: &str = "#112A22";

const B_GRID: &str = "x:t=thin@#D1DCD7;r=thin@#D1DCD7;b=thin@#D1DCD7;l=thin@#D1DCD7";
const B_GRID_BOT: &str = "x:b=thin@#D1DCD7";
const B_HEADER: &str = "x:b=medium@#0F7643";
const B_KPI_LBL: &str = "x:t=thin@#C4DDD1;l=thin@#C4DDD1;r=thin@#C4DDD1";
const B_KPI_VAL: &str = "x:b=medium@#0F7643;l=thin@#C4DDD1;r=thin@#C4DDD1";
const B_TOTAL: &str = "x:t=thin@#0F7643;b=double@#13342A";

fn meta_styled(
    bold: bool,
    font_size: u16,
    fg: &str,
    bg: &str,
    h_align: &str,
    border: &str,
    num_fmt: &str,
) -> CellMeta {
    CellMeta {
        bold,
        font_size,
        fg_color: fg.to_owned(),
        bg_color: bg.to_owned(),
        h_align: h_align.to_owned(),
        border: border.to_owned(),
        num_fmt: num_fmt.to_owned(),
        ..CellMeta::default()
    }
}

fn put_cell(ex: &mut SheetExtra, r: u32, c: u32, raw: impl Into<String>, meta: CellMeta) {
    ex.raw_cells.insert((r, c), raw.into());
    ex.meta.insert((r, c), meta);
}

fn paint_banner(ex: &mut SheetExtra, title: &str, subtitle: &str, last_col: u32) {
    ex.merged.push((0, 0, 0, last_col));
    ex.merged.push((1, 0, 1, last_col));
    ex.row_heights.insert(0, 36);
    ex.row_heights.insert(1, 20);
    ex.row_heights.insert(2, 10);
    ex.pkg_row_heights_pt.insert(1, 27.0);
    ex.pkg_row_heights_pt.insert(2, 15.0);
    ex.pkg_row_heights_pt.insert(3, 7.5);
    for c in 0..=last_col {
        ex.meta.insert(
            (0, c),
            meta_styled(true, 14, C_WHITE, C_TITLE_BG, "left", "none", "general"),
        );
        ex.meta.insert(
            (1, c),
            meta_styled(false, 9, C_SUBTITLE_FG, C_SUBTITLE_BG, "left", "none", "general"),
        );
    }
    ex.raw_cells.insert((0, 0), title.to_owned());
    ex.raw_cells.insert((1, 0), subtitle.to_owned());
    if let Some(m) = ex.meta.get_mut(&(0, 0)) {
        m.indent = 1;
    }
    if let Some(m) = ex.meta.get_mut(&(1, 0)) {
        m.indent = 1;
    }
}

fn paint_kpi_card(
    ex: &mut SheetExtra,
    c0: u32,
    c1: u32,
    label: &str,
    formula: &str,
    num_fmt: &str,
    val_fg: &str,
) {
    if c1 > c0 {
        ex.merged.push((3, c0, 3, c1));
        ex.merged.push((4, c0, 4, c1));
    }
    for c in c0..=c1 {
        let lbl_b = if c0 == c1 {
            B_KPI_LBL.to_owned()
        } else if c == c0 {
            "x:t=thin@#C4DDD1;l=thin@#C4DDD1".to_owned()
        } else if c == c1 {
            "x:t=thin@#C4DDD1;r=thin@#C4DDD1".to_owned()
        } else {
            "x:t=thin@#C4DDD1".to_owned()
        };
        let val_b = if c0 == c1 {
            B_KPI_VAL.to_owned()
        } else if c == c0 {
            "x:b=medium@#0F7643;l=thin@#C4DDD1".to_owned()
        } else if c == c1 {
            "x:b=medium@#0F7643;r=thin@#C4DDD1".to_owned()
        } else {
            "x:b=medium@#0F7643".to_owned()
        };
        ex.meta.insert(
            (3, c),
            meta_styled(true, 9, C_KPI_LBL_FG, C_KPI_LBL_BG, "center", &lbl_b, "general"),
        );
        ex.meta.insert(
            (4, c),
            meta_styled(true, 13, val_fg, C_KPI_VAL_BG, "center", &val_b, num_fmt),
        );
    }
    ex.raw_cells.insert((3, c0), label.to_owned());
    ex.raw_cells.insert((4, c0), formula.to_owned());
}

fn set_row_h(ex: &mut SheetExtra, r0: u32, px: u32) {
    ex.row_heights.insert(r0, px);
    ex.pkg_row_heights_pt.insert(r0 + 1, (px as f64) * 0.75);
}

fn badge_colors(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "green" => ("#166534", "#DCFCE7"),
        "blue" => ("#1E40AF", "#DBEAFE"),
        "amber" => ("#92400E", "#FEF3C7"),
        "red" => ("#991B1B", "#FEE2E2"),
        _ => ("#475569", "#EDF1F5"),
    }
}

impl StudioState {
    fn is_ru_locale(&self) -> bool {
        self.settings.language.eq_ignore_ascii_case("ru")
    }

    fn reset_cursor(&mut self) {
        self.active_row = 0;
        self.active_col = 0;
        self.sel_r0 = 0;
        self.sel_c0 = 0;
        self.sel_r1 = 0;
        self.sel_c1 = 0;
    }

    pub(super) fn load_monthly_budget_template(&mut self) {
        let ru = self.is_ru_locale();
        let t = |en: &'static str, ru_s: &'static str| if ru { ru_s } else { en };
        let sheet_name = t("Budget", "Бюджет").to_owned();
        self.file_name = "Monthly_Budget.xlsx".to_owned();
        self.sheets_order = vec![sheet_name.clone()];
        self.active_sheet = sheet_name.clone();
        self.reset_cursor();

        let mut ex = SheetExtra::default();
        for (c, w) in [(0, 210), (1, 112), (2, 112), (3, 118), (4, 104)] {
            ex.col_widths.insert(c, w);
        }

        paint_banner(
            &mut ex,
            t("Monthly Budget — Plan vs Actual", "Месячный бюджет — План и факт"),
            t(
                "Variance shows favorable (+green) vs unfavorable (-red) · Live formulas",
                "Положительное отклонение = выгодно (+зелёный), отрицательное = перерасход (-красный)",
            ),
            4,
        );
        set_row_h(&mut ex, 3, 20);
        set_row_h(&mut ex, 4, 30);
        set_row_h(&mut ex, 5, 12);

        // Top KPI bar (row 4-5 -> index 3-4)
        paint_kpi_card(&mut ex, 0, 0, t("Income", "Доходы"), "=C13", "currency", "#0F5132");
        paint_kpi_card(&mut ex, 1, 1, t("Expenses", "Расходы"), "=C26", "currency", "#991B1B");
        paint_kpi_card(&mut ex, 2, 2, t("Balance", "Остаток"), "=A5-B5", "currency", C_KPI_VAL_FG);
        paint_kpi_card(
            &mut ex,
            3,
            4,
            t("Savings Rate %", "Норма накоплений %"),
            "=IF(A5=0,0,C5/A5)",
            "0.0%",
            "#0F7643",
        );

        let headers = [
            t("Category", "Категория"),
            t("Plan", "План"),
            t("Actual", "Факт"),
            t("Variance", "Отклонение"),
            "%",
        ];

        // INCOME section banner (row 7 -> idx 6) + header (row 8 -> idx 7)
        ex.merged.push((6, 0, 6, 4));
        set_row_h(&mut ex, 6, 22);
        for c in 0..=4 {
            ex.meta.insert(
                (6, c),
                meta_styled(true, 10, C_WHITE, C_SECTION_BG, "left", "none", "general"),
            );
        }
        ex.raw_cells.insert((6, 0), t("INCOME", "ДОХОДЫ").to_owned());

        set_row_h(&mut ex, 7, 25);
        for (c, h) in headers.iter().enumerate() {
            let align = if c == 0 { "left" } else { "right" };
            put_cell(
                &mut ex,
                7,
                c as u32,
                *h,
                meta_styled(true, 10, C_WHITE, C_HEADER_BG, align, B_HEADER, "general"),
            );
        }

        let income_rows: &[(&str, &str, f64, f64)] = &[
            ("Salary", "Зарплата", 4800.0, 4800.0),
            ("Freelance / Projects", "Фриланс / проекты", 950.0, 1180.0),
            ("Dividends & Interest", "Дивиденды и %", 250.0, 220.0),
            ("Cashback & Other", "Кэшбэк и прочее", 150.0, 195.0),
        ];
        for (i, (en, ru_s, plan, actual)) in income_rows.iter().enumerate() {
            let r = 8 + i as u32;
            let er = r + 1;
            set_row_h(&mut ex, r, 22);
            let bg = if i % 2 == 1 { C_ZEBRA_BG } else { "" };
            put_cell(&mut ex, r, 0, t(en, ru_s), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 1, format!("{}", plan), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            put_cell(&mut ex, r, 2, format!("{}", actual), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            put_cell(&mut ex, r, 3, format!("=C{er}-B{er}"), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            put_cell(&mut ex, r, 4, format!("=IF(B{er}=0,0,D{er}/B{er})"), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "percent1"));
        }

        // Total Income row (row 13 -> idx 12)
        set_row_h(&mut ex, 12, 26);
        put_cell(&mut ex, 12, 0, t("Total Income", "Итого доходы"), meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "left", B_TOTAL, "general"));
        put_cell(&mut ex, 12, 1, "=SUM(B9:B12)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 12, 2, "=SUM(C9:C12)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 12, 3, "=C13-B13", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 12, 4, "=IF(B13=0,0,D13/B13)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "percent1"));

        set_row_h(&mut ex, 13, 12);

        // EXPENSES section banner (row 15 -> idx 14) + header (row 16 -> idx 15)
        ex.merged.push((14, 0, 14, 4));
        set_row_h(&mut ex, 14, 22);
        for c in 0..=4 {
            ex.meta.insert(
                (14, c),
                meta_styled(true, 10, C_WHITE, C_SECTION_BG, "left", "none", "general"),
            );
        }
        ex.raw_cells.insert((14, 0), t("EXPENSES", "РАСХОДЫ").to_owned());

        set_row_h(&mut ex, 15, 25);
        for (c, h) in headers.iter().enumerate() {
            let align = if c == 0 { "left" } else { "right" };
            put_cell(
                &mut ex,
                15,
                c as u32,
                *h,
                meta_styled(true, 10, C_WHITE, C_HEADER_BG, align, B_HEADER, "general"),
            );
        }

        let expense_rows: &[(&str, &str, f64, f64)] = &[
            ("Housing", "Жильё", 1600.0, 1600.0),
            ("Utilities", "Коммуналка", 240.0, 265.0),
            ("Groceries", "Продукты", 680.0, 615.0),
            ("Transport", "Транспорт", 220.0, 190.0),
            ("Telecom", "Связь", 140.0, 142.0),
            ("Health", "Здоровье", 260.0, 310.0),
            ("Leisure", "Досуг", 350.0, 295.0),
            ("Clothing", "Одежда", 250.0, 210.0),
            ("Reserve", "Резерв", 800.0, 800.0),
        ];
        for (i, (en, ru_s, plan, actual)) in expense_rows.iter().enumerate() {
            let r = 16 + i as u32;
            let er = r + 1;
            set_row_h(&mut ex, r, 22);
            let bg = if i % 2 == 1 { C_ZEBRA_BG } else { "" };
            put_cell(&mut ex, r, 0, t(en, ru_s), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 1, format!("{}", plan), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            put_cell(&mut ex, r, 2, format!("{}", actual), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            // Favorable variance for expenses: Plan - Actual (+ = under budget, - = overspend).
            put_cell(&mut ex, r, 3, format!("=B{er}-C{er}"), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "currency"));
            put_cell(&mut ex, r, 4, format!("=IF(B{er}=0,0,D{er}/B{er})"), meta_styled(false, 10, "", bg, "right", B_GRID_BOT, "percent1"));
        }

        // Total Expenses row (row 26 -> idx 25)
        set_row_h(&mut ex, 25, 26);
        put_cell(&mut ex, 25, 0, t("Total Expenses", "Итого расходы"), meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "left", B_TOTAL, "general"));
        put_cell(&mut ex, 25, 1, "=SUM(B17:B25)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 25, 2, "=SUM(C17:C25)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 25, 3, "=B26-C26", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 25, 4, "=IF(B26=0,0,D26/B26)", meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "right", B_TOTAL, "percent1"));

        set_row_h(&mut ex, 26, 8);

        // Net Balance row (row 28 -> idx 27)
        set_row_h(&mut ex, 27, 28);
        put_cell(&mut ex, 27, 0, t("Net Balance (Savings)", "Чистый остаток"), meta_styled(true, 11, C_KPI_VAL_FG, C_KPI_LBL_BG, "left", B_TOTAL, "general"));
        put_cell(&mut ex, 27, 1, "=B13-B26", meta_styled(true, 11, C_KPI_VAL_FG, C_KPI_LBL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 27, 2, "=C13-C26", meta_styled(true, 11, C_KPI_VAL_FG, C_KPI_LBL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 27, 3, "=C28-B28", meta_styled(true, 11, C_KPI_VAL_FG, C_KPI_LBL_BG, "right", B_TOTAL, "currency"));
        put_cell(&mut ex, 27, 4, "=IF(C13=0,0,C28/C13)", meta_styled(true, 11, C_KPI_VAL_FG, C_KPI_LBL_BG, "right", B_TOTAL, "0.0%"));

        // Conditional formatting for variances (green / amber / red arrows + negative red highlights)
        ex.cond_rules.push(CondRuleDto {
            id: 1,
            range: "E9:E13".to_owned(),
            preset: "icon_set_arrows".to_owned(),
            threshold: "0".to_owned(),
        });
        ex.cond_rules.push(CondRuleDto {
            id: 2,
            range: "E17:E26".to_owned(),
            preset: "icon_set_arrows".to_owned(),
            threshold: "0".to_owned(),
        });
        ex.cond_rules.push(CondRuleDto {
            id: 3,
            range: "D9:D13".to_owned(),
            preset: "negative_red".to_owned(),
            threshold: "0".to_owned(),
        });
        ex.cond_rules.push(CondRuleDto {
            id: 4,
            range: "D17:D26".to_owned(),
            preset: "negative_red".to_owned(),
            threshold: "0".to_owned(),
        });
        ex.cond_rules.push(CondRuleDto {
            id: 5,
            range: "E28:E28".to_owned(),
            preset: "icon_set_arrows".to_owned(),
            threshold: "0".to_owned(),
        });

        // Plan vs Actual bar chart positioned cleanly to the right of columns A..E (total width 656 + 38 = 694px)
        ex.charts.push(ChartSpecInternal {
            id: 1,
            title: t("Plan vs Actual by Category", "План vs Факт по категориям").to_owned(),
            subtitle: t("Expenses ($)", "Расходы ($)").to_owned(),
            chart_type: "bar".to_owned(),
            range: "A16:C25".to_owned(),
            x: 716.0,
            y: 88.0,
            w: 548.0,
            h: 286.0,
        });

        ex.freeze_rows = 5;
        ex.filter_range = Some((15, 0, 24, 4));
        self.extras.insert(sheet_name, ex);
        self.recalc_all();
    }

    pub(super) fn load_task_tracker_template(&mut self) {
        let ru = self.is_ru_locale();
        let t = |en: &'static str, ru_s: &'static str| if ru { ru_s } else { en };
        let sheet_name = t("Tasks", "Задачи").to_owned();
        self.file_name = "Task_Tracker.xlsx".to_owned();
        self.sheets_order = vec![sheet_name.clone()];
        self.active_sheet = sheet_name.clone();
        self.reset_cursor();

        let mut ex = SheetExtra::default();
        for (c, w) in [(0, 62), (1, 258), (2, 118), (3, 122), (4, 108), (5, 126), (6, 102), (7, 72)] {
            ex.col_widths.insert(c, w);
        }

        paint_banner(
            &mut ex,
            t("Team Task Tracker", "Трекер задач команды"),
            t(
                "Dropdowns for Priority & Status · Toggle checkboxes to update live KPIs",
                "Выпадающие списки приоритета и статуса · Флажки обновляют KPI на лету",
            ),
            7,
        );
        set_row_h(&mut ex, 3, 20);
        set_row_h(&mut ex, 4, 30);
        set_row_h(&mut ex, 5, 12);

        let st_done = t("Done", "Готово");
        let st_prog = t("In Progress", "В работе");
        let st_rev = t("Review", "Проверка");
        let st_blk = t("Blocked", "Блок");
        let st_open = t("Open", "Открыта");

        let pr_hi = t("High", "Высокий");
        let pr_md = t("Medium", "Средний");
        let pr_lo = t("Low", "Низкий");

        // KPI bar (row 4-5 -> idx 3-4)
        paint_kpi_card(&mut ex, 0, 1, t("Total Tasks", "Всего задач"), "=COUNTA(A8:A20)", "integer", C_KPI_VAL_FG);
        paint_kpi_card(&mut ex, 2, 2, t("Done", "Готово"), "=COUNTIF(H8:H20,TRUE)", "integer", "#166534");
        paint_kpi_card(
            &mut ex,
            3,
            3,
            t("In Progress", "В работе"),
            &format!("=COUNTIF(F8:F20,\"{st_prog}\")"),
            "integer",
            "#1E40AF",
        );
        paint_kpi_card(
            &mut ex,
            4,
            5,
            t("High Priority", "Высокий приоритет"),
            &format!("=COUNTIF(E8:E20,\"{pr_hi}\")"),
            "integer",
            "#991B1B",
        );
        paint_kpi_card(
            &mut ex,
            6,
            7,
            t("Completion %", "Выполнение %"),
            "=IF(A5=0,0,C5/A5)",
            "0.0%",
            "#0F7643",
        );

        // Header row (row 7 -> idx 6)
        set_row_h(&mut ex, 6, 26);
        let headers = [
            "ID",
            t("Task", "Задача"),
            t("Area", "Область"),
            t("Owner", "Ответственный"),
            t("Priority", "Приоритет"),
            t("Status", "Статус"),
            t("Due Date", "Срок"),
            t("Done", "Готово"),
        ];
        for (c, h) in headers.iter().enumerate() {
            let align = if c == 1 || c == 2 || c == 3 { "left" } else { "center" };
            put_cell(
                &mut ex,
                6,
                c as u32,
                *h,
                meta_styled(true, 10, C_WHITE, C_HEADER_BG, align, B_HEADER, "general"),
            );
        }

        // (id, task_en, task_ru, area_en, area_ru, owner_en, owner_ru, prio_idx, status_idx, y, m, d, done)
        #[allow(clippy::type_complexity)]
        let tasks: &[(&str, &str, &str, &str, &str, &str, &str, u8, u8, i64, u32, u32, bool)] = &[
            ("T-01", "Finalize Q1 KPI definitions", "Утвердить KPI на Q1", "Product", "Продукт", "Anna K.", "Анна К.", 2, 4, 2026, 1, 10, true),
            ("T-02", "Audit OOXML style round-trip", "Аудит round-trip стилей OOXML", "Backend", "Бэкенд", "Dmitry V.", "Дмитрий В.", 2, 4, 2026, 1, 12, true),
            ("T-03", "Design dark mode grid tokens", "Палитра тёмной темы сетки", "Design", "Дизайн", "Elena M.", "Елена М.", 1, 4, 2026, 1, 14, true),
            ("T-04", "Add AutoFilter date conditions", "Фильтры дат в AutoFilter", "Backend", "Бэкенд", "Sergey L.", "Сергей Л.", 2, 2, 2026, 1, 18, false),
            ("T-05", "Refactor ribbon shortcut map", "Рефактор горячих клавиш", "Frontend", "Фронтенд", "Sergey L.", "Сергей Л.", 1, 1, 2026, 1, 20, false),
            ("T-06", "Run 100k-row CSV benchmark", "Бенчмарк CSV на 100 тыс. строк", "QA", "QA", "Olga P.", "Ольга П.", 2, 1, 2026, 1, 21, false),
            ("T-07", "Review Arabic RTL layout pass", "Ревью вёрстки Arabic RTL", "Design", "Дизайн", "Elena M.", "Елена М.", 1, 2, 2026, 1, 22, false),
            ("T-08", "Update macOS notarization job", "Настроить нотаризацию macOS", "DevOps", "DevOps", "Maxim R.", "Максим Р.", 2, 3, 2026, 1, 24, false),
            ("T-09", "Verify formula error propagation", "Проверка каскада ошибок формул", "QA", "QA", "Olga P.", "Ольга П.", 2, 4, 2026, 1, 15, true),
            ("T-10", "Write user keyboard cheat sheet", "Справка по горячим клавишам", "Docs", "Доки", "Anna K.", "Анна К.", 0, 1, 2026, 1, 26, false),
            ("T-11", "Harden ZIP bomb size guards", "Усилить лимиты ZIP-бомб", "Security", "Безопасность", "Maxim R.", "Максим Р.", 2, 4, 2026, 1, 16, true),
            ("T-12", "Polish starter template charts", "Доработка графиков шаблонов", "Frontend", "Фронтенд", "Elena M.", "Елена М.", 1, 0, 2026, 1, 29, false),
            ("T-13", "Prepare release checklist v1.1", "Чек-лист релиза v1.1", "Release", "Релиз", "Anna K.", "Анна К.", 0, 0, 2026, 2, 2, false),
        ];

        for (i, row) in tasks.iter().enumerate() {
            let (id, te, tr, ae, ar, oe, or_, prio, status, y, mo, d, done) = *row;
            let r = 7 + i as u32;
            set_row_h(&mut ex, r, 23);
            let bg = if i % 2 == 1 { C_ZEBRA_BG } else { "" };

            let (pr_lbl, pr_kind) = match prio {
                2 => (pr_hi, "red"),
                1 => (pr_md, "amber"),
                _ => (pr_lo, "green"),
            };
            let (st_lbl, st_kind) = match status {
                4 => (st_done, "green"),
                3 => (st_blk, "red"),
                2 => (st_rev, "amber"),
                1 => (st_prog, "blue"),
                _ => (st_open, "neutral"),
            };
            let (p_fg, p_bg) = badge_colors(pr_kind);
            let (s_fg, s_bg) = badge_colors(st_kind);

            put_cell(&mut ex, r, 0, id, meta_styled(true, 9, "#475569", bg, "center", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 1, t(te, tr), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 2, t(ae, ar), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 3, t(oe, or_), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 4, pr_lbl, meta_styled(true, 9, p_fg, p_bg, "center", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 5, st_lbl, meta_styled(true, 9, s_fg, s_bg, "center", B_GRID_BOT, "general"));
            put_cell(
                &mut ex,
                r,
                6,
                date_serial_1900(y, mo, d).to_string(),
                meta_styled(false, 10, "", bg, "center", B_GRID_BOT, "date"),
            );
            let mut m_done = meta_styled(false, 10, "", bg, "center", B_GRID_BOT, "general");
            m_done.checkbox = Some(done);
            put_cell(&mut ex, r, 7, if done { "TRUE" } else { "FALSE" }, m_done);
        }

        // Summary footer (row 21 -> idx 20)
        set_row_h(&mut ex, 20, 26);
        for c in 0..=7 {
            ex.meta.insert(
                (20, c),
                meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "center", B_TOTAL, "general"),
            );
        }
        ex.merged.push((20, 0, 20, 1));
        ex.raw_cells.insert((20, 0), t("Summary", "Итого").to_owned());
        if let Some(m) = ex.meta.get_mut(&(20, 0)) {
            m.h_align = "left".to_owned();
        }
        ex.raw_cells.insert((20, 5), t("Completed:", "Завершено:").to_owned());
        ex.raw_cells.insert((20, 6), "=COUNTIF(H8:H20,TRUE)".to_owned());
        if let Some(m) = ex.meta.get_mut(&(20, 6)) {
            m.num_fmt = "integer".to_owned();
        }
        ex.raw_cells.insert((20, 7), "=IF(COUNTA(A8:A20)=0,0,COUNTIF(H8:H20,TRUE)/COUNTA(A8:A20))".to_owned());
        if let Some(m) = ex.meta.get_mut(&(20, 7)) {
            m.num_fmt = "0.0%".to_owned();
        }

        // Data Validation dropdowns for Priority & Status
        ex.data_validations.push(DataValidationDto {
            range: "E8:E20".to_owned(),
            kind: "list".to_owned(),
            operator: "between".to_owned(),
            formula1: format!("{pr_hi},{pr_md},{pr_lo}"),
            formula2: String::new(),
            show_dropdown: true,
            error_title: t("Invalid Priority", "Неверный приоритет").to_owned(),
            error_message: t("Choose a priority from the list.", "Выберите приоритет из списка.").to_owned(),
            allow_blank: false,
        });
        ex.data_validations.push(DataValidationDto {
            range: "F8:F20".to_owned(),
            kind: "list".to_owned(),
            operator: "between".to_owned(),
            formula1: format!("{st_open},{st_prog},{st_rev},{st_blk},{st_done}"),
            formula2: String::new(),
            show_dropdown: true,
            error_title: t("Invalid Status", "Неверный статус").to_owned(),
            error_message: t("Choose a status from the list.", "Выберите статус из списка.").to_owned(),
            allow_blank: false,
        });

        ex.freeze_rows = 7;
        ex.filter_range = Some((6, 0, 19, 7));
        self.extras.insert(sheet_name, ex);
        self.recalc_all();
    }

    pub(super) fn load_project_schedule_template(&mut self) {
        let ru = self.is_ru_locale();
        let t = |en: &'static str, ru_s: &'static str| if ru { ru_s } else { en };
        let sheet_name = t("Schedule", "График").to_owned();
        self.file_name = "Project_Schedule.xlsx".to_owned();
        self.sheets_order = vec![sheet_name.clone()];
        self.active_sheet = sheet_name.clone();
        self.reset_cursor();

        let mut ex = SheetExtra::default();
        for (c, w) in [(0, 214), (1, 102), (2, 88), (3, 88), (4, 62), (5, 86)] {
            ex.col_widths.insert(c, w);
        }
        for wk in 0..10u32 {
            ex.col_widths.insert(6 + wk, 52);
        }

        paint_banner(
            &mut ex,
            t("Project Schedule — Q1 2026 Roadmap", "График проекта — План запуска Q1 2026"),
            t(
                "10-week timeline with color bars, milestones (◆) and live duration formulas",
                "Шкала на 10 недель с полосами этапов, вехами (◆) и формулами длительности",
            ),
            15,
        );
        set_row_h(&mut ex, 3, 20);
        set_row_h(&mut ex, 4, 30);
        set_row_h(&mut ex, 5, 12);

        // KPI bar (row 4-5 -> idx 3-4)
        paint_kpi_card(&mut ex, 0, 0, t("Total Phases", "Всего этапов"), "=COUNTA(A8:A18)", "integer", C_KPI_VAL_FG);
        paint_kpi_card(&mut ex, 1, 2, t("Avg Progress", "Средний прогресс"), "=AVERAGE(F8:F18)", "0%", "#1E40AF");
        paint_kpi_card(&mut ex, 3, 4, t("Start", "Старт"), "=MIN(C8:C18)", "date", C_KPI_VAL_FG);
        paint_kpi_card(&mut ex, 5, 7, t("Finish", "Финал"), "=MAX(D8:D18)", "date", C_KPI_VAL_FG);
        paint_kpi_card(&mut ex, 8, 11, t("Total Span (days)", "Общий срок (дн.)"), "=MAX(D8:D18)-MIN(C8:C18)+1", "integer", "#0F7643");
        paint_kpi_card(&mut ex, 12, 15, t("Milestones", "Вехи"), "=COUNTIF(E8:E18,1)", "integer", "#92400E");

        // Header row (row 7 -> idx 6)
        set_row_h(&mut ex, 6, 26);
        let headers = [
            t("Phase / Milestone", "Этап / Веха"),
            t("Owner", "Владелец"),
            t("Start", "Старт"),
            t("Finish", "Финиш"),
            t("Days", "Дн."),
            t("Progress", "Прогресс"),
        ];
        for (c, h) in headers.iter().enumerate() {
            let align = if c <= 1 { "left" } else { "center" };
            put_cell(
                &mut ex,
                6,
                c as u32,
                *h,
                meta_styled(true, 10, C_WHITE, C_HEADER_BG, align, B_HEADER, "general"),
            );
        }
        for wk in 0..10u32 {
            let lbl = if ru { format!("Нед. {}", wk + 1) } else { format!("W{}", wk + 1) };
            put_cell(
                &mut ex,
                6,
                6 + wk,
                lbl,
                meta_styled(true, 9, C_WHITE, C_HEADER_BG, "center", B_HEADER, "general"),
            );
        }

        // (name_en, name_ru, owner_en, owner_ru, s(y,m,d), e(y,m,d), progress, w_start_0, w_end_0, bar_color, is_milestone)
        #[allow(clippy::type_complexity)]
        let phases: &[(&str, &str, &str, &str, (i64, u32, u32), (i64, u32, u32), f64, u32, u32, &str, bool)] = &[
            ("Discovery & Requirements", "Исследование и ТЗ", "Anna K.", "Анна К.", (2026, 1, 5), (2026, 1, 16), 1.0, 0, 1, "#0F7643", false),
            ("◆ Spec Sign-Off", "◆ Согласование ТЗ", "PM", "PM", (2026, 1, 16), (2026, 1, 16), 1.0, 1, 1, "#D97706", true),
            ("Architecture & Schema", "Архитектура и БД", "Dmitry V.", "Дмитрий В.", (2026, 1, 19), (2026, 1, 30), 1.0, 2, 3, "#1E5F74", false),
            ("UI/UX Prototypes", "Прототипы UI/UX", "Elena M.", "Елена М.", (2026, 1, 19), (2026, 2, 1), 0.9, 2, 3, "#7C3AED", false),
            ("Core API Implementation", "Разработка API", "Dmitry V.", "Дмитрий В.", (2026, 1, 29), (2026, 2, 19), 0.75, 3, 6, "#2563EB", false),
            ("Grid UI & Charts", "Сетка UI и графики", "Sergey L.", "Сергей Л.", (2026, 2, 2), (2026, 2, 22), 0.6, 4, 6, "#0D9488", false),
            ("◆ Alpha Milestone", "◆ Альфа-версия", "Team", "Команда", (2026, 2, 20), (2026, 2, 20), 1.0, 6, 6, "#D97706", true),
            ("QA & Load Testing", "Тестирование и QA", "Olga P.", "Ольга П.", (2026, 2, 23), (2026, 3, 5), 0.35, 7, 8, "#0284C7", false),
            ("Security Audit", "Аудит безопасности", "Maxim R.", "Максим Р.", (2026, 2, 26), (2026, 3, 8), 0.2, 7, 8, "#DC2626", false),
            ("Docs & Release Prep", "Документация и релиз", "Anna K.", "Анна К.", (2026, 3, 2), (2026, 3, 12), 0.15, 8, 9, "#4F46E5", false),
            ("◆ Public Launch", "◆ Публичный релиз", "Team", "Команда", (2026, 3, 13), (2026, 3, 13), 0.0, 9, 9, "#D97706", true),
        ];

        for (i, p) in phases.iter().enumerate() {
            let (ne, nr, oe, or_, sd, ed, prog, ws, we, bar_col, is_ms) = *p;
            let r = 7 + i as u32;
            let er = r + 1;
            set_row_h(&mut ex, r, 23);
            let bg = if is_ms {
                "#FEF3C7"
            } else if i % 2 == 1 {
                C_ZEBRA_BG
            } else {
                ""
            };
            let name_fg = if is_ms { "#92400E" } else { "" };

            put_cell(&mut ex, r, 0, t(ne, nr), meta_styled(is_ms, 10, name_fg, bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 1, t(oe, or_), meta_styled(false, 10, "", bg, "left", B_GRID_BOT, "general"));
            put_cell(&mut ex, r, 2, date_serial_1900(sd.0, sd.1, sd.2).to_string(), meta_styled(false, 10, "", bg, "center", B_GRID_BOT, "date"));
            put_cell(&mut ex, r, 3, date_serial_1900(ed.0, ed.1, ed.2).to_string(), meta_styled(false, 10, "", bg, "center", B_GRID_BOT, "date"));
            put_cell(&mut ex, r, 4, format!("=D{er}-C{er}+1"), meta_styled(is_ms, 10, name_fg, bg, "center", B_GRID_BOT, "integer"));
            put_cell(&mut ex, r, 5, format!("{prog}"), meta_styled(false, 10, "", bg, "center", B_GRID_BOT, "percent"));

            // Mini-Gantt week cells (G..P -> cols 6..15)
            for wk in 0..10u32 {
                let c = 6 + wk;
                let active = wk >= ws && wk <= we;
                if active {
                    if is_ms {
                        put_cell(
                            &mut ex,
                            r,
                            c,
                            "◆",
                            meta_styled(true, 11, C_WHITE, bar_col, "center", B_GRID, "general"),
                        );
                    } else {
                        let (txt, fmt) = if wk == ws { (format!("=F{er}"), "percent") } else { (String::new(), "general") };
                        put_cell(
                            &mut ex,
                            r,
                            c,
                            txt,
                            meta_styled(true, 8, C_WHITE, bar_col, "center", B_GRID_BOT, fmt),
                        );
                    }
                } else {
                    ex.meta.insert(
                        (r, c),
                        meta_styled(false, 9, "", bg, "center", B_GRID, "general"),
                    );
                }
            }
        }

        // Summary row (row 19 -> idx 18)
        set_row_h(&mut ex, 18, 26);
        for c in 0..=15 {
            ex.meta.insert(
                (18, c),
                meta_styled(true, 10, C_TOTAL_FG, C_TOTAL_BG, "center", B_TOTAL, "general"),
            );
        }
        ex.raw_cells.insert((18, 0), t("Project Summary", "Итого по проекту").to_owned());
        if let Some(m) = ex.meta.get_mut(&(18, 0)) {
            m.h_align = "left".to_owned();
        }
        ex.raw_cells.insert((18, 2), "=MIN(C8:C18)".to_owned());
        if let Some(m) = ex.meta.get_mut(&(18, 2)) {
            m.num_fmt = "date".to_owned();
        }
        ex.raw_cells.insert((18, 3), "=MAX(D8:D18)".to_owned());
        if let Some(m) = ex.meta.get_mut(&(18, 3)) {
            m.num_fmt = "date".to_owned();
        }
        ex.raw_cells.insert((18, 4), "=D19-C19+1".to_owned());
        if let Some(m) = ex.meta.get_mut(&(18, 4)) {
            m.num_fmt = "integer".to_owned();
        }
        ex.raw_cells.insert((18, 5), "=AVERAGE(F8:F18)".to_owned());
        if let Some(m) = ex.meta.get_mut(&(18, 5)) {
            m.num_fmt = "percent".to_owned();
        }

        // Legend row (row 20 -> idx 19 spacer, row 21 -> idx 20)
        set_row_h(&mut ex, 19, 8);
        set_row_h(&mut ex, 20, 20);
        ex.merged.push((20, 0, 20, 5));
        ex.merged.push((20, 6, 20, 15));
        put_cell(
            &mut ex,
            20,
            0,
            t("◆ Amber row = Milestone (1-day gate)", "◆ Янтарная строка = веха (контрольная точка)"),
            meta_styled(false, 9, "#64748B", "", "left", "none", "general"),
        );
        put_cell(
            &mut ex,
            20,
            6,
            t("Timeline: Jan 5, 2026 (W1) — Mar 15, 2026 (W10)", "Период: 5 янв 2026 (Нед. 1) — 15 мар 2026 (Нед. 10)"),
            meta_styled(false, 9, "#64748B", "", "right", "none", "general"),
        );

        // Progress dataBar
        ex.cond_rules.push(CondRuleDto {
            id: 1,
            range: "F8:F18".to_owned(),
            preset: "data_bar_green".to_owned(),
            threshold: "0".to_owned(),
        });

        ex.freeze_rows = 7;
        ex.filter_range = Some((6, 0, 17, 5));
        self.extras.insert(sheet_name, ex);
        self.recalc_all();
    }
}
