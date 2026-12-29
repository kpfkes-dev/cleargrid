#![forbid(unsafe_code)]

//! Headless model backing `cleargrid-desktop`: integrates `Workbook`, `CommandHistory`,
//! `CalcEngine`, `UdfRegistry`, `CoreFunctions`, `audit_workbook_risk`, `xray_trace_formula`,
//! `BridgeSession` PR diffs, and `.xlsx`/`.cgrid` file I/O.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use agent_bridge::{BridgeSession, PermissionMode, SandboxPolicy, UdfRegistry};
use auditing_views::{audit_workbook_risk, xray_trace_formula, RiskReport, RiskSheetInput};
use calc_graph::{CalcConfig, CalcEngine, CellKey, FunctionHandler};
use engine_core::{
    col_index_to_label, CellCoord, CellRange1, CellValue, Col1, Command, CommandHistory,
    DateSystem, Row1, Workbook,
};
use functions_core::{eval_with_core_functions, CoreFunctions};
use xlsx_io::{
    export_cgrid, import_cgrid, read_package, write_package, PackageKind, SheetChartSpec,
    SheetComment, SheetCondRule, SheetModel, WorkbookPackage, ZipLimits,
};

struct CombinedHandler {
    core: CoreFunctions,
    udfs: UdfRegistry,
}

