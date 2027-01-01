#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CellDto {
    pub row: u32,
    pub col: u32,
    pub addr: String,
    pub raw: String,
    pub display: String,
    pub kind: String,
    pub is_formula: bool,
    pub is_error: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub font_family: String,
    pub font_size: u16,
    pub fg_color: String,
    pub bg_color: String,
    pub h_align: String,
    pub v_align: String,
    pub wrap: bool,
    pub indent: u8,
    pub border: String,
    pub num_fmt: String,
    pub custom_fmt: String,
    pub comment: Option<String>,
    pub hyperlink: Option<String>,
    pub sparkline: Option<Vec<f64>>,
    pub checkbox: Option<bool>,
    pub data_bar_pct: Option<f32>,
    pub data_bar_color: Option<String>,
    pub icon_tier: Option<i8>,
    pub cond_fg: Option<String>,
    pub cond_bg: Option<String>,
    pub merged_span: Option<(u32, u32)>,
    pub in_filter_row: bool,
    pub trace_role: Option<String>,
    pub pr_status: Option<String>,
    pub eval_us: Option<u64>,
    pub has_risk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spill_origin: Option<String>,
    #[serde(default)]
    pub underline_style: String,
    #[serde(default)]
    pub superscript: bool,
    #[serde(default)]
    pub subscript: bool,
    #[serde(default)]
    pub text_rotation: i16,
    #[serde(default)]
    pub shrink_to_fit: bool,
    #[serde(default)]
    pub reading_order: String,
    #[serde(default)]
    pub pattern_type: String,
    #[serde(default)]
    pub pattern_color: String,
    #[serde(default = "default_true")]
    pub locked: bool,
    #[serde(default)]
    pub hidden_formula: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSeriesDto {
    pub name: String,
    pub color: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartDto {
    pub id: u32,
    pub title: String,
    pub subtitle: String,
    pub chart_type: String,
    pub range: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub labels: Vec<String>,
    pub series: Vec<ChartSeriesDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CondRuleDto {
    pub id: u32,
    pub range: String,
    pub preset: String,
    pub threshold: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FilterConditionDto {
    pub op: String,
    pub value: String,
    #[serde(default)]
    pub value2: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterColumnDto {
    pub col: u32,
    pub label: String,
    pub unique_values: Vec<String>,
    pub hidden_values: Vec<String>,
    #[serde(default)]
    pub data_type: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<FilterConditionDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataValidationDto {
    pub range: String,
    pub kind: String,
    #[serde(default)]
    pub operator: String,
    #[serde(default)]
    pub formula1: String,
    #[serde(default)]
    pub formula2: String,
    #[serde(default = "default_true")]
    pub show_dropdown: bool,
    #[serde(default)]
    pub error_title: String,
    #[serde(default)]
    pub error_message: String,
    #[serde(default)]
    pub allow_blank: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentDto {
    pub addr: String,
    pub text: String,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedRangeDto {
    pub name: String,
    pub refers_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingStrokeDto {
    pub id: u32,
    pub tool: String,
    pub color: String,
    pub width: f32,
    pub points: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetSummaryDto {
    pub name: String,
    pub cell_count: usize,
    pub formula_count: usize,
    pub error_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionStatsDto {
    pub count: usize,
    pub num_count: usize,
    pub sum: f64,
    pub average: f64,
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct I18nBundleDto {
    pub locale: LocaleInfoDto,
    pub locales: Vec<LocaleInfoDto>,
    pub ui_strings: Arc<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionDeltaDto {
    pub active_sheet: String,
    pub active_row: u32,
    pub active_col: u32,
    pub active_addr: String,
    pub sel_r0: u32,
    pub sel_c0: u32,
    pub sel_r1: u32,
    pub sel_c1: u32,
    pub sel_range: String,
    pub active_formula: String,
    pub active_display: String,
    pub active_eval_ms: f64,
    pub stats: SelectionStatsDto,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportPatchDto {
    pub sheet: String,
    pub generation: u64,
    pub cells: Vec<CellDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrCellDiffDto {
    pub addr: String,
    pub sheet: String,
    pub segment: String,
    pub before: String,
    pub after: String,
    pub status: String,
    pub accepted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrBranchDto {
    pub name: String,
    pub title: String,
    pub total: usize,
    pub conflicts: usize,
    pub diffs: Vec<PrCellDiffDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XRayStepDto {
    pub index: usize,
    pub label: String,
    pub detail: String,
    pub result: String,
    pub is_error: bool,
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskFindingDto {
    pub severity: String,
    pub message: String,
    pub sheet: String,
    pub cell: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeatmapCellDto {
    pub addr: String,
    pub formula: String,
    pub eval_us: u64,
    pub volatile: bool,
    pub dependents: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XRayReportDto {
    pub target: String,
    pub formula: String,
    pub result: String,
    pub eval_ms: f64,
    pub circular_ok: bool,
    pub precedents: Vec<String>,
    pub dependents: Vec<String>,
    pub steps: Vec<XRayStepDto>,
    pub risk_score: u32,
    pub risk_label: String,
    pub findings: Vec<RiskFindingDto>,
    pub heatmap: Vec<HeatmapCellDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PivotConfigDto {
    pub open: bool,
    pub source_sheet: String,
    pub source_range: String,
    pub fields: Vec<String>,
    pub row_field: String,
    pub value_fields: Vec<String>,
    pub aggregation: String,
    pub total_primary: f64,
    pub attainment_pct: Option<f64>,
    pub row_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFileDto {
    pub name: String,
    pub path: String,
    pub folder: String,
    pub ext: String,
    pub modified: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocaleInfoDto {
    pub code: String,
    pub name: String,
    pub native_name: String,
    pub direction: String,
    pub decimal_sep: String,
    pub arg_sep: String,
    pub thousands_sep: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub theme: String,
    pub default_font: String,
    pub default_font_size: u16,
    pub sheets_in_new: u32,
    pub show_mini_toolbar: bool,
    pub calc_mode: String,
    pub iterative: bool,
    pub max_iter: u32,
    pub max_change: f64,
    pub ref_style: String,
    pub precision_as_displayed: bool,
    pub spell_check: bool,
    pub autosave: bool,
    pub autosave_interval: u32,
    pub language: String,
    pub a11y_hints: bool,
    pub allow_plugins: bool,
    pub risk_badge_enabled: bool,
    pub show_gridlines: bool,
    pub show_headings: bool,
    pub show_formula_bar: bool,
    pub show_ruler: bool,
    pub show_comments: bool,
    pub show_formulas: bool,
    pub view_mode: String,
    pub page_orientation: String,
    pub page_size: String,
    pub page_margins: String,
    pub print_area: String,
    pub page_scale: u16,
    pub header_text: String,
    pub footer_text: String,
    pub macro_recording: bool,
    pub recorded_steps: Vec<String>,
    pub csv_delimiter: String,
    pub csv_bom: bool,
    pub auto_filter_tables: bool,
    pub query_row_limit: u32,
    pub auto_correct: bool,
    pub flag_duplicates: bool,
    pub backup_on_save: bool,
    pub default_save_format: String,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub aria_announcements: bool,
    pub protected_view: bool,
    pub allow_vba: bool,
    pub allow_udf: bool,
    pub hidden_ribbon_tabs: Vec<String>,
    pub hidden_qat_items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FnEntryDto {
    pub name: String,
    pub category: String,
    pub signature: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindMatchDto {
    pub sheet: String,
    pub addr: String,
    pub raw: String,
    pub display: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfoDto {
    pub id: String,
    pub label: String,
    pub tab: String,
    pub shortcut: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSqlQueryDto {
    pub name: String,
    pub target_sheet: String,
    pub query: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbookSnapshotDto {
    pub file_name: String,
    pub file_path: Option<String>,
    pub version: String,
    pub dirty: bool,
    pub active_sheet: String,
    pub sheets: Vec<SheetSummaryDto>,
    pub active_row: u32,
    pub active_col: u32,
    pub active_addr: String,
    pub sel_r0: u32,
    pub sel_c0: u32,
    pub sel_r1: u32,
    pub sel_c1: u32,
    pub sel_range: String,
    pub active_formula: String,
    pub active_display: String,
    pub active_eval_ms: f64,
    pub cells: Vec<CellDto>,
    pub col_widths: BTreeMap<u32, u32>,
    pub row_heights: BTreeMap<u32, u32>,
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u32>,
    pub freeze_rows: u32,
    pub freeze_cols: u32,
    pub filter_range: Option<String>,
    pub filter_columns: Vec<FilterColumnDto>,
    #[serde(default)]
    pub data_validations: Vec<DataValidationDto>,
    pub charts: Vec<ChartDto>,
    pub cond_rules: Vec<CondRuleDto>,
    pub comments: Vec<CommentDto>,
    pub named_ranges: Vec<NamedRangeDto>,
    #[serde(default)]
    pub sql_queries: Vec<SavedSqlQueryDto>,
    pub strokes: Vec<DrawingStrokeDto>,
    pub protected: bool,
    pub zoom: u16,
    pub can_undo: bool,
    pub can_redo: bool,
    pub stats: SelectionStatsDto,
    pub risk_score: u32,
    pub risk_count: usize,
    pub risk_label: String,
    pub pr_branch: Option<PrBranchDto>,
    pub pivot: PivotConfigDto,
    pub recent_files: Vec<RecentFileDto>,
    pub settings: SettingsDto,
    pub locale: LocaleInfoDto,
    pub locales: Vec<LocaleInfoDto>,
    #[serde(default)]
    pub content_generation: u64,
    pub trace_mode: String,
    pub trace_precedents: Vec<String>,
    pub trace_dependents: Vec<String>,
    pub status_message: String,
    pub fn_count: usize,
    pub draw_tool: String,
    pub draw_color: String,
    #[serde(default)]
    pub date1904: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResultDto {
    pub ok: bool,
    pub message: String,
    pub snapshot: WorkbookSnapshotDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}