impl FunctionHandler for CombinedHandler {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.call_with_date_system(name, args, false)
    }

    fn call_with_date_system(
        &self,
        name: &str,
        args: &[CellValue],
        date_1904: bool,
    ) -> Option<CellValue> {
        self.udfs
            .call(name, args)
            .or_else(|| self.core.call_with_date_system(name, args, date_1904))
    }

    fn eval_special_formula(
        &self,
        formula: &str,
        eval_sub: &dyn Fn(&str) -> CellValue,
    ) -> Option<CellValue> {
        self.core.eval_special_formula(formula, eval_sub)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    None,
    XRay,
    PrDiff,
    Risk,
    Heatmap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteMode {
    All,
    Values,
    Formulas,
    Formatting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    #[default]
    Auto,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellValueKind {
    Empty,
    Text,
    Numeric,
    BoolOrError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderPreset {
    #[default]
    None,
    All,
    Bottom,
    ThickBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberFmt {
    #[default]
    General,
    Number2,
    Currency,
    Percent,
    Date,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub fg_rgb: Option<[u8; 3]>,
    pub bg_rgb: Option<[u8; 3]>,
    pub border: BorderPreset,
    pub align: HAlign,
    pub valign: VAlign,
    pub num_fmt: NumberFmt,
    pub font_size: u8,
    pub font_family: u8,
    pub wrap_text: bool,
    pub decimals: u8,
    pub thousands: bool,
    pub neg_red: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondOp {
    GreaterThan,
    LessThan,
    Equal,
    Contains,
}

impl CondOp {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GreaterThan => ">",
            Self::LessThan => "<",
            Self::Equal => "=",
            Self::Contains => "contains",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondPreset {
    GreenFill,
    YellowFill,
    RedFill,
    AccentBold,
    DataBarBlue,
    DataBarGreen,
    IconSetArrows,
}

impl CondPreset {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GreenFill => "Green Fill",
            Self::YellowFill => "Yellow Fill",
            Self::RedFill => "Red Fill",
            Self::AccentBold => "Accent Bold",
            Self::DataBarBlue => "Data Bar (Blue)",
            Self::DataBarGreen => "Data Bar (Green)",
            Self::IconSetArrows => "Icon Set (Arrows)",
        }
    }

    pub const fn bg_rgb(self) -> Option<[u8; 3]> {
        match self {
            Self::GreenFill => Some([0xD4, 0xF0, 0xDF]),
            Self::YellowFill => Some([0xFF, 0xF3, 0xC4]),
            Self::RedFill => Some([0xFB, 0xDC, 0xDA]),
            Self::AccentBold | Self::DataBarBlue | Self::DataBarGreen | Self::IconSetArrows => None,
        }
    }

    pub const fn fg_rgb(self) -> [u8; 3] {
        match self {
            Self::GreenFill => [0x0D, 0x54, 0x36],
            Self::YellowFill => [0x7A, 0x4E, 0x00],
            Self::RedFill => [0x8E, 0x1B, 0x14],
            Self::AccentBold | Self::DataBarGreen => [0x0E, 0x6E, 0x48],
            Self::DataBarBlue => [0x1D, 0x5F, 0xA8],
            Self::IconSetArrows => [0x1B, 0x20, 0x28],
        }
    }
}

/// Visual overlay computed from conditional formatting rules (Data Bars / Icon Sets).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CondVisual {
    pub bar: Option<(f32, [u8; 3])>, // (fraction 0.0..=1.0, rgb)
    pub icon_tier: Option<i8>,       // -1 down (red), 0 flat (amber), 1 up (green)
}

#[derive(Debug, Clone)]
pub struct CondFormatRule {
    pub r0: u32,
    pub c0: u32,
    pub r1: u32,
    pub c1: u32,
    pub op: CondOp,
    pub threshold: String,
    pub preset: CondPreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValidationKind {
    #[default]
    Any,
    WholeNumber,
    Decimal,
    List,
    TextLength,
}

impl ValidationKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::WholeNumber => "Whole Number",
            Self::Decimal => "Decimal",
            Self::List => "List",
            Self::TextLength => "Text Length",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ValidationRuleDef {
    pub kind: ValidationKind,
    pub min: String,
    pub max: String,
    pub list_csv: String,
}

#[derive(Debug, Clone)]
pub struct RecentEntry {
    pub name: String,
    pub path: PathBuf,
    pub subtitle: String,
    pub modified: String,
    pub pinned: bool,
}

pub struct DesktopModel {
    pub workbook: Workbook,
    pub history: CommandHistory,
    pub calc: CalcEngine,
    handler: CombinedHandler,
    pub bridge: BridgeSession,
    pub sheet_idx: usize,
    pub sheet_name: String,
    pub sheet_names: Vec<String>,
    pub active_file: Option<PathBuf>,
    pub recent_files: Vec<RecentEntry>,
    pub risk_report: RiskReport,
    pub raw_cells: BTreeMap<(u32, u32), String>,
    pub cell_styles: BTreeMap<(u32, u32), CellStyle>,
    pub cond_rules: Vec<CondFormatRule>,
    pub validations: BTreeMap<(u32, u32), ValidationRuleDef>,
    pub merged_ranges: Vec<(u32, u32, u32, u32)>,
    pub named_ranges: BTreeMap<String, String>,
    pub trace_origin: Option<(u32, u32)>,
    pub trace_precedents: Vec<(u32, u32)>,
    pub trace_dependents: Vec<(u32, u32)>,
    pub grouped_rows: Vec<(u32, u32)>,
    pub comments: BTreeMap<(u32, u32), String>,
    pub checkboxes: BTreeMap<(u32, u32), bool>,
    pub hyperlinks: BTreeMap<(u32, u32), String>,
    pub sparklines: BTreeMap<(u32, u32), Vec<f64>>,
    pub sheet_charts: Vec<crate::sheet_chart::SheetChart>,
    pub next_chart_id: u64,
    pub col_widths_px: BTreeMap<u32, u32>,
    pub freeze_rows: u32,
    pub freeze_cols: u32,
    pub auto_filter_ref: Option<String>,
    pub print_area: Option<(u32, u32, u32, u32)>,
    pub print_scale: u32,
    pub page_margins: u8,
    pub page_size: u8,
    pub header_text: String,
    pub footer_text: String,
    pub ink_strokes: Vec<Vec<(f32, f32)>>,
    pub clipboard: String,
    pub clip_raw: Vec<Vec<String>>,
    pub clip_val: Vec<Vec<String>>,
    pub clip_style: Vec<Vec<CellStyle>>,
    pub clip_origin: (u32, u32),
    pub clip_is_cut: bool,
    pub column_filters: BTreeMap<u32, std::collections::BTreeSet<String>>,
    pub recorded_actions: Vec<(String, String)>,
    pub status_msg: String,
    pub panel_kind: PanelKind,
    pub panel_title: String,
    pub panel_lines: Vec<String>,
    pub active_branch: Option<String>,
    pub app_settings: settings_engine::AppSettings,
    pub wb_settings: settings_engine::WorkbookSettings,
    pub allow_plugins: bool,
    pub allow_vba: bool,
    pub spell_check: bool,
    pub a11y_hints: bool,
}

impl DesktopModel {
    pub fn new() -> Self {
        let mut workbook = Workbook::new(DateSystem::Date1900);
        let sheet_name = "Sheet1".to_owned();
        let sheet_idx = workbook.add_sheet(&sheet_name).expect("add Sheet1");
        let mut calc = CalcEngine::new(CalcConfig::default());
        let _ = calc.add_sheet(&sheet_name);

        let mut udfs = UdfRegistry::new(SandboxPolicy::default());
        let _ = udfs.register_native("CG_PING", |_| CellValue::Text("pong".to_owned()));

        let mut model = Self {
            workbook,
            history: CommandHistory::new(),
            calc,
            handler: CombinedHandler {
                core: CoreFunctions,
                udfs,
            },
            bridge: BridgeSession::new(),
            sheet_idx,
            sheet_name: sheet_name.clone(),
            sheet_names: vec![sheet_name],
            active_file: None,
            recent_files: Vec::new(),
            risk_report: audit_workbook_risk(&[]),
            raw_cells: BTreeMap::new(),
            cell_styles: BTreeMap::new(),
            cond_rules: Vec::new(),
            validations: BTreeMap::new(),
            merged_ranges: Vec::new(),
            named_ranges: BTreeMap::new(),
            trace_origin: None,
            trace_precedents: Vec::new(),
            trace_dependents: Vec::new(),
            grouped_rows: Vec::new(),
            comments: BTreeMap::new(),
            checkboxes: BTreeMap::new(),
            hyperlinks: BTreeMap::new(),
            sparklines: BTreeMap::new(),
            sheet_charts: Vec::new(),
            next_chart_id: 1,
            col_widths_px: BTreeMap::new(),
            freeze_rows: 0,
            freeze_cols: 0,
            auto_filter_ref: None,
            print_area: None,
            print_scale: 100,
            page_margins: 0,
            page_size: 0,
            header_text: String::new(),
            footer_text: "Page &P".to_owned(),
            ink_strokes: Vec::new(),
            clipboard: String::new(),
            clip_raw: Vec::new(),
            clip_val: Vec::new(),
            clip_style: Vec::new(),
            clip_origin: (1, 1),
            clip_is_cut: false,
            column_filters: BTreeMap::new(),
            recorded_actions: Vec::new(),
            status_msg: "Ready".to_owned(),
            panel_kind: PanelKind::None,
            panel_title: String::new(),
            panel_lines: Vec::new(),
            active_branch: None,
            app_settings: settings_engine::AppSettings::default(),
            wb_settings: settings_engine::WorkbookSettings::default(),
            allow_plugins: true,
            allow_vba: false,
            spell_check: true,
            a11y_hints: true,
        };

        let seed: &[(u32, u32, &str)] = &[
            (1, 1, "ClearGrid"),
            (1, 2, "Native Rust"),
            (1, 3, "Status"),
            (2, 1, "Rows"),
            (2, 2, "1048576"),
            (2, 3, "Virtualized"),
            (3, 1, "Cols"),
            (3, 2, "16384"),
            (3, 3, "Virtualized"),
            (4, 1, "Demo Formula"),
            (4, 2, "=SUM(10,20,30)"),
            (4, 3, "=ROUND(3.14159,2)"),
        ];
        for &(r, c, raw) in seed {
            model.apply_raw_no_history(r, c, raw);
        }
        model.named_ranges.insert("DemoSum".to_owned(), "Sheet1!$B$4".to_owned());
        model.recalculate_and_audit();
        model
    }

    pub fn reset_blank(&mut self) {
        let mut fresh = Self::new();
        fresh.recent_files = self.recent_files.clone();
        fresh.app_settings = self.app_settings.clone();
        fresh.wb_settings = self.wb_settings.clone();
        fresh.allow_plugins = self.allow_plugins;
        fresh.allow_vba = self.allow_vba;
        fresh.spell_check = self.spell_check;
        fresh.a11y_hints = self.a11y_hints;
        fresh.status_msg = "New workbook".to_owned();
        *self = fresh;
    }

    pub fn load_template(&mut self, template_id: &str) {
        self.reset_blank();
        self.raw_cells.clear();
        self.cell_styles.clear();
        let rows: &[(u32, u32, &str)] = match template_id {
            "budget" => &[
                (1, 1, "Category"), (1, 2, "Planned"), (1, 3, "Actual"), (1, 4, "Delta"),
                (2, 1, "Housing"), (2, 2, "1200"), (2, 3, "1200"), (2, 4, "=C2-B2"),
                (3, 1, "Food"), (3, 2, "450"), (3, 3, "410"), (3, 4, "=C3-B3"),
                (4, 1, "Utilities"), (4, 2, "180"), (4, 3, "195"), (4, 4, "=C4-B4"),
                (5, 1, "Total"), (5, 2, "=SUM(B2:B4)"), (5, 3, "=SUM(C2:C4)"), (5, 4, "=SUM(D2:D4)"),
            ],
            "tracker" => &[
                (1, 1, "Task"), (1, 2, "Owner"), (1, 3, "Status"), (1, 4, "Progress"),
                (2, 1, "Core Engine"), (2, 2, "Alex"), (2, 3, "Done"), (2, 4, "1.0"),
                (3, 1, "UI Shell"), (3, 2, "Mila"), (3, 3, "In Progress"), (3, 4, "0.75"),
                (4, 1, "Docs"), (4, 2, "Sam"), (4, 3, "Queued"), (4, 4, "0.25"),
                (5, 1, "Average"), (5, 2, ""), (5, 3, ""), (5, 4, "=AVERAGE(D2:D4)"),
            ],
            "schedule" => &[
                (1, 1, "Phase"), (1, 2, "Start Day"), (1, 3, "Duration"), (1, 4, "End Day"),
                (2, 1, "Discovery"), (2, 2, "1"), (2, 3, "5"), (2, 4, "=B2+C2"),
                (3, 1, "Build"), (3, 2, "=D2"), (3, 3, "14"), (3, 4, "=B3+C3"),
                (4, 1, "QA"), (4, 2, "=D3"), (4, 3, "4"), (4, 4, "=B4+C4"),
            ],
            _ => &[
                (1, 1, "ClearGrid"), (1, 2, "Native Rust"), (1, 3, "Status"),
                (2, 1, "Rows"), (2, 2, "1048576"), (2, 3, "Virtualized"),
                (3, 1, "Cols"), (3, 2, "16384"), (3, 3, "Virtualized"),
                (4, 1, "Demo Formula"), (4, 2, "=SUM(10,20,30)"), (4, 3, "=ROUND(3.14159,2)"),
            ],
        };
        for &(r, c, raw) in rows {
            self.apply_raw_no_history(r, c, raw);
        }
        for c in 1..=4 {
            if self.raw_cells.contains_key(&(1, c)) {
                self.set_style(
                    1,
                    c,
                    CellStyle {
                        bold: true,
                        bg_rgb: Some([0xE6, 0xF2, 0xEC]),
                        ..CellStyle::default()
                    },
                );
            }
        }
        self.recalculate_and_audit();
        self.status_msg = format!("Loaded template: {template_id}");
    }

    pub fn add_sheet(&mut self) {
        let n = self.sheet_names.len() + 1;
        let name = format!("Sheet{n}");
        if let Ok(idx) = self.workbook.add_sheet(&name) {
            let _ = self.calc.add_sheet(&name);
            self.sheet_names.push(name.clone());
            self.sheet_idx = idx;
            self.sheet_name = name;
            self.status_msg = format!("Added {}", self.sheet_name);
        }
    }

    pub fn select_sheet(&mut self, idx: usize) {
        if let Some(name) = self.sheet_names.get(idx).cloned() {
            self.sheet_idx = idx;
            self.sheet_name = name;
            self.status_msg = format!("Sheet: {}", self.sheet_name);
        }
    }

    pub fn rename_sheet(&mut self, idx: usize, new_name: &str) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(slot) = self.sheet_names.get_mut(idx) {
            *slot = trimmed.to_owned();
            if self.sheet_idx == idx {
                self.sheet_name = trimmed.to_owned();
            }
            self.status_msg = format!("Renamed sheet to {trimmed}");
        }
    }

    pub fn style_of(&self, r: u32, c: u32) -> CellStyle {
        self.cell_styles.get(&(r, c)).copied().unwrap_or_default()
    }

    pub fn set_style(&mut self, r: u32, c: u32, style: CellStyle) {
        if style == CellStyle::default() {
            self.cell_styles.remove(&(r, c));
        } else {
            self.cell_styles.insert((r, c), style);
        }
    }

    pub fn display_styled(&self, r: u32, c: u32) -> String {
        self.display_styled_meta(r, c).0
    }

    /// Returns `(display_text, optional_color_override_rgb, value_kind)` for grid rendering.
    /// Supports `[Red]` negative styling on `Currency`/`Number2` (when `neg_red` is true or
    /// format is `Currency` with a negative value) and classifies numeric/bool/error/text
    /// for Excel-style default alignment and `###` numeric overflow.
    pub fn display_styled_meta(&self, r: u32, c: u32) -> (String, Option<[u8; 3]>, CellValueKind) {
        let base = self.display_of(r, c);
        if base.is_empty() {
            return (base, None, CellValueKind::Empty);
        }
        let upper = base.to_ascii_uppercase();
        if upper == "TRUE" || upper == "FALSE" || (base.starts_with('#') && (base.ends_with('!') || base.ends_with('?') || base == "#N/A")) {
            let color = if base.starts_with('#') {
                Some([0xC4, 0x2B, 0x1C])
            } else {
                None
            };
            return (base, color, CellValueKind::BoolOrError);
        }
        let st = self.style_of(r, c);
        let fmt = st.num_fmt;
        if fmt == NumberFmt::Text {
            return (base, None, CellValueKind::Text);
        }
        let Ok(n) = base.parse::<f64>() else {
            return (base, None, CellValueKind::Text);
        };
        let is_neg = n < 0.0;
        let color_override = if is_neg && (st.neg_red || fmt == NumberFmt::Currency) {
            Some([0xC4, 0x2B, 0x1C])
        } else {
            None
        };
        if fmt == NumberFmt::General {
            return (base, color_override, CellValueKind::Numeric);
        }
        let dec = if st.decimals == 0 { 2 } else { usize::from(st.decimals.min(6)) };
        let formatted = match fmt {
            NumberFmt::Number2 => format!("{n:.dec$}"),
            NumberFmt::Currency => {
                if is_neg {
                    format!("-${:.dec$}", n.abs())
                } else {
                    format!("${n:.dec$}")
                }
            }
            NumberFmt::Percent => format!("{:.1}%", n * 100.0),
            NumberFmt::Date => format!("Serial {}", n.round() as i64),
            NumberFmt::General | NumberFmt::Text => return (base, color_override, CellValueKind::Numeric),
        };
        let out = if st.thousands && (fmt == NumberFmt::Number2 || fmt == NumberFmt::Currency) {
            add_thousands_sep(&formatted)
        } else {
            formatted
        };
        (out, color_override, CellValueKind::Numeric)
    }

    pub fn insert_sheet_chart(&mut self, title: String, chart_type: u8, bounds: (u32, u32, u32, u32)) -> u64 {
        let id = self.next_chart_id;
        self.next_chart_id += 1;
        let ch = crate::sheet_chart::SheetChart::new(id, title, chart_type, bounds);
        self.sheet_charts.push(ch);
        self.status_msg = format!("Inserted chart on sheet (#{id})");
        id
    }

    pub fn eval_cond_format(&self, r: u32, c: u32) -> Option<CondPreset> {
        let disp = self.display_of(r, c);
        if disp.is_empty() {
            return None;
        }
        let num = disp.parse::<f64>().ok();
        for rule in &self.cond_rules {
            if r < rule.r0 || r > rule.r1 || c < rule.c0 || c > rule.c1 {
                continue;
            }
            if matches!(
                rule.preset,
                CondPreset::DataBarBlue | CondPreset::DataBarGreen | CondPreset::IconSetArrows
            ) {
                continue;
            }
            let matched = match rule.op {
                CondOp::GreaterThan => match (num, rule.threshold.trim().parse::<f64>().ok()) {
                    (Some(a), Some(b)) => a > b,
                    _ => false,
                },
                CondOp::LessThan => match (num, rule.threshold.trim().parse::<f64>().ok()) {
                    (Some(a), Some(b)) => a < b,
                    _ => false,
                },
                CondOp::Equal => {
                    if let (Some(a), Some(b)) = (num, rule.threshold.trim().parse::<f64>().ok()) {
                        (a - b).abs() < 1e-9
                    } else {
                        disp.eq_ignore_ascii_case(rule.threshold.trim())
                    }
                }
                CondOp::Contains => {
                    !rule.threshold.is_empty()
                        && disp.to_lowercase().contains(&rule.threshold.to_lowercase())
                }
            };
            if matched {
                return Some(rule.preset);
            }
        }
        None
    }

    /// Computes Data Bar fill fraction (0.0..=1.0) and 3-tier Icon Set state (-1, 0, 1)
    /// across the rule's numeric range.
    pub fn eval_cond_visual(&self, r: u32, c: u32) -> CondVisual {
        let mut vis = CondVisual {
            bar: None,
            icon_tier: None,
        };
        let disp = self.display_of(r, c);
        let Ok(val) = disp.trim().parse::<f64>() else {
            return vis;
        };
        for rule in &self.cond_rules {
            if r < rule.r0 || r > rule.r1 || c < rule.c0 || c > rule.c1 {
                continue;
            }
            match rule.preset {
                CondPreset::DataBarBlue | CondPreset::DataBarGreen => {
                    let mut min_v = f64::INFINITY;
                    let mut max_v = f64::NEG_INFINITY;
                    for rr in rule.r0..=rule.r1 {
                        for cc in rule.c0..=rule.c1 {
                            if let Ok(v) = self.display_of(rr, cc).trim().parse::<f64>() {
                                min_v = min_v.min(v);
                                max_v = max_v.max(v);
                            }
                        }
                    }
                    let frac = cond_bar_fraction(val, min_v, max_v);
                    let rgb = if rule.preset == CondPreset::DataBarBlue {
                        [0x5B, 0x9B, 0xD5]
                    } else {
                        [0x63, 0xBE, 0x7B]
                    };
                    vis.bar = Some((frac, rgb));
                }
                CondPreset::IconSetArrows => {
                    let mut min_v = f64::INFINITY;
                    let mut max_v = f64::NEG_INFINITY;
                    for rr in rule.r0..=rule.r1 {
                        for cc in rule.c0..=rule.c1 {
                            if let Ok(v) = self.display_of(rr, cc).trim().parse::<f64>() {
                                min_v = min_v.min(v);
                                max_v = max_v.max(v);
                            }
                        }
                    }
                    vis.icon_tier = Some(cond_icon_tier(val, min_v, max_v));
                }
                _ => {}
            }
        }
        vis
    }

    pub fn is_valid_cell(&self, r: u32, c: u32) -> Result<(), String> {
        let Some(rule) = self.validations.get(&(r, c)) else {
            return Ok(());
        };
        let disp = self.display_of(r, c);
        if disp.is_empty() || rule.kind == ValidationKind::Any {
            return Ok(());
        }
        match rule.kind {
            ValidationKind::Any => Ok(()),
            ValidationKind::WholeNumber => {
                let n = disp.parse::<f64>().map_err(|_| "Must be an integer".to_owned())?;
                if n.fract() != 0.0 {
                    return Err("Must be a whole number".to_owned());
                }
                if let Ok(lo) = rule.min.trim().parse::<f64>() {
                    if n < lo { return Err(format!("Must be >= {lo}")); }
                }
                if let Ok(hi) = rule.max.trim().parse::<f64>() {
                    if n > hi { return Err(format!("Must be <= {hi}")); }
                }
                Ok(())
            }
            ValidationKind::Decimal => {
                let n = disp.parse::<f64>().map_err(|_| "Must be a number".to_owned())?;
                if let Ok(lo) = rule.min.trim().parse::<f64>() {
                    if n < lo { return Err(format!("Must be >= {lo}")); }
                }
                if let Ok(hi) = rule.max.trim().parse::<f64>() {
                    if n > hi { return Err(format!("Must be <= {hi}")); }
                }
                Ok(())
            }
            ValidationKind::List => {
                let allowed: Vec<&str> = rule.list_csv.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if allowed.iter().any(|a| a.eq_ignore_ascii_case(disp.trim())) {
                    Ok(())
                } else {
                    Err(format!("Allowed: {}", allowed.join(", ")))
                }
            }
            ValidationKind::TextLength => {
                let len = disp.chars().count() as f64;
                if let Ok(lo) = rule.min.trim().parse::<f64>() {
                    if len < lo { return Err(format!("Length >= {lo}")); }
                }
                if let Ok(hi) = rule.max.trim().parse::<f64>() {
                    if len > hi { return Err(format!("Length <= {hi}")); }
                }
                Ok(())
            }
        }
    }

    pub fn find_matches(&self, query: &str, match_case: bool) -> Vec<(u32, u32)> {
        if query.is_empty() {
            return Vec::new();
        }
        let q = if match_case {
            query.to_owned()
        } else {
            query.to_lowercase()
        };
        let mut out = Vec::new();
        for (&(r, c), raw) in &self.raw_cells {
            let hay = if match_case {
                raw.clone()
            } else {
                raw.to_lowercase()
            };
            if hay.contains(&q) {
                out.push((r, c));
            }
        }
        out
    }

    pub fn replace_cell(&mut self, r: u32, c: u32, query: &str, replacement: &str, match_case: bool) -> bool {
        let raw = self.raw_of(r, c).to_owned();
        if query.is_empty() || raw.is_empty() {
            return false;
        }
        let updated = if match_case {
            if !raw.contains(query) {
                return false;
            }
            raw.replace(query, replacement)
        } else {
            let lo_raw = raw.to_lowercase();
            let lo_q = query.to_lowercase();
            if let Some(pos) = lo_raw.find(&lo_q) {
                let mut s = raw.clone();
                s.replace_range(pos..pos + lo_q.len(), replacement);
                s
            } else {
                return false;
            }
        };
        self.set_cell_raw(r, c, &updated);
        true
    }

    pub fn replace_all(&mut self, query: &str, replacement: &str, match_case: bool) -> usize {
        let hits = self.find_matches(query, match_case);
        let mut count = 0usize;
        for (r, c) in hits {
            if self.replace_cell(r, c, query, replacement, match_case) {
                count += 1;
            }
        }
        self.status_msg = format!("Replaced {count} cell(s)");
        count
    }

    pub fn insert_row(&mut self, at_row: u32) {
        let prev = std::mem::take(&mut self.raw_cells);
        for ((r, c), v) in prev {
            let nr = if r >= at_row { r + 1 } else { r };
            self.raw_cells.insert((nr, c), v);
        }
        let prev_styles = std::mem::take(&mut self.cell_styles);
        for ((r, c), st) in prev_styles {
            let nr = if r >= at_row { r + 1 } else { r };
            self.cell_styles.insert((nr, c), st);
        }
        self.status_msg = format!("Inserted row {at_row}");
    }

    pub fn delete_row(&mut self, at_row: u32) {
        let prev = std::mem::take(&mut self.raw_cells);
        for ((r, c), v) in prev {
            if r == at_row {
                continue;
            }
            let nr = if r > at_row { r - 1 } else { r };
            self.raw_cells.insert((nr, c), v);
        }
        let prev_styles = std::mem::take(&mut self.cell_styles);
        for ((r, c), st) in prev_styles {
            if r == at_row {
                continue;
            }
            let nr = if r > at_row { r - 1 } else { r };
            self.cell_styles.insert((nr, c), st);
        }
        self.status_msg = format!("Deleted row {at_row}");
    }

    pub fn toggle_risk_panel(&mut self) {
        if self.panel_kind == PanelKind::Risk {
            self.close_panel();
            return;
        }
        self.recalculate_and_audit();
        self.panel_kind = PanelKind::Risk;
        self.panel_title = format!("Workbook Risk Audit (score: {})", self.risk_report.risk_score);
        let mut lines = vec![format!(
            "Score: {} | Findings: {} | Cells scanned: {}",
            self.risk_report.risk_score,
            self.risk_report.findings.len(),
            self.raw_cells.len()
        )];
        if self.risk_report.findings.is_empty() {
            lines.push("No risk findings detected.".to_owned());
        } else {
            for (idx, f) in self.risk_report.findings.iter().take(12).enumerate() {
                lines.push(format!("  {}. [{:?}] {}: {}", idx + 1, f.severity, f.location, f.message));
            }
        }
        self.panel_lines = lines;
    }

    pub fn selection_stats(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> (usize, usize, f64) {
        let mut count = 0usize;
        let mut num_count = 0usize;
        let mut sum = 0.0f64;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if let Some(raw) = self.raw_cells.get(&(r, c)) {
                    if !raw.is_empty() {
                        count += 1;
                        let disp = self.display_of(r, c);
                        if let Ok(n) = disp.parse::<f64>() {
                            if n.is_finite() {
                                sum += n;
                                num_count += 1;
                            }
                        }
                    }
                }
            }
        }
        (count, num_count, sum)
    }

    pub fn record_recent(&mut self, path: &Path) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workbook")
            .to_owned();
        let subtitle = path
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .to_owned();
        let was_pinned = self
            .recent_files
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.pinned)
            .unwrap_or(false);
        self.recent_files.retain(|e| e.path != path);
        self.recent_files.insert(
            0,
            RecentEntry {
                name,
                path: path.to_path_buf(),
                subtitle,
                modified: "Recently".to_owned(),
                pinned: was_pinned,
            },
        );
        self.recent_files.truncate(12);
    }

    fn key(&self, r: u32, c: u32) -> CellKey {
        CellKey::new(self.sheet_idx, CellCoord::new(r, c).expect("valid coord"))
    }

    fn parse_literal(raw: &str) -> CellValue {
        if raw.is_empty() {
            CellValue::Empty
        } else if let Ok(n) = raw.trim().parse::<f64>() {
            CellValue::number(n)
        } else if raw.eq_ignore_ascii_case("TRUE") {
            CellValue::Bool(true)
        } else if raw.eq_ignore_ascii_case("FALSE") {
            CellValue::Bool(false)
        } else {
            CellValue::Text(raw.to_owned())
        }
    }

    fn apply_raw_no_history(&mut self, r: u32, c: u32, raw: &str) {
        let coord = CellCoord::new(r, c).expect("valid coord");
        let k = self.key(r, c);
        if raw.is_empty() {
            self.raw_cells.remove(&(r, c));
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, CellValue::Empty);
            }
            self.calc.set_value(k, CellValue::Empty);
        } else if raw.starts_with('=') {
            self.raw_cells.insert((r, c), raw.to_owned());
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, CellValue::Text(raw.to_owned()));
            }
            let _ = self.calc.set_formula(k, raw);
        } else {
            let val = Self::parse_literal(raw);
            self.raw_cells.insert((r, c), raw.to_owned());
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, val.clone());
            }
            self.calc.set_value(k, val);
        }
    }

    pub fn set_cell_raw(&mut self, r: u32, c: u32, raw: &str) {
        let coord = CellCoord::new(r, c).expect("valid coord");
        let val = if raw.is_empty() {
            CellValue::Empty
        } else if raw.starts_with('=') {
            CellValue::Text(raw.to_owned())
        } else {
            Self::parse_literal(raw)
        };
        let cmd = Command::SetCell {
            sheet: self.sheet_idx,
            coord,
            value: val,
        };
        let _ = self.history.commit(&mut self.workbook, cmd, "edit cell", "user");
        self.apply_raw_no_history(r, c, raw);
        self.recalculate_and_audit();
    }

    pub fn undo(&mut self) {
        match self.history.undo(&mut self.workbook) {
            Ok(Some(_)) => {
                self.sync_calc_from_workbook();
                self.status_msg = format!("Undo -> #{}", self.history.head().0);
            }
            Ok(None) => self.status_msg = "Nothing to undo".to_owned(),
            Err(e) => self.status_msg = format!("Undo err: {e}"),
        }
    }

    pub fn redo(&mut self) {
        match self.history.redo_latest(&mut self.workbook) {
            Ok(Some(_)) => {
                self.sync_calc_from_workbook();
                self.status_msg = format!("Redo -> #{}", self.history.head().0);
            }
            Ok(None) => self.status_msg = "Nothing to redo".to_owned(),
            Err(e) => self.status_msg = format!("Redo err: {e}"),
        }
    }

    fn sync_calc_from_workbook(&mut self) {
        let mut keys: std::collections::BTreeSet<(u32, u32)> =
            self.raw_cells.keys().copied().collect();
        if let Some(sheet) = self.workbook.sheet(self.sheet_idx) {
            for (coord, _) in sheet.iter_cells() {
                keys.insert((coord.row.get(), coord.col.get()));
            }
        }
        for (r, c) in keys {
            let coord = CellCoord::new(r, c).expect("valid coord");
            let v = self
                .workbook
                .sheet(self.sheet_idx)
                .map(|s| s.get(coord))
                .unwrap_or(CellValue::Empty);
            let raw = match v {
                CellValue::Empty => String::new(),
                CellValue::Text(s) => s,
                CellValue::Number(n) => format_num(n),
                CellValue::Bool(true) => "TRUE".to_owned(),
                CellValue::Bool(false) => "FALSE".to_owned(),
                CellValue::Error(e) => e.as_str().to_owned(),
                _ => String::new(),
            };
            self.apply_raw_no_history(r, c, &raw);
        }
        self.recalculate_and_audit();
    }

    pub fn recalculate_and_audit(&mut self) {
        self.calc.recalculate_with_handler(&self.handler);
        let mut audit_cells = Vec::with_capacity(self.raw_cells.len());
        for (&(r, c), raw) in &self.raw_cells {
            let ref_s = format!(
                "{}{}",
                col_index_to_label(c).unwrap_or_default(),
                r
            );
            audit_cells.push((ref_s, raw.clone()));
        }
        let sh = RiskSheetInput {
            name: self.sheet_name.clone(),
            hidden: false,
            cells: audit_cells,
        };
        self.risk_report = audit_workbook_risk(&[sh]);
    }

    pub fn recalculate_volatile(&mut self) {
        let _ = self.calc.recalculate_volatile();
        self.recalculate_and_audit();
        self.status_msg = "Recalculated".to_owned();
    }

    pub fn toggle_heatmap_panel(&mut self) {
        if self.panel_kind == PanelKind::Heatmap {
            self.close_panel();
            return;
        }
        let mut entries = self.calc.recalc_heatmap(12);
        self.panel_kind = PanelKind::Heatmap;
        self.panel_title = "Recalc Heatmap (Top Hotspots)".to_owned();
        if entries.is_empty() {
            self.panel_lines = vec![
                "No formula hotspots recorded yet.".to_owned(),
                format!("Tracked cells: {}", self.raw_cells.len()),
            ];
            return;
        }
        entries.sort_by(|a, b| {
            b.duration_us
                .cmp(&a.duration_us)
                .then_with(|| b.dependent_count.cmp(&a.dependent_count))
                .then_with(|| b.depth.cmp(&a.depth))
        });
        let mut lines = Vec::with_capacity(entries.len() + 1);
        lines.push(format!("Top {} evaluated cells (us | deps | depth | volatile):", entries.len()));
        for m in entries {
            let vflag = if m.is_volatile { " [VOLATILE]" } else { "" };
            lines.push(format!(
                "  {:<8} {:>6} us  |  deps: {:>2}  |  depth: {:>2}  |  evals: {:>2}{vflag}",
                m.cell_ref, m.duration_us, m.dependent_count, m.depth, m.eval_count
            ));
        }
        self.panel_lines = lines;
        self.status_msg = format!("Heatmap: {} cells", self.panel_lines.len().saturating_sub(1));
    }

    pub fn first_empty_col_right_of(&self, min_col: u32) -> u32 {
        let max_used_col = self
            .raw_cells
            .keys()
            .filter(|&&(r, _)| r >= 1)
            .map(|&(_, c)| c)
            .max()
            .unwrap_or(0);
        max_used_col.max(min_col).saturating_add(1)
    }

    pub fn copy_range(&mut self, r0: u32, c0: u32, r1: u32, c1: u32) -> (usize, usize) {
        let mut lines = Vec::with_capacity((r1 - r0 + 1) as usize);
        let mut raw_mat = Vec::with_capacity((r1 - r0 + 1) as usize);
        let mut val_mat = Vec::with_capacity((r1 - r0 + 1) as usize);
        let mut sty_mat = Vec::with_capacity((r1 - r0 + 1) as usize);
        for r in r0..=r1 {
            let mut cols = Vec::with_capacity((c1 - c0 + 1) as usize);
            let mut vr = Vec::with_capacity((c1 - c0 + 1) as usize);
            let mut sr = Vec::with_capacity((c1 - c0 + 1) as usize);
            for c in c0..=c1 {
                cols.push(self.raw_of(r, c).to_owned());
                vr.push(self.display_of(r, c));
                sr.push(self.style_of(r, c));
            }
            lines.push(cols.join("\t"));
            raw_mat.push(cols);
            val_mat.push(vr);
            sty_mat.push(sr);
        }
        self.clip_raw = raw_mat;
        self.clip_val = val_mat;
        self.clip_style = sty_mat;
        self.clip_origin = (r0, c0);
        self.clip_is_cut = false;
        self.clipboard = lines.join("\n");
        ((r1 - r0 + 1) as usize, (c1 - c0 + 1) as usize)
    }

    pub fn cut_range(&mut self, r0: u32, c0: u32, r1: u32, c1: u32) -> (usize, usize) {
        let dims = self.copy_range(r0, c0, r1, c1);
        self.clip_is_cut = true;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if !self.raw_of(r, c).is_empty() {
                    self.set_cell_raw(r, c, "");
                }
            }
        }
        dims
    }

    pub fn paste_range(&mut self, start_r: u32, start_c: u32) -> (usize, usize) {
        self.paste_range_mode(start_r, start_c, PasteMode::All)
    }

    pub fn paste_range_mode(&mut self, start_r: u32, start_c: u32, mode: PasteMode) -> (usize, usize) {
        if self.clip_raw.is_empty() && !self.clipboard.is_empty() {
            let clip = self.clipboard.clone();
            let rows: Vec<&str> = clip.split('\n').collect();
            let mut max_cols = 0usize;
            for (dr, line) in rows.iter().enumerate() {
                let cols: Vec<&str> = line.split('\t').collect();
                max_cols = max_cols.max(cols.len());
                for (dc, val) in cols.iter().enumerate() {
                    if mode != PasteMode::Formatting {
                        self.set_cell_raw(start_r + dr as u32, start_c + dc as u32, val);
                    }
                }
            }
            return (rows.len(), max_cols);
        }
        let rows = self.clip_raw.len();
        let drow = start_r as i64 - self.clip_origin.0 as i64;
        let dcol = start_c as i64 - self.clip_origin.1 as i64;
        let should_shift = !self.clip_is_cut && (drow != 0 || dcol != 0);
        let mut max_cols = 0usize;
        for dr in 0..rows {
            let cols = self.clip_raw[dr].len();
            max_cols = max_cols.max(cols);
            for dc in 0..cols {
                let tr = start_r + dr as u32;
                let tc = start_c + dc as u32;
                match mode {
                    PasteMode::All => {
                        let raw = self.clip_raw[dr][dc].clone();
                        let val = if should_shift && raw.starts_with('=') {
                            shift_formula_refs(&raw, drow, dcol)
                        } else {
                            raw
                        };
                        self.set_cell_raw(tr, tc, &val);
                        self.set_style(tr, tc, self.clip_style[dr][dc]);
                    }
                    PasteMode::Values => {
                        let val = self.clip_val[dr][dc].clone();
                        self.set_cell_raw(tr, tc, &val);
                    }
                    PasteMode::Formulas => {
                        let raw = self.clip_raw[dr][dc].clone();
                        let val = if should_shift && raw.starts_with('=') {
                            shift_formula_refs(&raw, drow, dcol)
                        } else {
                            raw
                        };
                        self.set_cell_raw(tr, tc, &val);
                    }
                    PasteMode::Formatting => {
                        self.set_style(tr, tc, self.clip_style[dr][dc]);
                    }
                }
            }
        }
        (rows, max_cols)
    }

    pub fn unique_values_in_col(&self, col: u32) -> Vec<String> {
        let max_r = self.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
        let mut set = std::collections::BTreeSet::new();
        for r in 2..=max_r {
            let v = self.display_of(r, col);
            if !v.is_empty() {
                set.insert(v);
            }
        }
        set.into_iter().collect()
    }

    pub fn is_row_hidden_by_filter(&self, row: u32) -> bool {
        if row <= 1 || self.column_filters.is_empty() {
            return false;
        }
        for (&col, allowed) in &self.column_filters {
            let v = self.display_of(row, col);
            if !allowed.contains(&v) {
                return true;
            }
        }
        false
    }

    pub fn set_column_filter(&mut self, col: u32, allowed: Option<std::collections::BTreeSet<String>>) {
        match allowed {
            Some(set) => {
                self.column_filters.insert(col, set);
            }
            None => {
                self.column_filters.remove(&col);
            }
        }
    }

    pub fn sort_range(
        &mut self,
        r0: u32,
        c0: u32,
        r1: u32,
        c1: u32,
        key_col: u32,
        ascending: bool,
    ) -> usize {
        // When only a single cell is selected, sort the contiguous data block starting at row 2 (keep header row 1).
        let (sr0, sc0, sr1, sc1) = if r0 == r1 && c0 == c1 {
            let max_r = self.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
            let max_c = self.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
            if max_r <= 1 {
                self.status_msg = "Nothing to sort".to_owned();
                return 0;
            }
            (2, 1, max_r, max_c)
        } else {
            (r0, c0, r1, c1)
        };
        let kcol = key_col.clamp(sc0, sc1);
        let mut rows: Vec<(String, Vec<String>)> = Vec::with_capacity((sr1 - sr0 + 1) as usize);
        for r in sr0..=sr1 {
            let key = self.display_of(r, kcol);
            let vals: Vec<String> = (sc0..=sc1).map(|c| self.raw_of(r, c).to_owned()).collect();
            rows.push((key, vals));
        }
        rows.sort_by(|a, b| {
            let cmp = match (a.0.trim().parse::<f64>(), b.0.trim().parse::<f64>()) {
                (Ok(na), Ok(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                _ => a.0.to_lowercase().cmp(&b.0.to_lowercase()),
            };
            if ascending { cmp } else { cmp.reverse() }
        });
        for (i, (_, vals)) in rows.iter().enumerate() {
            let rr = sr0 + i as u32;
            for (j, val) in vals.iter().enumerate() {
                self.set_cell_raw(rr, sc0 + j as u32, val);
            }
        }
        let n = rows.len();
        self.status_msg = format!(
            "Sorted {n} rows {} by col {}",
            if ascending { "A-Z" } else { "Z-A" },
            col_index_to_label(kcol).unwrap_or_default()
        );
        n
    }

    pub fn dedupe_range(&mut self, r0: u32, c0: u32, r1: u32, c1: u32) -> usize {
        let (sr0, sc0, sr1, sc1) = if r0 == r1 && c0 == c1 {
            let max_r = self.raw_cells.keys().map(|&(r, _)| r).max().unwrap_or(1);
            let max_c = self.raw_cells.keys().map(|&(_, c)| c).max().unwrap_or(1);
            if max_r <= 1 {
                self.status_msg = "No rows to dedupe".to_owned();
                return 0;
            }
            (2, 1, max_r, max_c)
        } else {
            (r0, c0, r1, c1)
        };
        let mut seen = std::collections::BTreeSet::new();
        let mut kept: Vec<Vec<String>> = Vec::new();
        let mut removed = 0usize;
        for r in sr0..=sr1 {
            let vals: Vec<String> = (sc0..=sc1).map(|c| self.raw_of(r, c).to_owned()).collect();
            let key = vals.join("\u{0}");
            if vals.iter().all(|v| v.is_empty()) || seen.insert(key) {
                kept.push(vals);
            } else {
                removed += 1;
            }
        }
        if removed > 0 {
            for r in sr0..=sr1 {
                for c in sc0..=sc1 {
                    self.set_cell_raw(r, c, "");
                }
            }
            for (i, vals) in kept.iter().enumerate() {
                let rr = sr0 + i as u32;
                for (j, val) in vals.iter().enumerate() {
                    if !val.is_empty() {
                        self.set_cell_raw(rr, sc0 + j as u32, val);
                    }
                }
            }
        }
        self.status_msg = format!("Removed {removed} duplicate row(s)");
        removed
    }

    pub fn raw_of(&self, r: u32, c: u32) -> &str {
        self.raw_cells.get(&(r, c)).map(String::as_str).unwrap_or("")
    }

    pub fn display_of(&self, r: u32, c: u32) -> String {
        let Some(raw) = self.raw_cells.get(&(r, c)) else {
            return String::new();
        };
        if !raw.starts_with('=') {
            return raw.clone();
        }
        let v = self.calc.get_value(self.key(r, c));
        format_cell_value(&v)
    }

    pub fn close_panel(&mut self) {
        self.panel_kind = PanelKind::None;
        self.panel_title.clear();
        self.panel_lines.clear();
    }

    pub fn toggle_xray(&mut self, r: u32, c: u32) {
        if self.panel_kind == PanelKind::XRay {
            self.close_panel();
            return;
        }
        let raw = self.raw_of(r, c).to_owned();
        let addr = format!("{}{}", col_index_to_label(c).unwrap_or_default(), r);
        self.panel_kind = PanelKind::XRay;
        self.panel_title = format!("X-Ray Trace: {addr}");
        if raw.is_empty() {
            self.panel_lines = vec!["Cell is empty.".to_owned()];
            return;
        }
        let cells_snap: BTreeMap<String, String> = self
            .raw_cells
            .iter()
            .map(|(&(rr, cc), v)| {
                let k = format!("{}{}", col_index_to_label(cc).unwrap_or_default(), rr);
                let disp = if v.starts_with('=') {
                    format_cell_value(&self.calc.get_value(self.key(rr, cc)))
                } else {
                    v.clone()
                };
                (k, disp)
            })
            .collect();
        let trace = xray_trace_formula(
            &raw,
            |rf| cells_snap.get(&rf.to_ascii_uppercase()).cloned(),
            |expr| format_cell_value(&eval_with_core_functions(expr)),
        );
        let mut lines = vec![
            format!("Formula: {}", trace.formula),
            format!("Result : {}", trace.final_value),
            format!("Steps  : {}", trace.steps.len()),
        ];
        if let Some(origin) = trace.error_origin {
            lines.push(format!("ERROR @ {}: {}", origin.expression, origin.value));
        }
        for (idx, step) in trace.steps.iter().take(6).enumerate() {
            lines.push(format!("  {}. {} => {}", idx + 1, step.expression, step.value));
        }
        self.panel_lines = lines;
    }

    pub fn toggle_pr_diff(&mut self) {
        if self.panel_kind == PanelKind::PrDiff {
            self.close_panel();
            return;
        }
        let branches = self.bridge.list_branches();
        if branches.is_empty() {
            self.bridge.set_mode(PermissionMode::ReadWrite);
            let _ = self.bridge.create_branch("agent-preview");
            let _ = self.bridge.branch_set_cell("agent-preview", "B4", "=SUM(10,20,30,40)");
        }
        let active_br = self
            .bridge
            .list_branches()
            .into_iter()
            .next()
            .unwrap_or_default();
        self.active_branch = Some(active_br.clone());
        self.panel_kind = PanelKind::PrDiff;
        self.panel_title = format!("Agent PR Diff [{active_br}]");
        match self.bridge.diff_branch(&active_br) {
            Ok(diff) => {
                let mut lines = vec![
                    format!(
                        "Changes: {} | Conflicts: {} | New errors: {}",
                        diff.changes.len(),
                        diff.conflicts.len(),
                        diff.new_errors.len()
                    ),
                ];
                for ch in diff.changes.iter().take(6) {
                    let before = ch.before.as_deref().unwrap_or("<empty>");
                    let after = ch.after.as_deref().unwrap_or("<cleared>");
                    lines.push(format!("  {}: {} -> {}", ch.cell_ref, before, after));
                }
                if !diff.conflicts.is_empty() {
                    lines.push(format!("Conflicts: {}", diff.conflicts.join(", ")));
                }
                lines.push("Shortcuts: [A] Accept  [R] Reject  [Esc] Close".to_owned());
                self.panel_lines = lines;
            }
            Err(e) => {
                self.panel_lines = vec![format!("PR diff error: {}", e.as_str())];
            }
        }
    }

    pub fn accept_active_branch(&mut self) {
        let Some(br) = self.active_branch.clone() else {
            self.status_msg = "No active branch".to_owned();
            return;
        };
        let preview_changes = self
            .bridge
            .diff_branch(&br)
            .map(|d| d.changes)
            .unwrap_or_default();
        match self.bridge.accept_branch(&br) {
            Ok(_) => {
                for ch in preview_changes {
                    if let Ok(a1) = engine_core::parse_a1_ref(&ch.cell_ref) {
                        let raw = ch.after.unwrap_or_default();
                        self.set_cell_raw(a1.coord.row.get(), a1.coord.col.get(), &raw);
                    }
                }
                self.active_branch = None;
                self.close_panel();
                self.status_msg = format!("Accepted branch '{br}'");
            }
            Err(e) => {
                self.status_msg = format!("Accept failed: {}", e.as_str());
            }
        }
    }

    pub fn reject_active_branch(&mut self) {
        let Some(br) = self.active_branch.clone() else {
            self.status_msg = "No active branch".to_owned();
            return;
        };
        match self.bridge.reject_branch(&br) {
            Ok(()) => {
                self.active_branch = None;
                self.close_panel();
                self.status_msg = format!("Rejected branch '{br}'");
            }
            Err(e) => {
                self.status_msg = format!("Reject failed: {}", e.as_str());
            }
        }
    }

    pub fn open_file(&mut self, path: &Path) -> Result<(), String> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let pkg = match ext.as_str() {
            "cgrid" => {
                let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
                import_cgrid(&text).map_err(|e| format!("{e:?}"))?
            }
            "xlsx" | "xltx" => {
                let bytes = fs::read(path).map_err(|e| e.to_string())?;
                read_package(&bytes, &ZipLimits::default()).map_err(|e| format!("{e:?}"))?
            }
            other => return Err(format!("unsupported extension: .{other}")),
        };
        self.load_package(pkg);
        self.active_file = Some(path.to_path_buf());
        self.record_recent(path);
        self.status_msg = format!(
            "Opened {} ({} cells, risk {})",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
            self.raw_cells.len(),
            self.risk_report.risk_score
        );
        Ok(())
    }

    fn load_package(&mut self, pkg: WorkbookPackage) {
        self.workbook = Workbook::new(pkg.date_system);
        self.calc = CalcEngine::new(CalcConfig::default());
        self.history = CommandHistory::new();
        self.raw_cells.clear();
        self.comments.clear();
        self.cond_rules.clear();
        self.sheet_charts.clear();
        self.col_widths_px.clear();
        self.freeze_rows = 0;
        self.freeze_cols = 0;
        self.auto_filter_ref = None;
        let name = pkg
            .sheets
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Sheet1".to_owned());
        self.sheet_name = name.clone();
        self.sheet_names = vec![name.clone()];
        self.sheet_idx = self.workbook.add_sheet(&name).expect("add sheet");
        let _ = self.calc.add_sheet(&name);

        if let Some(sh) = pkg.sheets.first() {
            for (&coord, entry) in &sh.cells {
                let raw = if let Some(f) = &entry.formula {
                    if f.starts_with('=') { f.clone() } else { format!("={f}") }
                } else {
                    format_cell_value(&entry.value)
                };
                self.apply_raw_no_history(coord.row.get(), coord.col.get(), &raw);
            }
            for cm in &sh.comments {
                if let Ok(a1) = engine_core::parse_a1_ref(&cm.cell) {
                    self.comments.insert((a1.coord.row.get(), a1.coord.col.get()), cm.text.clone());
                }
            }
            for rule in &sh.cond_rules {
                let bounds = parse_range_bounds(&rule.sqref).unwrap_or((1, 1, 1, 1));
                let op = match rule.operator.as_str() {
                    "lessThan" => CondOp::LessThan,
                    "equal" => CondOp::Equal,
                    "containsText" => CondOp::Contains,
                    _ => CondOp::GreaterThan,
                };
                let preset = match rule.preset.as_str() {
                    "yellow" => CondPreset::YellowFill,
                    "red" => CondPreset::RedFill,
                    "accent_bold" => CondPreset::AccentBold,
                    "data_bar_blue" => CondPreset::DataBarBlue,
                    "data_bar_green" => CondPreset::DataBarGreen,
                    "icon_set_arrows" => CondPreset::IconSetArrows,
                    _ => CondPreset::GreenFill,
                };
                self.cond_rules.push(CondFormatRule {
                    r0: bounds.0,
                    c0: bounds.1,
                    r1: bounds.2,
                    c1: bounds.3,
                    op,
                    threshold: rule.value.clone(),
                    preset,
                });
            }
            for ch in &sh.charts {
                let id = self.next_chart_id;
                self.next_chart_id += 1;
                let mut sc = crate::sheet_chart::SheetChart::new(
                    id,
                    ch.title.clone(),
                    ch.chart_type,
                    (
                        ch.range.start_row.get(),
                        ch.range.start_col.get(),
                        ch.range.end_row.get(),
                        ch.range.end_col.get(),
                    ),
                );
                sc.pos = egui::Pos2::new(ch.pos_x, ch.pos_y);
                sc.size = egui::Vec2::new(ch.width, ch.height);
                self.sheet_charts.push(sc);
            }
            for (&col, &w_chars) in &sh.col_widths {
                let px = (w_chars * 7.0 + 5.0).round().clamp(36.0, 480.0) as u32;
                self.col_widths_px.insert(col, px);
            }
            self.freeze_rows = sh.freeze_rows;
            self.freeze_cols = sh.freeze_cols;
            self.auto_filter_ref = sh.auto_filter.clone();
        }
        self.recalculate_and_audit();
    }

    pub fn save_file(&mut self, path: &Path) -> Result<(), String> {
        let mut sh = SheetModel::new(&self.sheet_name);
        for (&(r, c), raw) in &self.raw_cells {
            let coord = CellCoord::new(r, c).expect("valid coord");
            if raw.starts_with('=') {
                let val = self.calc.get_value(self.key(r, c));
                sh.set_cell(coord, val, Some(raw.clone()));
            } else {
                sh.set_cell(coord, Self::parse_literal(raw), None);
            }
        }
        for (&(r, c), text) in &self.comments {
            let cell = format!("{}{r}", col_index_to_label(c).unwrap_or_default());
            sh.comments.push(SheetComment {
                cell,
                author: "ClearGrid".to_owned(),
                text: text.clone(),
            });
        }
        for rule in &self.cond_rules {
            let sqref = format!(
                "{}{}:{}{}",
                col_index_to_label(rule.c0).unwrap_or_default(),
                rule.r0,
                col_index_to_label(rule.c1).unwrap_or_default(),
                rule.r1
            );
            let operator = match rule.op {
                CondOp::GreaterThan => "greaterThan",
                CondOp::LessThan => "lessThan",
                CondOp::Equal => "equal",
                CondOp::Contains => "containsText",
            }
            .to_owned();
            let preset = match rule.preset {
                CondPreset::GreenFill => "green",
                CondPreset::YellowFill => "yellow",
                CondPreset::RedFill => "red",
                CondPreset::AccentBold => "accent_bold",
                CondPreset::DataBarBlue => "data_bar_blue",
                CondPreset::DataBarGreen => "data_bar_green",
                CondPreset::IconSetArrows => "icon_set_arrows",
            }
            .to_owned();
            sh.cond_rules.push(SheetCondRule {
                sqref,
                operator,
                value: rule.threshold.clone(),
                preset,
            });
        }
        for ch in &self.sheet_charts {
            let sr = Row1::new(ch.bounds.0).unwrap_or(Row1::MIN);
            let sc = Col1::new(ch.bounds.1).unwrap_or(Col1::MIN);
            let er = Row1::new(ch.bounds.2).unwrap_or(sr);
            let ec = Col1::new(ch.bounds.3).unwrap_or(sc);
            sh.charts.push(SheetChartSpec {
                title: ch.title.clone(),
                chart_type: ch.chart_type,
                range: CellRange1::new(sr, sc, er, ec),
                pos_x: ch.pos.x,
                pos_y: ch.pos.y,
                width: ch.size.x,
                height: ch.size.y,
            });
        }
        for (&col, &px) in &self.col_widths_px {
            sh.col_widths.insert(col, ((px as f64 - 5.0) / 7.0).max(4.0));
        }
        sh.freeze_rows = self.freeze_rows;
        sh.freeze_cols = self.freeze_cols;
        sh.auto_filter = self.auto_filter_ref.clone();

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, self.workbook.date_system);
        pkg.sheets.push(sh);

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("cgrid")
            .to_ascii_lowercase();
        let bytes = match ext.as_str() {
            "xlsx" | "xltx" => write_package(&pkg).map_err(|e| format!("{e:?}"))?,
            _ => export_cgrid(&pkg).into_bytes(),
        };
        fs::write(path, bytes).map_err(|e| e.to_string())?;
        self.active_file = Some(path.to_path_buf());
        self.record_recent(path);
        self.status_msg = format!(
            "Saved {}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
        );
        Ok(())
    }

    pub fn numeric_series_in_bounds(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> (Vec<String>, Vec<f64>) {
        let mut labels = Vec::new();
        let mut values = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                if let Ok(v) = self.display_of(r, c).trim().parse::<f64>() {
                    let lbl = col_index_to_label(c).unwrap_or_default();
                    labels.push(format!("{lbl}{r}"));
                    values.push(v);
                }
            }
        }
        if values.is_empty() {
            // Fallback to demo numeric cells on sheet so charts always preview live data
            for (&(r, c), _) in &self.raw_cells {
                if let Ok(v) = self.display_of(r, c).trim().parse::<f64>() {
                    let lbl = col_index_to_label(c).unwrap_or_default();
                    labels.push(format!("{lbl}{r}"));
                    values.push(v);
                }
                if values.len() >= 8 {
                    break;
                }
            }
        }
        (labels, values)
    }

    pub fn import_csv_file(&mut self, path: &Path) -> Result<usize, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("Read CSV failed: {e}"))?;
        let delim = legacy_formats::csv::detect_delimiter(&text);
        let rows = legacy_formats::csv::parse_csv(&text, delim);
        let count = rows.len();
        self.raw_cells.clear();
        for (ri, row) in rows.into_iter().enumerate() {
            for (ci, cell) in row.into_iter().enumerate() {
                let r = (ri + 1) as u32;
                let c = (ci + 1) as u32;
                if r <= 1_048_576 && c <= 16_384 && !cell.is_empty() {
                    self.apply_raw_no_history(r, c, &cell);
                }
            }
        }
        self.recalculate_and_audit();
        self.record_recent(path);
        self.active_file = Some(path.to_path_buf());
        self.status_msg = format!("Imported {count} CSV rows (delim '{delim}')");
        Ok(count)
    }

    pub fn text_to_columns(&mut self, r0: u32, col: u32, r1: u32, delim: char) -> usize {
        let mut split_rows = 0usize;
        for r in r0..=r1 {
            let raw = self.raw_of(r, col).to_owned();
            if raw.is_empty() || raw.starts_with('=') {
                continue;
            }
            let parts: Vec<&str> = raw.split(delim).map(str::trim).collect();
            if parts.len() > 1 {
                for (i, part) in parts.into_iter().enumerate() {
                    self.set_cell_raw(r, col + i as u32, part);
                }
                split_rows += 1;
            }
        }
        self.status_msg = format!("Text to Columns: split {split_rows} row(s)");
        split_rows
    }

    pub fn insert_subtotal(&mut self, r0: u32, c0: u32, r1: u32, c1: u32) {
        let target_r = r1 + 1;
        self.insert_row(target_r);
        self.set_cell_raw(target_r, c0, "Subtotal");
        for c in c0..=c1 {
            let has_num = (r0..=r1).any(|r| self.display_of(r, c).trim().parse::<f64>().is_ok());
            if has_num || (c == c1 && c != c0) {
                let col_l = col_index_to_label(c).unwrap_or_else(|_| "A".to_owned());
                let f = format!("=SUM({col_l}{r0}:{col_l}{r1})");
                self.set_cell_raw(target_r, c, &f);
            }
            let mut st = self.style_of(target_r, c);
            st.bold = true;
            st.border = BorderPreset::Bottom;
            self.set_style(target_r, c, st);
        }
        self.status_msg = format!("Inserted subtotal row {target_r}");
    }

    pub fn toggle_group_rows(&mut self, r0: u32, r1: u32) {
        let range = (r0.min(r1), r0.max(r1));
        if let Some(pos) = self.grouped_rows.iter().position(|&g| g == range) {
            self.grouped_rows.remove(pos);
            self.status_msg = format!("Ungrouped rows {}–{}", range.0, range.1);
        } else {
            self.grouped_rows.push(range);
            self.status_msg = format!("Grouped rows {}–{}", range.0, range.1);
        }
    }

    pub fn compute_trace_precedents(&mut self, r: u32, c: u32) {
        self.trace_origin = Some((r, c));
        self.trace_precedents.clear();
        self.trace_dependents.clear();
        let raw = self.raw_of(r, c).to_owned();
        if raw.starts_with('=') {
            self.trace_precedents = extract_cell_refs(&raw);
            self.status_msg = format!("Precedents: {} ref(s)", self.trace_precedents.len());
        } else {
            self.status_msg = "Active cell has no formula precedents".to_owned();
        }
    }

    pub fn compute_trace_dependents(&mut self, r: u32, c: u32) {
        self.trace_origin = Some((r, c));
        self.trace_precedents.clear();
        self.trace_dependents.clear();
        for (&(dr, dc), raw) in &self.raw_cells {
            if raw.starts_with('=') && extract_cell_refs(raw).contains(&(r, c)) {
                self.trace_dependents.push((dr, dc));
            }
        }
        self.status_msg = format!("Dependents: {} cell(s)", self.trace_dependents.len());
    }

    pub fn clear_traces(&mut self) {
        self.trace_origin = None;
        self.trace_precedents.clear();
        self.trace_dependents.clear();
        self.status_msg = "Cleared trace arrows".to_owned();
    }

    pub fn run_goal_seek(
        &mut self,
        target_rc: (u32, u32),
        goal: f64,
        changing_rc: (u32, u32),
    ) -> Result<f64, String> {
        let formula = self.raw_of(target_rc.0, target_rc.1).to_owned();
        if !formula.starts_with('=') {
            return Err("Target cell must contain a formula".to_owned());
        }
        let change_label = format!(
            "{}{}",
            col_index_to_label(changing_rc.1).unwrap_or_default(),
            changing_rc.0
        );
        let init_x = self
            .display_of(changing_rc.0, changing_rc.1)
            .trim()
            .parse::<f64>()
            .unwrap_or(1.0);
        let base_cells = self.raw_cells.clone();
        let sol = analytics_solver::goal_seek(
            |x| {
                let mut expr = formula.clone();
                let upper = expr.to_ascii_uppercase();
                let target_u = change_label.to_ascii_uppercase();
                if let Some(pos) = upper.find(&target_u) {
                    let mut out = String::with_capacity(expr.len() + 12);
                    out.push_str(&expr[..pos]);
                    out.push_str(&format!("{x}"));
                    out.push_str(&expr[pos + target_u.len()..]);
                    expr = out;
                }
                for (&(rr, cc), raw) in &base_cells {
                    if (rr, cc) == changing_rc {
                        continue;
                    }
                    if let Ok(v) = raw.trim().parse::<f64>() {
                        if let Ok(lbl) = col_index_to_label(cc) {
                            let ref_s = format!("{lbl}{rr}");
                            if expr.contains(&ref_s) {
                                expr = expr.replace(&ref_s, &format!("{v}"));
                            }
                        }
                    }
                }
                match eval_with_core_functions(&expr) {
                    CellValue::Number(n) => n,
                    _ => f64::NAN,
                }
            },
            goal,
            init_x,
            1e-6,
            100,
        )
        .map_err(|e| format!("Goal Seek failed: {}", e.as_str()))?;
        self.set_cell_raw(changing_rc.0, changing_rc.1, &format!("{sol:.6}"));
        self.status_msg = format!("Goal Seek converged: {change_label} = {sol:.4}");
        Ok(sol)
    }
}

pub fn parse_a1_ref(token: &str) -> Option<(u32, u32)> {
    let cleaned = token.trim().trim_start_matches('$').replace('$', "");
    let split = cleaned.find(|c: char| c.is_ascii_digit())?;
    let (col_s, row_s) = cleaned.split_at(split);
    if col_s.is_empty() || !col_s.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let row = row_s.parse::<u32>().ok()?;
    let mut col = 0u32;
    for b in col_s.bytes() {
        col = col.checked_mul(26)?.checked_add(u32::from(b.to_ascii_uppercase() - b'A' + 1))?;
    }
    if row >= 1 && col >= 1 {
        Some((row, col))
    } else {
        None
    }
}

pub fn extract_cell_refs(formula: &str) -> Vec<(u32, u32)> {
    let mut refs = Vec::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'$' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$') {
                i += 1;
            }
            let tok = &formula[start..i];
            if i < bytes.len() && bytes[i] == b'(' {
                continue;
            }
            if let Some(rc) = parse_a1_ref(tok) {
                if !refs.contains(&rc) {
                    refs.push(rc);
                }
            }
        } else {
            i += 1;
        }
    }
    refs
}

fn add_thousands_sep(s: &str) -> String {
    let (prefix, rest) = if let Some(stripped) = s.strip_prefix('$') {
        ("$", stripped)
    } else {
        ("", s)
    };
    let (neg, body) = if let Some(stripped) = rest.strip_prefix('-') {
        ("-", stripped)
    } else {
        ("", rest)
    };
    let (int_part, frac_part) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    let mut out = String::with_capacity(s.len() + 4);
    let chars: Vec<char> = int_part.chars().collect();
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*ch);
    }
    match frac_part {
        Some(f) => format!("{prefix}{neg}{out}.{f}"),
        None => format!("{prefix}{neg}{out}"),
    }
}

pub fn cond_bar_fraction(val: f64, min_v: f64, max_v: f64) -> f32 {
    if !val.is_finite() || !min_v.is_finite() || !max_v.is_finite() {
        return 0.0;
    }
    let lo = min_v.min(0.0);
    let span = max_v - lo;
    if span <= 1e-12 {
        return if val > 0.0 { 1.0 } else { 0.0 };
    }
    ((val - lo) / span).clamp(0.0, 1.0) as f32
}

pub fn cond_icon_tier(val: f64, min_v: f64, max_v: f64) -> i8 {
    let span = max_v - min_v;
    if span <= 1e-12 {
        return 0;
    }
    let norm = (val - min_v) / span;
    if norm >= 0.66 {
        1
    } else if norm >= 0.33 {
        0
    } else {
        -1
    }
}

fn format_num(n: f64) -> String {
    let v = if n == 0.0 { 0.0 } else { n };
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn format_cell_value(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => format_num(*n),
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Empty => String::new(),
        CellValue::Array { .. } => "#SPILL!".to_owned(),
        CellValue::Image(img) => img.alt_text.clone(),
    }
}

fn parse_range_bounds(sqref: &str) -> Option<(u32, u32, u32, u32)> {
    let first = sqref.split_whitespace().next()?;
    let (a, b) = first.split_once(':').unwrap_or((first, first));
    let ra = engine_core::parse_a1_ref(a).ok()?;
    let rb = engine_core::parse_a1_ref(b).ok()?;
    Some((
        ra.coord.row.get().min(rb.coord.row.get()),
        ra.coord.col.get().min(rb.coord.col.get()),
        ra.coord.row.get().max(rb.coord.row.get()),
        ra.coord.col.get().max(rb.coord.col.get()),
    ))
}

/// Shift relative A1 cell references in a formula by `(drow, dcol)` while preserving
/// `$` absolute anchors, string literals, function names, and sheet prefixes.
/// Out-of-bounds relative references (< row 1 or < col 1) become `#REF!`, matching Excel.
pub fn shift_formula_refs(formula: &str, drow: i64, dcol: i64) -> String {
    let bytes = formula.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 8);
    let mut i = 0usize;
    let mut in_str = false;

    while i < len {
        let ch = bytes[i];
        if ch == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            let s = &formula[i..];
            let c = s.chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
            continue;
        }

        // Only consider starting a cell ref when preceded by a non-identifier char (or '!').
        let prev_ok = i == 0 || !{
            let p = bytes[i - 1];
            p.is_ascii_alphanumeric() || p == b'_' || p == b'.'
        };
        if prev_ok && (ch == b'$' || ch.is_ascii_alphabetic()) {
            let start = i;
            let mut j = i;
            let abs_col = if j < len && bytes[j] == b'$' {
                j += 1;
                true
            } else {
                false
            };
            let col_start = j;
            while j < len && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            let col_len = j - col_start;
            let abs_row = if j < len && bytes[j] == b'$' {
                j += 1;
                true
            } else {
                false
            };
            let row_start = j;
            while j < len && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let row_len = j - row_start;
            let next_ok = j == len || !{
                let n = bytes[j];
                n.is_ascii_alphanumeric() || n == b'_' || n == b'(' || n == b'!' || n == b'.'
            };
            if col_len > 0 && col_len <= 3 && row_len > 0 && next_ok {
                let col_str = &formula[col_start..col_start + col_len];
                let row_str = &formula[row_start..row_start + row_len];
                if let (Ok(col_u), Ok(row_u)) = (
                    engine_core::col_label_to_index(col_str),
                    row_str.parse::<u32>(),
                ) {
                    if col_u >= 1 && col_u <= 16_384 && row_u >= 1 && row_u <= 1_048_576 {
                        let new_col = if abs_col {
                            col_u as i64
                        } else {
                            col_u as i64 + dcol
                        };
                        let new_row = if abs_row {
                            row_u as i64
                        } else {
                            row_u as i64 + drow
                        };
                        if new_col < 1 || new_col > 16_384 || new_row < 1 || new_row > 1_048_576 {
                            out.push_str("#REF!");
                        } else if let Ok(new_col_lbl) =
                            engine_core::col_index_to_label(new_col as u32)
                        {
                            if abs_col {
                                out.push('$');
                            }
                            out.push_str(&new_col_lbl);
                            if abs_row {
                                out.push('$');
                            }
                            out.push_str(&new_row.to_string());
                        } else {
                            out.push_str(&formula[start..j]);
                        }
                        i = j;
                        continue;
                    }
                }
            }
        }

        let s = &formula[i..];
        let c = s.chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}
