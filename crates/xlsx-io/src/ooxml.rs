#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use engine_core::{
    col_index_to_label, parse_a1_ref, parse_error_code, CellCoord, CellError, CellRange1,
    CellValue, Col1, DateSystem, NamedRange, Row1, TableDef,
};

use crate::security::{validate_xml_safety, xml_escape, xml_unescape, PackageError, ZipLimits};
use crate::zip_store::{read_zip_store, write_zip_deflate};

pub const CT_XLSX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
pub const CT_XLTX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Xlsx,
    Xltx,
}

pub fn content_type_for_ext(ext: &str) -> Result<&'static str, PackageError> {
    match ext.to_ascii_lowercase().trim_start_matches('.') {
        "xlsx" => Ok(CT_XLSX),
        "xltx" => Ok(CT_XLTX),
        other => Err(PackageError::UnsupportedExt(other.to_owned())),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellEntry {
    pub value: CellValue,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetComment {
    pub cell: String,
    pub author: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetCondRule {
    pub sqref: String,
    /// `"greaterThan"`, `"lessThan"`, `"equal"`, or `"containsText"`.
    pub operator: String,
    pub value: String,
    /// `"green"`, `"yellow"`, `"red"`, or `"accent_bold"`.
    pub preset: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetChartSpec {
    pub title: String,
    /// `0` = Bar (column), `1` = Line, `2` = Pie, `3` = Stacked Bar (column),
    /// `4` = Horizontal Bar, `5` = Area, `6` = Doughnut, `7` = Scatter.
    pub chart_type: u8,
    /// 1-based inclusive Excel/OOXML chart data range.
    pub range: CellRange1,
    pub pos_x: f32,
    pub pos_y: f32,
    pub width: f32,
    pub height: f32,
}

/// One `<c:ser>` entry of a chart (legacy `range` on `SheetChartSpec` mirrors the first series).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartSeriesSpec {
    pub title: String,
    /// 1-based inclusive Excel/OOXML series value range.
    pub range: CellRange1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChartAnchor {
    #[default]
    TwoCell,
    OneCell,
    Absolute,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct CellStyleSpec {
    pub num_fmt: String,
    pub font_name: String,
    pub font_size: u16,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub border: String,
    pub font_color: String,
    pub fill_color: String,
    pub h_align: String,
    pub v_align: String,
    pub wrap: bool,
}

impl CellStyleSpec {
    pub fn is_default(&self) -> bool {
        (self.num_fmt.is_empty() || self.num_fmt.eq_ignore_ascii_case("General"))
            && self.font_name.is_empty()
            && self.font_size == 0
            && !self.bold
            && !self.italic
            && !self.underline
            && !self.strikethrough
            && (self.border.is_empty() || self.border == "none")
            && self.font_color.is_empty()
            && self.fill_color.is_empty()
            && self.h_align.is_empty()
            && self.v_align.is_empty()
            && !self.wrap
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetModel {
    pub name: String,
    pub visibility: String,
    pub cells: BTreeMap<CellCoord, CellEntry>,
    pub cell_styles: BTreeMap<CellCoord, CellStyleSpec>,
    pub merges: Vec<String>,
    pub hidden_rows: Vec<u32>,
    /// Subset of `hidden_rows` that lie inside an active AutoFilter (with `<filterColumn>`).
    /// Excluded by both `SUBTOTAL(1..11)` and `SUBTOTAL(101..111)`.
    pub auto_filter_hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u32>,
    /// Explicit column widths in Excel character units (1-indexed column).
    pub col_widths: BTreeMap<u32, f64>,
    pub freeze_rows: u32,
    pub freeze_cols: u32,
    pub auto_filter: Option<String>,
    pub comments: Vec<SheetComment>,
    pub cond_rules: Vec<SheetCondRule>,
    pub charts: Vec<SheetChartSpec>,
    /// Explicit row heights (`ht`) preserved from `<row>` elements (1-indexed row).
    pub row_heights: BTreeMap<u32, f64>,
    pub sheet_protection_xml: Option<String>,
    pub data_validations_xml: Option<String>,
    pub hyperlinks_xml: Option<String>,
    pub table_parts_xml: Option<String>,
    /// Parsed structured table (`ListObject`) definitions from `xl/tables/table*.xml`.
    pub tables: Vec<TableDef>,
    /// Unmodeled worksheet child elements preserved verbatim (e.g. pageMargins, extLst, custom tags).
    pub extra_sheet_xml: Vec<String>,
    /// Namespace declarations (`xmlns:prefix="uri"`) from the source worksheet
    /// root needed by preserved `extra_sheet_xml` and prefixed attributes.
    pub extra_sheet_xmlns: Vec<String>,
    /// Rich-text shared string `<si>` XML keyed by the cell that referenced it.
    pub rich_strings: BTreeMap<CellCoord, String>,
    /// Raw `<f ...>` XML for shared/array formulas keyed by cell.
    pub formula_xml: BTreeMap<CellCoord, String>,
    /// Reconstructed formula text for shared-formula child cells (keyed by cell).
    pub shared_formulas: BTreeMap<CellCoord, String>,
    /// Cell metadata index attribute (`cm`) for dynamic-array formula cells.
    pub cell_cm: BTreeMap<CellCoord, String>,
    /// Worksheet relationships not regenerated by the writer (tables, hyperlinks, ...).
    pub extra_sheet_rels: Vec<String>,
    /// Additional series for each `charts` index (empty falls back to the chart's legacy range).
    pub chart_series: BTreeMap<usize, Vec<ChartSeriesSpec>>,
    /// Anchor kind for each `charts` index.
    pub chart_anchors: BTreeMap<usize, ChartAnchor>,
}

impl SheetModel {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visibility: "visible".to_owned(),
            cells: BTreeMap::new(),
            cell_styles: BTreeMap::new(),
            merges: Vec::new(),
            hidden_rows: Vec::new(),
            auto_filter_hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            col_widths: BTreeMap::new(),
            freeze_rows: 0,
            freeze_cols: 0,
            auto_filter: None,
            comments: Vec::new(),
            cond_rules: Vec::new(),
            charts: Vec::new(),
            row_heights: BTreeMap::new(),
            sheet_protection_xml: None,
            data_validations_xml: None,
            hyperlinks_xml: None,
            table_parts_xml: None,
            tables: Vec::new(),
            extra_sheet_xml: Vec::new(),
            extra_sheet_xmlns: Vec::new(),
            rich_strings: BTreeMap::new(),
            formula_xml: BTreeMap::new(),
            shared_formulas: BTreeMap::new(),
            cell_cm: BTreeMap::new(),
            extra_sheet_rels: Vec::new(),
            chart_series: BTreeMap::new(),
            chart_anchors: BTreeMap::new(),
        }
    }

    pub fn set_cell(&mut self, coord: CellCoord, value: CellValue, formula: Option<String>) {
        let canonical = formula.map(|f| f.strip_prefix('=').unwrap_or(&f).to_owned());
        self.formula_xml.remove(&coord);
        self.rich_strings.remove(&coord);
        self.cells.insert(
            coord,
            CellEntry {
                value,
                formula: canonical,
            },
        );
    }

    /// Returns declared legacy CSE array target ranges (`<f t="array" ref="...">`)
    /// keyed by their anchor cell coordinate.
    pub fn cse_array_ranges(&self) -> BTreeMap<CellCoord, CellRange1> {
        let mut out = BTreeMap::new();
        for (&coord, raw_f) in &self.formula_xml {
            if extract_attr(raw_f, "t").as_deref() != Some("array") {
                continue;
            }
            let Some(ref_str) = extract_attr(raw_f, "ref") else {
                continue;
            };
            let range = if let Some((l, r)) = ref_str.split_once(':') {
                match (parse_a1_ref(l.trim()), parse_a1_ref(r.trim())) {
                    (Ok(a), Ok(b)) => CellRange1::new(a.coord.row, a.coord.col, b.coord.row, b.coord.col).normalized(),
                    _ => continue,
                }
            } else if let Ok(a) = parse_a1_ref(ref_str.trim()) {
                CellRange1::new(a.coord.row, a.coord.col, a.coord.row, a.coord.col)
            } else {
                continue;
            };
            out.insert(coord, range);
        }
        out
    }

    pub fn get_value(&self, coord: CellCoord) -> CellValue {
        self.cells
            .get(&coord)
            .map(|c| c.value.clone())
            .unwrap_or(CellValue::Empty)
    }

    pub fn get_formula(&self, coord: CellCoord) -> Option<&str> {
        self.cells.get(&coord).and_then(|c| c.formula.as_deref())
    }
}

/// A saved workbook SQL query persisted in `.cgrid` v1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSqlQuery {
    pub name: String,
    pub target_sheet: String,
    pub query: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkbookPackage {
    pub kind: PackageKind,
    pub date_system: DateSystem,
    pub sheets: Vec<SheetModel>,
    pub defined_names: Vec<NamedRange>,
    /// Saved SQL queries persisted in `.cgrid` v1.
    pub sql_queries: Vec<SavedSqlQuery>,
    /// Unknown/unmodeled OOXML parts preserved byte-for-byte on round-trip.
    pub passthrough_parts: BTreeMap<String, Vec<u8>>,
    /// Extra `<[Content_Types].xml>` Override/Default entries preserved verbatim.
    pub extra_content_types: Vec<String>,
    /// Extra `xl/_rels/workbook.xml.rels` Relationship entries preserved verbatim.
    pub extra_workbook_rels: Vec<String>,
    /// Extra top-level `<workbook>` child elements preserved verbatim.
    pub extra_workbook_xml: Vec<String>,
    /// Namespace declarations (`xmlns:prefix="uri"`) from the source workbook
    /// root needed by preserved `extra_workbook_xml` and prefixed attributes.
    pub extra_workbook_xmlns: Vec<String>,
    /// Original `xl/styles.xml` payload retained so `<dxfs>`, `<tableStyles>`,
    /// `<cellStyles>`, and `<cellStyleXfs>` survive round-trip rewrite.
    pub raw_styles_xml: Option<String>,
    /// Raw `<sheet .../>` entries for non-worksheet tabs (such as chartsheets)
    /// keyed by their original 0-based tab position in `<sheets>`.
    pub passthrough_sheet_tags: Vec<(usize, String)>,
}

impl WorkbookPackage {
    pub fn new(kind: PackageKind, date_system: DateSystem) -> Self {
        Self {
            kind,
            date_system,
            sheets: Vec::new(),
            defined_names: Vec::new(),
            sql_queries: Vec::new(),
            passthrough_parts: BTreeMap::new(),
            extra_content_types: Vec::new(),
            extra_workbook_rels: Vec::new(),
            extra_workbook_xml: Vec::new(),
            extra_workbook_xmlns: Vec::new(),
            raw_styles_xml: None,
            passthrough_sheet_tags: Vec::new(),
        }
    }
}

/// Formats a single OOXML `<c ...>...</c>` cell element.
pub fn format_cell_xml(coord_ref: &str, value: &CellValue, formula: Option<&str>) -> String {
    if let Some(raw_f) = formula {
        let clean_f = xml_escape(raw_f.strip_prefix('=').unwrap_or(raw_f));
        return match value {
            CellValue::Number(n) => {
                let norm = if *n == 0.0 { 0.0 } else { *n };
                format!("<c r=\"{coord_ref}\"><f>{clean_f}</f><v>{norm}</v></c>")
            }
            CellValue::Bool(b) => {
                let v = if *b { "1" } else { "0" };
                format!("<c r=\"{coord_ref}\" t=\"b\"><f>{clean_f}</f><v>{v}</v></c>")
            }
            CellValue::Error(CellError::Spill | CellError::Calc) => {
                format!("<c r=\"{coord_ref}\"><f>{clean_f}</f></c>")
            }
            CellValue::Error(e) => {
                format!("<c r=\"{coord_ref}\" t=\"e\"><f>{clean_f}</f><v>{}</v></c>", e.as_str())
            }
            CellValue::Text(s) => {
                format!("<c r=\"{coord_ref}\" t=\"str\"><f>{clean_f}</f><v>{}</v></c>", xml_escape(s))
            }
            _ => format!("<c r=\"{coord_ref}\"><f>{clean_f}</f></c>"),
        };
    }

    match value {
        CellValue::Number(n) => {
            let norm = if *n == 0.0 { 0.0 } else { *n };
            format!("<c r=\"{coord_ref}\"><v>{norm}</v></c>")
        }
        CellValue::Bool(b) => {
            let v = if *b { "1" } else { "0" };
            format!("<c r=\"{coord_ref}\" t=\"b\"><v>{v}</v></c>")
        }
        CellValue::Error(e) => {
            format!("<c r=\"{coord_ref}\" t=\"e\"><v>{}</v></c>", e.as_str())
        }
        CellValue::Text(s) => {
            format!(
                "<c r=\"{coord_ref}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                xml_escape(s)
            )
        }
        CellValue::Empty | CellValue::Array { .. } | CellValue::Image(_) => {
            format!("<c r=\"{coord_ref}\"/>")
        }
    }
}

#[allow(dead_code)]
/// Serializes a `WorkbookPackage` to a stored ECMA-376 ZIP package with lossless passthrough.
fn write_package_legacy(pkg: &WorkbookPackage) -> Result<Vec<u8>, PackageError> {
    let mut parts = pkg.passthrough_parts.clone();

    let main_ct = match pkg.kind {
        PackageKind::Xlsx => CT_XLSX,
        PackageKind::Xltx => CT_XLTX,
    };

    let mut global_chart_idx = 0usize;
    let mut sheet_has_comments: Vec<bool> = Vec::with_capacity(pkg.sheets.len());
    let mut sheet_has_drawing: Vec<bool> = Vec::with_capacity(pkg.sheets.len());
    for s in &pkg.sheets {
        sheet_has_comments.push(!s.comments.is_empty());
        sheet_has_drawing.push(!s.charts.is_empty());
    }
    let has_any_cf = pkg.sheets.iter().any(|s| !s.cond_rules.is_empty());
    let has_any_styles = pkg.sheets.iter().any(|s| !s.cell_styles.is_empty());
    let write_styles = has_any_cf || has_any_styles;

    let mut ct_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/>",
    );
    ct_xml.push_str(&format!(
        "<Override PartName=\"/xl/workbook.xml\" ContentType=\"{main_ct}\"/>"
    ));
    if write_styles {
        ct_xml.push_str(
            "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
        );
    }
    for i in 0..pkg.sheets.len() {
        ct_xml.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
        if sheet_has_comments[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/comments{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>",
                i + 1
            ));
        }
        if sheet_has_drawing[i] {
            ct_xml.push_str(&format!(
                "<Override PartName=\"/xl/drawings/drawing{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>",
                i + 1
            ));
            for _ in &pkg.sheets[i].charts {
                global_chart_idx += 1;
                ct_xml.push_str(&format!(
                    "<Override PartName=\"/xl/charts/chart{global_chart_idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
                ));
            }
        }
    }
    ct_xml.push_str("</Types>");
    parts.insert("[Content_Types].xml".to_owned(), ct_xml.into_bytes());

    parts.insert(
        "_rels/.rels".to_owned(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>".to_vec(),
    );

    let mut wb_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for i in 0..pkg.sheets.len() {
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
            i + 1,
            i + 1
        ));
    }
    if write_styles {
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
            pkg.sheets.len() + 1
        ));
    }
    wb_rels.push_str("</Relationships>");
    parts.insert("xl/_rels/workbook.xml.rels".to_owned(), wb_rels.into_bytes());

    let mut dxfs: Vec<String> = Vec::new();
    let mut sheet_cf_dxf_ids: Vec<Vec<usize>> = Vec::with_capacity(pkg.sheets.len());
    for s in &pkg.sheets {
        let mut ids = Vec::with_capacity(s.cond_rules.len());
        for rule in &s.cond_rules {
            let dxf_id = dxfs.len();
            let dxf_xml = match rule.preset.as_str() {
                "green" => "<dxf><font><color rgb=\"FF0D5436\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFD4F0DF\"/></patternFill></fill></dxf>".to_owned(),
                "yellow" => "<dxf><font><color rgb=\"FF6E5200\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFFFF3C4\"/></patternFill></fill></dxf>".to_owned(),
                "red" => "<dxf><font><color rgb=\"FF8C1D18\"/></font><fill><patternFill patternType=\"solid\"><bgColor rgb=\"FFFBDCDA\"/></patternFill></fill></dxf>".to_owned(),
                _ => "<dxf><font><b/><color rgb=\"FF167A52\"/></font></dxf>".to_owned(),
            };
            dxfs.push(dxf_xml);
            ids.push(dxf_id);
        }
        sheet_cf_dxf_ids.push(ids);
    }

    // Build deduplicated cellXfs table for cell-level styles (numFmt, font, fill, alignment).
    let mut num_fmts: Vec<String> = Vec::new();
    let mut fonts: Vec<(String, u16, bool, bool, bool, bool, String)> = vec![("Calibri".to_owned(), 11, false, false, false, false, String::new())];
    let mut fills: Vec<String> = vec![String::new(), "gray125".to_owned()];
    let mut borders: Vec<String> = vec!["none".to_owned()];
    let mut xfs: Vec<(u32, usize, usize, usize, String, String, bool)> = vec![(0, 0, 0, 0, String::new(), String::new(), false)];
    let mut xf_lookup: std::collections::HashMap<CellStyleSpec, usize> = std::collections::HashMap::new();
    let mut sheet_cell_xfs: Vec<BTreeMap<CellCoord, usize>> = Vec::with_capacity(pkg.sheets.len());

    fn norm_argb(hex: &str) -> String {
        let h = hex.trim().trim_start_matches('#').to_ascii_uppercase();
        if h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            format!("FF{h}")
        } else if h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            h
        } else {
            String::new()
        }
    }

    for s in &pkg.sheets {
        let mut map = BTreeMap::new();
        for (&coord, st) in &s.cell_styles {
            if st.is_default() {
                continue;
            }
            let xf_id = if let Some(&existing) = xf_lookup.get(st) {
                existing
            } else {
                let nf_id = if st.num_fmt.is_empty() || st.num_fmt.eq_ignore_ascii_case("General") {
                    0u32
                } else if let Some(pos) = num_fmts.iter().position(|n| n == &st.num_fmt) {
                    164 + pos as u32
                } else {
                    let id = 164 + num_fmts.len() as u32;
                    num_fmts.push(st.num_fmt.clone());
                    id
                };
                let fkey = (
                    if st.font_name.is_empty() { "Calibri".to_owned() } else { st.font_name.clone() },
                    if st.font_size == 0 { 11 } else { st.font_size },
                    st.bold,
                    st.italic,
                    st.underline,
                    st.strikethrough,
                    norm_argb(&st.font_color),
                );
                let font_id = if let Some(pos) = fonts.iter().position(|f| f == &fkey) {
                    pos
                } else {
                    fonts.push(fkey);
                    fonts.len() - 1
                };
                let fill_argb = norm_argb(&st.fill_color);
                let fill_id = if fill_argb.is_empty() {
                    0
                } else if let Some(pos) = fills.iter().position(|f| f == &fill_argb) {
                    pos
                } else {
                    fills.push(fill_argb);
                    fills.len() - 1
                };
                let bkey = if st.border.is_empty() { "none".to_owned() } else { st.border.clone() };
                let border_id = if let Some(pos) = borders.iter().position(|b| b == &bkey) {
                    pos
                } else {
                    borders.push(bkey);
                    borders.len() - 1
                };
                let id = xfs.len();
                xfs.push((nf_id, font_id, fill_id, border_id, st.h_align.clone(), st.v_align.clone(), st.wrap));
                xf_lookup.insert(st.clone(), id);
                id
            };
            map.insert(coord, xf_id);
        }
        sheet_cell_xfs.push(map);
    }

    if write_styles {
        let mut styles_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
        );
        if !num_fmts.is_empty() {
            styles_xml.push_str(&format!("<numFmts count=\"{}\">", num_fmts.len()));
            for (idx, code) in num_fmts.iter().enumerate() {
                styles_xml.push_str(&format!(
                    "<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>",
                    164 + idx,
                    xml_escape(code)
                ));
            }
            styles_xml.push_str("</numFmts>");
        }
        styles_xml.push_str(&format!("<fonts count=\"{}\">", fonts.len()));
        for (fname, fsz, bold, italic, underline, strike, fcol) in &fonts {
            styles_xml.push_str("<font>");
            if *bold {
                styles_xml.push_str("<b/>");
            }
            if *italic {
                styles_xml.push_str("<i/>");
            }
            if *underline {
                styles_xml.push_str("<u/>");
            }
            if *strike {
                styles_xml.push_str("<strike/>");
            }
            styles_xml.push_str(&format!("<sz val=\"{fsz}\"/>"));
            if !fcol.is_empty() {
                styles_xml.push_str(&format!("<color rgb=\"{fcol}\"/>"));
            }
            styles_xml.push_str(&format!("<name val=\"{}\"/></font>", xml_escape(fname)));
        }
        styles_xml.push_str("</fonts>");
        styles_xml.push_str(&format!("<fills count=\"{}\">", fills.len()));
        for fill in &fills {
            if fill.is_empty() {
                styles_xml.push_str("<fill><patternFill patternType=\"none\"/></fill>");
            } else if fill == "gray125" {
                styles_xml.push_str("<fill><patternFill patternType=\"gray125\"/></fill>");
            } else {
                styles_xml.push_str(&format!(
                    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"{fill}\"/><bgColor indexed=\"64\"/></patternFill></fill>"
                ));
            }
        }
        styles_xml.push_str("</fills>");
        styles_xml.push_str(&format!("<borders count=\"{}\">", borders.len()));
        for b in &borders {
            let xml = border_key_to_ooxml(b);
            styles_xml.push_str(&xml);
        }
        styles_xml.push_str("</borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
        styles_xml.push_str(&format!("<cellXfs count=\"{}\">", xfs.len()));
        for (nf_id, font_id, fill_id, border_id, ha, va, wrap) in &xfs {
            let apply_nf = if *nf_id > 0 { " applyNumberFormat=\"1\"" } else { "" };
            let apply_f = if *font_id > 0 { " applyFont=\"1\"" } else { "" };
            let apply_fl = if *fill_id > 0 { " applyFill=\"1\"" } else { "" };
            let apply_bd = if *border_id > 0 { " applyBorder=\"1\"" } else { "" };
            let has_align = !ha.is_empty() || !va.is_empty() || *wrap;
            let apply_al = if has_align { " applyAlignment=\"1\"" } else { "" };
            if has_align {
                let ha_a = if ha.is_empty() { String::new() } else { format!(" horizontal=\"{}\"", xml_escape(ha)) };
                let va_a = if va.is_empty() { String::new() } else { format!(" vertical=\"{}\"", xml_escape(va)) };
                let wr_a = if *wrap { " wrapText=\"1\"" } else { "" };
                styles_xml.push_str(&format!(
                    "<xf numFmtId=\"{nf_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_nf}{apply_f}{apply_fl}{apply_bd}{apply_al}><alignment{ha_a}{va_a}{wr_a}/></xf>"
                ));
            } else {
                styles_xml.push_str(&format!(
                    "<xf numFmtId=\"{nf_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_nf}{apply_f}{apply_fl}{apply_bd}/>"
                ));
            }
        }
        styles_xml.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>");
        if !dxfs.is_empty() {
            styles_xml.push_str(&format!("<dxfs count=\"{}\">", dxfs.len()));
            for d in &dxfs {
                styles_xml.push_str(d);
            }
            styles_xml.push_str("</dxfs>");
        }
        styles_xml.push_str("</styleSheet>");
        parts.insert("xl/styles.xml".to_owned(), styles_xml.into_bytes());
    }

    let date1904 = if pkg.date_system == DateSystem::Date1904 { "1" } else { "0" };
    let mut wb_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<workbookPr date1904=\"{date1904}\"/><sheets>"
    );
    for (i, s) in pkg.sheets.iter().enumerate() {
        wb_xml.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{}\" state=\"{}\" r:id=\"rId{}\"/>",
            xml_escape(&s.name),
            i + 1,
            xml_escape(&s.visibility),
            i + 1
        ));
    }
    wb_xml.push_str("</sheets>");
    if !pkg.defined_names.is_empty() {
        wb_xml.push_str("<definedNames>");
        for nr in &pkg.defined_names {
            let scope_attr = match nr.scope_sheet {
                Some(idx) => format!(" localSheetId=\"{idx}\""),
                None => String::new(),
            };
            wb_xml.push_str(&format!(
                "<definedName name=\"{}\"{scope_attr}>{}</definedName>",
                xml_escape(&nr.name),
                xml_escape(&nr.refers_to)
            ));
        }
        wb_xml.push_str("</definedNames>");
    }
    wb_xml.push_str("</workbook>");
    parts.insert("xl/workbook.xml".to_owned(), wb_xml.into_bytes());

    let mut write_chart_idx = 0usize;
    for (i, s) in pkg.sheets.iter().enumerate() {
        let mut s_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
        );

        // 1. sheetViews (freeze panes)
        if s.freeze_rows > 0 || s.freeze_cols > 0 {
            let top_left_col = col_index_to_label(s.freeze_cols + 1).unwrap_or_else(|_| "A".to_owned());
            let top_left_row = s.freeze_rows + 1;
            let active_pane = if s.freeze_rows > 0 && s.freeze_cols > 0 {
                "bottomRight"
            } else if s.freeze_rows > 0 {
                "bottomLeft"
            } else {
                "topRight"
            };
            s_xml.push_str(&format!(
                "<sheetViews><sheetView workbookViewId=\"0\"><pane xSplit=\"{}\" ySplit=\"{}\" topLeftCell=\"{top_left_col}{top_left_row}\" activePane=\"{active_pane}\" state=\"frozen\"/></sheetView></sheetViews>",
                s.freeze_cols, s.freeze_rows
            ));
        }

        // 2. cols (hidden columns + explicit widths)
        if !s.hidden_cols.is_empty() || !s.col_widths.is_empty() {
            let mut col_ids: std::collections::BTreeSet<u32> = s.hidden_cols.iter().copied().collect();
            col_ids.extend(s.col_widths.keys().copied());
            s_xml.push_str("<cols>");
            for c in col_ids {
                let hidden_attr = if s.hidden_cols.contains(&c) { " hidden=\"1\"" } else { "" };
                let width_attr = match s.col_widths.get(&c) {
                    Some(w) => format!(" width=\"{w:.2}\" customWidth=\"1\""),
                    None => String::new(),
                };
                s_xml.push_str(&format!("<col min=\"{c}\" max=\"{c}\"{width_attr}{hidden_attr}/>"));
            }
            s_xml.push_str("</cols>");
        }

        // 3. sheetData
        s_xml.push_str("<sheetData>");
        let mut rows: BTreeMap<u32, BTreeMap<u32, (CellCoord, Option<&CellEntry>)>> =
            BTreeMap::new();
        for (&coord, entry) in &s.cells {
            rows.entry(coord.row.get())
                .or_default()
                .insert(coord.col.get(), (coord, Some(entry)));
        }
        if let Some(xf_map) = sheet_cell_xfs.get(i) {
            for (&coord, &xf_id) in xf_map {
                if xf_id > 0 {
                    rows.entry(coord.row.get())
                        .or_default()
                        .entry(coord.col.get())
                        .or_insert((coord, None));
                }
            }
        }
        for &hr in &s.hidden_rows {
            rows.entry(hr).or_default();
        }
        for (r, cells) in rows {
            let hidden_attr = if s.hidden_rows.contains(&r) {
                " hidden=\"1\""
            } else {
                ""
            };
            s_xml.push_str(&format!("<row r=\"{r}\"{hidden_attr}>"));
            for (_, (coord, entry_opt)) in cells {
                let addr = coord.format_a1();
                let xf_id = sheet_cell_xfs
                    .get(i)
                    .and_then(|m| m.get(&coord))
                    .copied()
                    .unwrap_or(0);
                let cell_xml = if let Some(entry) = entry_opt {
                    let mut xml = format_cell_xml(&addr, &entry.value, entry.formula.as_deref());
                    if xf_id > 0 {
                        let needle = format!("<c r=\"{addr}\"");
                        let repl = format!("<c r=\"{addr}\" s=\"{xf_id}\"");
                        xml = xml.replacen(&needle, &repl, 1);
                    }
                    xml
                } else {
                    format!("<c r=\"{addr}\" s=\"{xf_id}\"/>")
                };
                s_xml.push_str(&cell_xml);
            }
            s_xml.push_str("</row>");
        }
        s_xml.push_str("</sheetData>");

        // 4. autoFilter
        if let Some(af) = &s.auto_filter {
            s_xml.push_str(&format!("<autoFilter ref=\"{}\"/>", xml_escape(af)));
        }

        // 5. mergeCells
        if !s.merges.is_empty() {
            s_xml.push_str(&format!("<mergeCells count=\"{}\">", s.merges.len()));
            for m in &s.merges {
                s_xml.push_str(&format!("<mergeCell ref=\"{}\"/>", xml_escape(m)));
            }
            s_xml.push_str("</mergeCells>");
        }

        // 6. conditionalFormatting
        if !s.cond_rules.is_empty() {
            for (ri, rule) in s.cond_rules.iter().enumerate() {
                let dxf_id = sheet_cf_dxf_ids[i][ri];
                let priority = ri + 1;
                if rule.operator == "containsText" {
                    let esc_v = xml_escape(&rule.value);
                    s_xml.push_str(&format!(
                        "<conditionalFormatting sqref=\"{}\"><cfRule type=\"containsText\" dxfId=\"{dxf_id}\" priority=\"{priority}\" operator=\"containsText\" text=\"{esc_v}\"><formula>NOT(ISERROR(SEARCH(\"{esc_v}\",A1)))</formula></cfRule></conditionalFormatting>",
                        xml_escape(&rule.sqref)
                    ));
                } else {
                    s_xml.push_str(&format!(
                        "<conditionalFormatting sqref=\"{}\"><cfRule type=\"cellIs\" dxfId=\"{dxf_id}\" priority=\"{priority}\" operator=\"{}\"><formula>{}</formula></cfRule></conditionalFormatting>",
                        xml_escape(&rule.sqref),
                        xml_escape(&rule.operator),
                        xml_escape(&rule.value)
                    ));
                }
            }
        }

        // 7. worksheet .rels (comments & drawing)
        let mut s_rels = Vec::new();
        if !s.comments.is_empty() {
            let mut authors: Vec<String> = Vec::new();
            for cm in &s.comments {
                if !authors.contains(&cm.author) {
                    authors.push(cm.author.clone());
                }
            }
            let mut c_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>",
            );
            for a in &authors {
                c_xml.push_str(&format!("<author>{}</author>", xml_escape(a)));
            }
            c_xml.push_str("</authors><commentList>");
            for cm in &s.comments {
                let aid = authors.iter().position(|a| a == &cm.author).unwrap_or(0);
                c_xml.push_str(&format!(
                    "<comment ref=\"{}\" authorId=\"{aid}\"><text><r><t xml:space=\"preserve\">{}</t></r></text></comment>",
                    xml_escape(&cm.cell),
                    xml_escape(&cm.text)
                ));
            }
            c_xml.push_str("</commentList></comments>");
            parts.insert(format!("xl/comments{}.xml", i + 1), c_xml.into_bytes());
            s_rels.push(format!(
                "<Relationship Id=\"rIdComments\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"../comments{}.xml\"/>",
                i + 1
            ));
            // Companion VML drawing required by Excel for legacy worksheet comments.
            let vml_xml = build_comments_vml(&s.comments);
            parts.insert(format!("xl/drawings/vmlDrawing{}.vml", i + 1), vml_xml.into_bytes());
            s_rels.push(format!(
                "<Relationship Id=\"rIdVml\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing\" Target=\"../drawings/vmlDrawing{}.vml\"/>",
                i + 1
            ));
        }

        if !s.charts.is_empty() {
            s_xml.push_str("<drawing r:id=\"rIdDrawing\"/>");
            s_rels.push(format!(
                "<Relationship Id=\"rIdDrawing\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{}.xml\"/>",
                i + 1
            ));

            let mut d_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
            );
            let mut d_rels = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            );

            for (ci, ch) in s.charts.iter().enumerate() {
                write_chart_idx += 1;
                let rid = format!("rIdChart{}", ci + 1);
                d_rels.push_str(&format!(
                    "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{write_chart_idx}.xml\"/>"
                ));
                let from_col = ((ch.pos_x / 74.0).floor() as u32).min(100);
                let from_row = ((ch.pos_y / 20.0).floor() as u32).min(1000);
                let to_col = from_col + ((ch.width / 74.0).ceil() as u32).max(3);
                let to_row = from_row + ((ch.height / 20.0).ceil() as u32).max(6);
                d_xml.push_str(&format!(
                    "<xdr:twoCellAnchor><xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
<xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>\
<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"Chart {write_chart_idx}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></xdr:xfrm>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"{rid}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>",
                    ci + 2,
                    (ch.width * 9525.0).round() as u64,
                    (ch.height * 9525.0).round() as u64,
                ));
                parts.insert(
                    format!("xl/charts/chart{write_chart_idx}.xml"),
                    build_chart_xml(&s.name, ch).into_bytes(),
                );
            }
            d_xml.push_str("</xdr:wsDr>");
            d_rels.push_str("</Relationships>");
            parts.insert(format!("xl/drawings/drawing{}.xml", i + 1), d_xml.into_bytes());
            parts.insert(format!("xl/drawings/_rels/drawing{}.xml.rels", i + 1), d_rels.into_bytes());
        }

        if !s_rels.is_empty() {
            let mut rels_xml = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            );
            for rel in &s_rels {
                rels_xml.push_str(rel);
            }
            rels_xml.push_str("</Relationships>");
            parts.insert(
                format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1),
                rels_xml.into_bytes(),
            );
        }

        if !s.comments.is_empty() {
            s_xml.push_str("<legacyDrawing r:id=\"rIdVml\"/>");
        }
        s_xml.push_str("</worksheet>");
        parts.insert(format!("xl/worksheets/sheet{}.xml", i + 1), s_xml.into_bytes());
    }

    write_zip_deflate(&parts)
}

#[allow(dead_code)]
/// Reads and validates a stored ECMA-376 ZIP package, preserving unknown parts verbatim.
fn read_package_legacy(bytes: &[u8], limits: &ZipLimits) -> Result<WorkbookPackage, PackageError> {
    let mut parts = read_zip_store(bytes, limits)?;

    let ct_raw = parts
        .remove("[Content_Types].xml")
        .ok_or_else(|| PackageError::CorruptXml("missing [Content_Types].xml".to_owned()))?;
    let ct_xml = std::str::from_utf8(&ct_raw)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 content types".to_owned()))?;
    validate_xml_safety(ct_xml)?;
    let kind = if ct_xml.contains(CT_XLTX) {
        PackageKind::Xltx
    } else {
        PackageKind::Xlsx
    };

    parts.remove("_rels/.rels");
    parts.remove("xl/_rels/workbook.xml.rels");

    let (dxfs_presets, parsed_xfs) = if let Some(st_raw) = parts.get("xl/styles.xml") {
        std::str::from_utf8(st_raw)
            .ok()
            .map(|sx| (parse_dxf_presets(sx), parse_cell_xfs(sx)))
            .unwrap_or_default()
    } else {
        (Vec::new(), Vec::new())
    };

    let shared_strings: Vec<String> = if let Some(sst_raw) = parts.remove("xl/sharedStrings.xml") {
        let sst_xml = std::str::from_utf8(&sst_raw)
            .map_err(|_| PackageError::CorruptXml("invalid utf8 sharedStrings.xml".to_owned()))?;
        parse_shared_strings_xml(sst_xml)?
    } else {
        Vec::new()
    };

    let wb_raw = parts
        .remove("xl/workbook.xml")
        .ok_or_else(|| PackageError::CorruptXml("missing xl/workbook.xml".to_owned()))?;
    let wb_xml = std::str::from_utf8(&wb_raw)
        .map_err(|_| PackageError::CorruptXml("invalid utf8 workbook.xml".to_owned()))?;
    validate_xml_safety(wb_xml)?;

    let date_system = if extract_attr(wb_xml, "date1904").as_deref() == Some("1") {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    };

    let mut pkg = WorkbookPackage::new(kind, date_system);

    // Parse sheets metadata.
    let mut sheet_idx = 0usize;
    let mut rest = wb_xml;
    while let Some(pos) = rest.find("<sheet ") {
        let tag_end = rest[pos..].find("/>").ok_or_else(|| PackageError::CorruptXml("unclosed <sheet>".to_owned()))?;
        let tag = &rest[pos..pos + tag_end + 2];
        let name = extract_attr(tag, "name")
            .map(|s| xml_unescape(&s))
            .unwrap_or_else(|| format!("Sheet{}", sheet_idx + 1));
        let vis = extract_attr(tag, "state").unwrap_or_else(|| "visible".to_owned());
        sheet_idx += 1;

        let mut sheet = SheetModel::new(name);
        sheet.visibility = vis;

        let sheet_path = format!("xl/worksheets/sheet{sheet_idx}.xml");
        if let Some(s_bytes) = parts.remove(&sheet_path) {
            let s_xml = std::str::from_utf8(&s_bytes)
                .map_err(|_| PackageError::CorruptXml(format!("invalid utf8 {sheet_path}")))?;
            validate_xml_safety(s_xml)?;
            parse_sheet_xml(s_xml, &shared_strings, &dxfs_presets, &parsed_xfs, &mut sheet)?;
        }

        // Comments linked to this sheet
        let comments_path = format!("xl/comments{sheet_idx}.xml");
        if let Some(c_bytes) = parts.remove(&comments_path) {
            if let Ok(c_xml) = std::str::from_utf8(&c_bytes) {
                let _ = validate_xml_safety(c_xml);
                parse_comments_xml(c_xml, &mut sheet);
            }
        }

        // Drawings & charts linked to this sheet
        let drawing_rels_path = format!("xl/drawings/_rels/drawing{sheet_idx}.xml.rels");
        let drawing_xml_path = format!("xl/drawings/drawing{sheet_idx}.xml");
        if let Some(d_bytes) = parts.remove(&drawing_xml_path) {
            if let Ok(d_xml) = std::str::from_utf8(&d_bytes) {
                let _ = validate_xml_safety(d_xml);
                let rel_map = parts
                    .remove(&drawing_rels_path)
                    .and_then(|b| String::from_utf8(b).ok())
                    .map(|r| parse_rel_targets(&r))
                    .unwrap_or_default();
                let mut anchors = parse_drawing_anchors(d_xml);
                for (rid, pos_x, pos_y, width, height) in anchors.drain(..) {
                    if let Some(target) = rel_map.get(&rid) {
                        let chart_path = if let Some(rest) = target.strip_prefix("../") {
                            format!("xl/{rest}")
                        } else if target.starts_with('/') {
                            target.trim_start_matches('/').to_owned()
                        } else {
                            format!("xl/drawings/{target}")
                        };
                        if let Some(ch_bytes) = parts.remove(&chart_path) {
                            if let Ok(ch_xml) = std::str::from_utf8(&ch_bytes) {
                                if let Some(spec) = parse_chart_xml(ch_xml, pos_x, pos_y, width, height) {
                                    sheet.charts.push(spec);
                                }
                            }
                        }
                    }
                }
            }
        }
        parts.remove(&format!("xl/worksheets/_rels/sheet{sheet_idx}.xml.rels"));

        pkg.sheets.push(sheet);
        rest = &rest[pos + tag_end + 2..];
    }

    // Parse defined names.
    let mut nr_rest = wb_xml;
    while let Some(pos) = nr_rest.find("<definedName ") {
        let open_end = nr_rest[pos..].find('>').ok_or_else(|| PackageError::CorruptXml("unclosed <definedName>".to_owned()))?;
        let tag = &nr_rest[pos..pos + open_end + 1];
        let after = &nr_rest[pos + open_end + 1..];
        let close = after.find("</definedName>").ok_or_else(|| PackageError::CorruptXml("missing </definedName>".to_owned()))?;
        let refers_to = xml_unescape(&after[..close]);
        let name = extract_attr(tag, "name").map(|s| xml_unescape(&s)).unwrap_or_default();
        let scope_sheet = extract_attr(tag, "localSheetId").and_then(|s| s.parse::<usize>().ok());
        pkg.defined_names.push(NamedRange {
            name,
            scope_sheet,
            refers_to,
        });
        nr_rest = &after[close + "</definedName>".len()..];
    }

    // Remaining parts are preserved verbatim as passthrough (including xl/metadata.xml, charts, drawings).
    pkg.passthrough_parts = parts;
    Ok(pkg)
}

/// Parses `xl/sharedStrings.xml` supporting plain `<t>`, `xml:space="preserve"`, and rich-text `<r><t>` runs.
pub fn parse_shared_strings_xml(xml: &str) -> Result<Vec<String>, PackageError> {
    validate_xml_safety(xml)?;
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<si>") {
        let start = pos + 4;
        let end = rest[start..]
            .find("</si>")
            .ok_or_else(|| PackageError::CorruptXml("unclosed <si>".to_owned()))?;
        let si_body = &rest[start..start + end];
        let mut combined = String::new();
        let mut t_rest = si_body;
        while let Some(t_pos) = t_rest.find("<t") {
            let after_t = &t_rest[t_pos + 2..];
            let first = after_t.chars().next().unwrap_or(' ');
            if first != '>' && !first.is_ascii_whitespace() {
                t_rest = after_t;
                continue;
            }
            if let Some(gt) = after_t.find('>') {
                if after_t[..gt].ends_with('/') {
                    t_rest = &after_t[gt + 1..];
                    continue;
                }
                let t_body = &after_t[gt + 1..];
                if let Some(t_end) = t_body.find("</t>") {
                    combined.push_str(&xml_unescape(&t_body[..t_end]));
                    t_rest = &t_body[t_end + 4..];
                    continue;
                }
            }
            break;
        }
        out.push(combined);
        rest = &rest[start + end + 5..];
    }
    Ok(out)
}

fn parse_sheet_xml(
    xml: &str,
    shared_strings: &[String],
    dxf_presets: &[String],
    cell_xfs: &[CellStyleSpec],
    sheet: &mut SheetModel,
) -> Result<(), PackageError> {
    // Freeze panes.
    if let Some(p_pos) = xml.find("<pane ") {
        if let Some(end) = xml[p_pos..].find("/>") {
            let tag = &xml[p_pos..p_pos + end + 2];
            if extract_attr(tag, "state").as_deref() == Some("frozen") {
                sheet.freeze_cols = extract_attr(tag, "xSplit")
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round().max(0.0) as u32)
                    .unwrap_or(0);
                sheet.freeze_rows = extract_attr(tag, "ySplit")
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round().max(0.0) as u32)
                    .unwrap_or(0);
            }
        }
    }

    // Hidden columns + explicit column widths.
    let mut col_rest = xml;
    while let Some(pos) = col_rest.find("<col ") {
        let end = match col_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &col_rest[pos..pos + end + 2];
        if let (Some(min_s), Some(max_s)) = (extract_attr(tag, "min"), extract_attr(tag, "max")) {
            if let (Ok(min_c), Ok(max_c)) = (min_s.parse::<u32>(), max_s.parse::<u32>()) {
                let is_hidden = extract_attr(tag, "hidden").as_deref() == Some("1");
                let width_opt = extract_attr(tag, "width").and_then(|s| s.parse::<f64>().ok());
                for c in min_c..=max_c {
                    if is_hidden {
                        sheet.hidden_cols.push(c);
                    }
                    if let Some(w) = width_opt {
                        sheet.col_widths.insert(c, w);
                    }
                }
            }
        }
        col_rest = &col_rest[pos + end + 2..];
    }

    // AutoFilter.
    if let Some(af_pos) = xml.find("<autoFilter ") {
        if let Some(end) = xml[af_pos..].find("/>") {
            let tag = &xml[af_pos..af_pos + end + 2];
            sheet.auto_filter = extract_attr(tag, "ref").map(|s| xml_unescape(&s));
        }
    }

    // Conditional formatting rules.
    let mut cf_rest = xml;
    while let Some(pos) = cf_rest.find("<conditionalFormatting ") {
        let Some(open_end) = cf_rest[pos..].find('>') else { break; };
        let open_tag = &cf_rest[pos..pos + open_end + 1];
        let sqref = extract_attr(open_tag, "sqref").map(|s| xml_unescape(&s)).unwrap_or_default();
        let after = &cf_rest[pos + open_end + 1..];
        let Some(close_pos) = after.find("</conditionalFormatting>") else { break; };
        let cf_body = &after[..close_pos];
        if let Some(rp) = cf_body.find("<cfRule ") {
            if let Some(r_end) = cf_body[rp..].find('>') {
                let r_tag = &cf_body[rp..rp + r_end + 1];
                let r_type = extract_attr(r_tag, "type").unwrap_or_default();
                let operator = if r_type == "containsText" {
                    "containsText".to_owned()
                } else {
                    extract_attr(r_tag, "operator").unwrap_or_else(|| "greaterThan".to_owned())
                };
                let value = extract_attr(r_tag, "text")
                    .map(|s| xml_unescape(&s))
                    .or_else(|| extract_element(&cf_body[rp..], "formula").map(|s| xml_unescape(&s)))
                    .unwrap_or_default();
                let dxf_id = extract_attr(r_tag, "dxfId").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let preset = dxf_presets.get(dxf_id).cloned().unwrap_or_else(|| "green".to_owned());
                sheet.cond_rules.push(SheetCondRule { sqref, operator, value, preset });
            }
        }
        cf_rest = &after[close_pos + "</conditionalFormatting>".len()..];
    }

    // Hidden rows.
    let mut row_rest = xml;
    while let Some(pos) = row_rest.find("<row ") {
        let end = match row_rest[pos..].find('>') {
            Some(e) => e,
            None => break,
        };
        let tag = &row_rest[pos..pos + end + 1];
        if extract_attr(tag, "hidden").as_deref() == Some("1") {
            if let Some(r_s) = extract_attr(tag, "r") {
                if let Ok(r) = r_s.parse::<u32>() {
                    sheet.hidden_rows.push(r);
                }
            }
        }
        row_rest = &row_rest[pos + end + 1..];
    }

    // Merges.
    let mut m_rest = xml;
    while let Some(pos) = m_rest.find("<mergeCell ") {
        let end = match m_rest[pos..].find("/>") {
            Some(e) => e,
            None => break,
        };
        let tag = &m_rest[pos..pos + end + 2];
        if let Some(r) = extract_attr(tag, "ref") {
            sheet.merges.push(r);
        }
        m_rest = &m_rest[pos + end + 2..];
    }

    // Cells.
    let mut c_rest = xml;
    while let Some(pos) = c_rest.find("<c ") {
        let open_end = c_rest[pos..].find('>').ok_or_else(|| PackageError::CorruptXml("unclosed <c>".to_owned()))?;
        let tag = &c_rest[pos..pos + open_end + 1];
        if tag.ends_with("/>") {
            if let Some(r_ref) = extract_attr(tag, "r") {
                if let Ok(a1) = parse_a1_ref(&r_ref) {
                    if let Some(s_attr) =
                        extract_attr(tag, "s").and_then(|s| s.parse::<usize>().ok())
                    {
                        if s_attr > 0 {
                            if let Some(spec) = cell_xfs.get(s_attr) {
                                if !spec.is_default() {
                                    sheet.cell_styles.insert(a1.coord, spec.clone());
                                }
                            }
                        }
                    }
                }
            }
            c_rest = &c_rest[pos + open_end + 1..];
            continue;
        }
        let body_start = pos + open_end + 1;
        let close = c_rest[body_start..].find("</c>").ok_or_else(|| PackageError::CorruptXml("missing </c>".to_owned()))?;
        let body = &c_rest[body_start..body_start + close];

        if let Some(r_ref) = extract_attr(tag, "r") {
            if let Ok(a1) = parse_a1_ref(&r_ref) {
                if let Some(s_attr) = extract_attr(tag, "s").and_then(|s| s.parse::<usize>().ok()) {
                    if s_attr > 0 {
                        if let Some(spec) = cell_xfs.get(s_attr) {
                            if !spec.is_default() {
                                sheet.cell_styles.insert(a1.coord, spec.clone());
                            }
                        }
                    }
                }
                let t_attr = extract_attr(tag, "t");
                let formula = extract_element(body, "f").map(|s| xml_unescape(&s));
                let val = match t_attr.as_deref() {
                    Some("b") => {
                        let v = extract_element(body, "v").unwrap_or_default();
                        CellValue::Bool(v == "1" || v.eq_ignore_ascii_case("true"))
                    }
                    Some("e") => {
                        let v = extract_element(body, "v").unwrap_or_default();
                        parse_error_code(&v)
                            .map(CellValue::Error)
                            .unwrap_or(CellValue::Error(CellError::Value))
                    }
                    Some("s") => {
                        let idx = extract_element(body, "v")
                            .and_then(|v| v.trim().parse::<usize>().ok());
                        match idx.and_then(|i| shared_strings.get(i)) {
                            Some(s) => CellValue::Text(s.clone()),
                            None => CellValue::Error(CellError::Ref),
                        }
                    }
                    Some("inlineStr") => {
                        let v = extract_element(body, "t").map(|s| xml_unescape(&s)).unwrap_or_default();
                        CellValue::Text(v)
                    }
                    Some("str") => {
                        let v = extract_element(body, "v").map(|s| xml_unescape(&s)).unwrap_or_default();
                        CellValue::Text(v)
                    }
                    _ => match extract_element(body, "v") {
                        Some(v) => v.parse::<f64>().map(CellValue::number).unwrap_or(CellValue::Empty),
                        None => CellValue::Empty,
                    },
                };
                sheet.cells.insert(a1.coord, CellEntry { value: val, formula });
            }
        }
        c_rest = &c_rest[body_start + close + 4..];
    }

    Ok(())
}

pub use crate::ooxml_roundtrip::{read_package, write_package};

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = tag.find(&needle)?;
    let rest = &tag[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn extract_element(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after_open = &xml[start + open.len()..];
    let first_ch = after_open.chars().next()?;
    if first_ch != '>' && !first_ch.is_ascii_whitespace() {
        return None;
    }
    let gt = after_open.find('>')?;
    let body = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end = body.find(&close)?;
    Some(body[..end].to_owned())
}

fn build_comments_vml(comments: &[SheetComment]) -> String {
    let mut out = String::from(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\
<o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout>\
<v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\">\
<v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>",
    );
    for (idx, cm) in comments.iter().enumerate() {
        let (row0, col0) = parse_a1_ref(&cm.cell)
            .map(|a| (a.coord.row0().get(), a.coord.col0().get()))
            .unwrap_or((0, 0));
        let shape_id = 1025 + idx;
        let anchor = format!(
            "{}, 15, {}, 10, {}, 31, {}, 9",
            col0 + 1,
            row0,
            col0 + 3,
            row0 + 3
        );
        out.push_str(&format!(
            "<v:shape id=\"_x0000_s{shape_id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:96pt;height:55.5pt;z-index:{};visibility:hidden\" fillcolor=\"infoBackground [80]\" o:insetmode=\"auto\">\
<v:fill color2=\"infoBackground [80]\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/>\
<v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"/></v:textbox>\
<x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row0}</x:Row><x:Column>{col0}</x:Column></x:ClientData></v:shape>",
            idx + 1
        ));
    }
    out.push_str("</xml>");
    out
}

fn build_chart_xml(sheet_name: &str, ch: &SheetChartSpec) -> String {
    let c0 = col_index_to_label(ch.range.start_col.get()).unwrap_or_else(|_| "A".to_owned());
    let c1 = col_index_to_label(ch.range.end_col.get()).unwrap_or_else(|_| "A".to_owned());
    let sh_esc = xml_escape(sheet_name);
    let val_ref = format!(
        "'{sh_esc}'!${c0}${}:${c1}${}",
        ch.range.start_row, ch.range.end_row
    );
    let title_esc = xml_escape(&ch.title);
    let plot_xml = match ch.chart_type {
        1 => format!(
            "<c:lineChart><c:grouping val=\"standard\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        2 => format!(
            "<c:pieChart><c:varyColors val=\"1\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser></c:pieChart>"
        ),
        3 => format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"stacked\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        4 => format!(
            "<c:barChart><c:barDir val=\"bar\"/><c:grouping val=\"clustered\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        5 => format!(
            "<c:areaChart><c:grouping val=\"standard\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:areaChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        6 => format!(
            "<c:doughnutChart><c:varyColors val=\"1\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:holeSize val=\"50\"/></c:doughnutChart>"
        ),
        7 => format!(
            "<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:scatterChart>\
<c:valAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:valAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        _ => format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{title_esc}</c:v></c:tx><c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{title_esc}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>\
<c:plotArea><c:layout/>{plot_xml}</c:plotArea></c:chart></c:chartSpace>"
    )
}

fn parse_dxf_presets(styles_xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = styles_xml;
    while let Some(pos) = rest.find("<dxf>") {
        let Some(end) = rest[pos..].find("</dxf>") else { break; };
        let body = &rest[pos..pos + end];
        let preset = if body.contains("D4F0DF") || body.contains("0D5436") {
            "green"
        } else if body.contains("FFF3C4") || body.contains("6E5200") {
            "yellow"
        } else if body.contains("FBDCDA") || body.contains("8C1D18") {
            "red"
        } else {
            "accent_bold"
        };
        out.push(preset.to_owned());
        rest = &rest[pos + end + 6..];
    }
    out
}

fn parse_comments_xml(xml: &str, sheet: &mut SheetModel) {
    let mut authors = Vec::new();
    let mut a_rest = xml;
    while let Some(pos) = a_rest.find("<author>") {
        let Some(end) = a_rest[pos + 8..].find("</author>") else { break; };
        authors.push(xml_unescape(&a_rest[pos + 8..pos + 8 + end]));
        a_rest = &a_rest[pos + 8 + end + 9..];
    }
    let mut rest = xml;
    while let Some(pos) = rest.find("<comment ") {
        let Some(open_end) = rest[pos..].find('>') else { break; };
        let tag = &rest[pos..pos + open_end + 1];
        let cell = extract_attr(tag, "ref").unwrap_or_default();
        let aid = extract_attr(tag, "authorId").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let author = authors.get(aid).cloned().unwrap_or_else(|| "ClearGrid".to_owned());
        let after = &rest[pos + open_end + 1..];
        let Some(close) = after.find("</comment>") else { break; };
        let body = &after[..close];
        let mut text = String::new();
        let mut t_rest = body;
        while let Some(tp) = t_rest.find("<t") {
            let after_t = &t_rest[tp + 2..];
            let first = after_t.chars().next().unwrap_or(' ');
            if first != '>' && !first.is_ascii_whitespace() {
                t_rest = after_t;
                continue;
            }
            let Some(gt) = after_t.find('>') else { break; };
            let tb = &after_t[gt + 1..];
            let Some(te) = tb.find("</t>") else { break; };
            text.push_str(&xml_unescape(&tb[..te]));
            t_rest = &tb[te + 4..];
        }
        if !cell.is_empty() {
            sheet.comments.push(SheetComment { cell, author, text });
        }
        rest = &after[close + 10..];
    }
}

fn parse_rel_targets(rels_xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = rels_xml;
    while let Some(pos) = rest.find("<Relationship ") {
        let Some(end) = rest[pos..].find("/>") else { break; };
        let tag = &rest[pos..pos + end + 2];
        if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target")) {
            map.insert(id, target);
        }
        rest = &rest[pos + end + 2..];
    }
    map
}

fn parse_drawing_anchors(d_xml: &str) -> Vec<(String, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let mut rest = d_xml;
    while let Some(pos) = rest.find("<xdr:twoCellAnchor") {
        let Some(end) = rest[pos..].find("</xdr:twoCellAnchor>") else { break; };
        let body = &rest[pos..pos + end];
        let rid = body
            .find("<c:chart ")
            .and_then(|cp| extract_attr(&body[cp..], "r:id"));
        if let Some(rid) = rid {
            let from_b = extract_element(body, "xdr:from").unwrap_or_default();
            let to_b = extract_element(body, "xdr:to").unwrap_or_default();
            let fc = extract_element(&from_b, "xdr:col").and_then(|s| s.parse::<f32>().ok()).unwrap_or(4.0);
            let fr = extract_element(&from_b, "xdr:row").and_then(|s| s.parse::<f32>().ok()).unwrap_or(2.0);
            let tc = extract_element(&to_b, "xdr:col").and_then(|s| s.parse::<f32>().ok()).unwrap_or(fc + 4.0);
            let tr = extract_element(&to_b, "xdr:row").and_then(|s| s.parse::<f32>().ok()).unwrap_or(fr + 10.0);
            let pos_x = fc * 74.0;
            let pos_y = fr * 20.0;
            let width = ((tc - fc) * 74.0).max(180.0);
            let height = ((tr - fr) * 20.0).max(130.0);
            out.push((rid, pos_x, pos_y, width, height));
        }
        rest = &rest[pos + end + 20..];
    }
    out
}

fn parse_chart_xml(xml: &str, pos_x: f32, pos_y: f32, width: f32, height: f32) -> Option<SheetChartSpec> {
    let chart_type = if xml.contains("<c:doughnutChart>") {
        6
    } else if xml.contains("<c:areaChart>") {
        5
    } else if xml.contains("<c:scatterChart>") {
        7
    } else if xml.contains("<c:lineChart>") {
        1
    } else if xml.contains("<c:pieChart>") {
        2
    } else if xml.contains("<c:barChart>") {
        if xml.contains("<c:barDir val=\"bar\"") {
            4
        } else if xml.contains("<c:grouping val=\"stacked\"") || xml.contains("<c:grouping val=\"percentStacked\"") {
            3
        } else {
            0
        }
    } else {
        0
    };
    let title = extract_element(xml, "c:title")
        .and_then(|tb| extract_element(&tb, "a:t"))
        .map(|s| xml_unescape(&s))
        .unwrap_or_else(|| "Chart".to_owned());
    let mut range = CellRange1::new(
        Row1::MIN,
        Col1::MIN,
        Row1::new(4).unwrap_or(Row1::MAX),
        Col1::new(2).unwrap_or(Col1::MAX),
    );
    if let Some(f_str) = extract_element(xml, "c:numRef").and_then(|nr| extract_element(&nr, "c:f")) {
        let addr = f_str.rsplit_once('!').map(|(_, a)| a).unwrap_or(&f_str);
        if let Some((a, b)) = addr.split_once(':') {
            let ca = a.replace('$', "");
            let cb = b.replace('$', "");
            if let (Ok(ra), Ok(rb)) = (parse_a1_ref(&ca), parse_a1_ref(&cb)) {
                range = CellRange1::new(ra.coord.row, ra.coord.col, rb.coord.row, rb.coord.col);
            }
        }
    }
    Some(SheetChartSpec {
        title,
        chart_type,
        range,
        pos_x,
        pos_y,
        width,
        height,
    })
}

fn parse_cell_xfs(styles_xml: &str) -> Vec<CellStyleSpec> {
    let mut num_fmts: BTreeMap<u32, String> = BTreeMap::new();
    let mut nf_rest = styles_xml;
    while let Some(pos) = nf_rest.find("<numFmt ") {
        let Some(end) = nf_rest[pos..].find("/>") else { break };
        let tag = &nf_rest[pos..pos + end + 2];
        if let (Some(id_s), Some(code)) = (extract_attr(tag, "numFmtId"), extract_attr(tag, "formatCode")) {
            if let Ok(id) = id_s.parse::<u32>() {
                num_fmts.insert(id, xml_unescape(&code));
            }
        }
        nf_rest = &nf_rest[pos + end + 2..];
    }

    let mut fonts: Vec<(String, u16, bool, bool, bool, bool, String)> = Vec::new();
    if let Some(fs) = styles_xml.find("<fonts") {
        if let Some(fe) = styles_xml[fs..].find("</fonts>") {
            let mut f_rest = &styles_xml[fs..fs + fe];
            while let Some(p) = f_rest.find("<font>") {
                let Some(e) = f_rest[p..].find("</font>") else { break };
                let body = &f_rest[p + 6..p + e];
                let bold = body.contains("<b/>") || body.contains("<b ");
                let italic = body.contains("<i/>") || body.contains("<i ");
                let underline = body.contains("<u/>") || body.contains("<u ");
                let strike = body.contains("<strike/>") || body.contains("<strike ");
                let sz = body
                    .find("<sz ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "val"))
                    .and_then(|v| v.parse::<u16>().ok())
                    .unwrap_or(0);
                let name = body
                    .find("<name ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "val"))
                    .map(|s| xml_unescape(&s))
                    .unwrap_or_default();
                let color = body
                    .find("<color ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "rgb"))
                    .unwrap_or_default();
                fonts.push((name, sz, bold, italic, underline, strike, color));
                f_rest = &f_rest[p + e + 7..];
            }
        }
    }

    let mut borders_parsed: Vec<String> = Vec::new();
    if let Some(bs) = styles_xml.find("<borders") {
        if let Some(be) = styles_xml[bs..].find("</borders>") {
            let section = &styles_xml[bs..bs + be];
            let mut b_rest = section.find('>').map(|gt| &section[gt + 1..]).unwrap_or("");
            while let Some(p) = b_rest.find("<border") {
                let Some(e) = b_rest[p..].find("</border>") else { break };
                let body = &b_rest[p..p + e];
                let bname = parse_border_element_ooxml(body);
                borders_parsed.push(bname);
                b_rest = &b_rest[p + e + 9..];
            }
        }
    }

    let mut fills: Vec<String> = Vec::new();
    if let Some(fls) = styles_xml.find("<fills") {
        if let Some(fle) = styles_xml[fls..].find("</fills>") {
            let mut fl_rest = &styles_xml[fls..fls + fle];
            while let Some(p) = fl_rest.find("<fill>") {
                let Some(e) = fl_rest[p..].find("</fill>") else { break };
                let body = &fl_rest[p + 6..p + e];
                let rgb = body
                    .find("<fgColor ")
                    .and_then(|sp| body[sp..].find("/>").map(|se| &body[sp..sp + se + 2]))
                    .and_then(|t| extract_attr(t, "rgb"))
                    .unwrap_or_default();
                fills.push(rgb);
                fl_rest = &fl_rest[p + e + 7..];
            }
        }
    }

    let mut out = Vec::new();
    let Some(xs) = styles_xml.find("<cellXfs") else { return out };
    let Some(xe) = styles_xml[xs..].find("</cellXfs>") else { return out };
    let mut x_rest = &styles_xml[xs..xs + xe];
    while let Some(p) = x_rest.find("<xf ") {
        let Some(open_end) = x_rest[p..].find('>') else { break };
        let tag = &x_rest[p..p + open_end + 1];
        let (body, next_off) = if tag.ends_with("/>") {
            ("", p + open_end + 1)
        } else if let Some(cl) = x_rest[p + open_end + 1..].find("</xf>") {
            (&x_rest[p + open_end + 1..p + open_end + 1 + cl], p + open_end + 1 + cl + 5)
        } else {
            ("", p + open_end + 1)
        };
        let nf_id = extract_attr(tag, "numFmtId").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let font_id = extract_attr(tag, "fontId").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let fill_id = extract_attr(tag, "fillId").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let border_id = extract_attr(tag, "borderId").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let num_fmt = num_fmts.get(&nf_id).cloned().unwrap_or_default();
        let (font_name, font_size, bold, italic, underline, strikethrough, font_color) = fonts.get(font_id).cloned().unwrap_or_default();
        let fill_color = fills.get(fill_id).cloned().unwrap_or_default();
        let border = borders_parsed.get(border_id).cloned().unwrap_or_default();
        let (mut h_align, mut v_align, mut wrap) = (String::new(), String::new(), false);
        if let Some(ap) = body.find("<alignment ") {
            if let Some(ae) = body[ap..].find("/>") {
                let atag = &body[ap..ap + ae + 2];
                h_align = extract_attr(atag, "horizontal").unwrap_or_default();
                v_align = extract_attr(atag, "vertical").unwrap_or_default();
                wrap = extract_attr(atag, "wrapText").as_deref() == Some("1");
            }
        }
        out.push(CellStyleSpec {
            num_fmt,
            font_name,
            font_size,
            bold,
            italic,
            underline,
            strikethrough,
            border,
            font_color,
            fill_color,
            h_align,
            v_align,
            wrap,
        });
        x_rest = &x_rest[next_off..];
    }
    out
}

pub(crate) fn border_key_to_ooxml(key: &str) -> String {
    let side = |tag: &str, style: &str, color: &str| {
        if style.is_empty() {
            format!("<{tag}/>")
        } else if color.is_empty() {
            format!("<{tag} style=\"{style}\"/>")
        } else {
            let hex = color.trim_start_matches('#');
            let argb = if hex.len() == 6 {
                format!("FF{}", hex.to_ascii_uppercase())
            } else {
                hex.to_ascii_uppercase()
            };
            format!("<{tag} style=\"{style}\"><color rgb=\"{argb}\"/></{tag}>")
        }
    };
    if let Some(spec) = key.strip_prefix("x:") {
        let mut t = ("", "");
        let mut r = ("", "");
        let mut b = ("", "");
        let mut l = ("", "");
        let mut d = ("", "");
        let mut diag_down = false;
        let mut diag_up = false;
        for part in spec.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let (st, col) = match v.split_once('@') {
                Some((s, c)) => (s, c),
                None => (v, ""),
            };
            match k {
                "t" => t = (st, col),
                "r" => r = (st, col),
                "b" => b = (st, col),
                "l" => l = (st, col),
                "dd" => { diag_down = true; d = (st, col); }
                "du" => { diag_up = true; d = (st, col); }
                _ => {}
            }
        }
        let attrs = match (diag_up, diag_down) {
            (true, true) => " diagonalUp=\"1\" diagonalDown=\"1\"",
            (true, false) => " diagonalUp=\"1\"",
            (false, true) => " diagonalDown=\"1\"",
            _ => "",
        };
        return format!(
            "<border{attrs}>{}{}{}{}{}</border>",
            side("left", l.0, l.1),
            side("right", r.0, r.1),
            side("top", t.0, t.1),
            side("bottom", b.0, b.1),
            side("diagonal", d.0, d.1),
        );
    }
    let (t, r, b, l) = match key {
        "all" => ("thin", "thin", "thin", "thin"),
        "thick_box" => ("medium", "medium", "medium", "medium"),
        "top" => ("thin", "", "", ""),
        "bottom" => ("", "", "thin", ""),
        "left" => ("", "", "", "thin"),
        "right" => ("", "thin", "", ""),
        "top_bottom" => ("thin", "", "double", ""),
        s if s.starts_with("e:") => {
            let spec = &s[2..];
            let mut tv = "";
            let mut rv = "";
            let mut bv = "";
            let mut lv = "";
            let bytes = spec.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                match bytes[i] {
                    b't' => tv = "thin",
                    b'T' => tv = "medium",
                    b'r' => rv = "thin",
                    b'R' => rv = "medium",
                    b'b' => {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'd' {
                            bv = "double";
                            i += 1;
                        } else {
                            bv = "thin";
                        }
                    }
                    b'B' => bv = "medium",
                    b'l' => lv = "thin",
                    b'L' => lv = "medium",
                    _ => {}
                }
                i += 1;
            }
            (tv, rv, bv, lv)
        }
        _ => ("", "", "", ""),
    };
    format!(
        "<border>{}{}{}{}<diagonal/></border>",
        side("left", l, ""),
        side("right", r, ""),
        side("top", t, ""),
        side("bottom", b, ""),
    )
}

pub(crate) fn parse_border_element_ooxml(body: &str) -> String {
    let parse_side = |tag: &str| -> (String, String) {
        let open = format!("<{tag}");
        let Some(sp) = body.find(&open) else {
            return (String::new(), String::new());
        };
        let rest = &body[sp + open.len()..];
        let Some(next) = rest.as_bytes().first().copied() else {
            return (String::new(), String::new());
        };
        if next != b' ' && next != b'>' && next != b'/' {
            return (String::new(), String::new());
        }
        let Some(gt) = rest.find('>') else {
            return (String::new(), String::new());
        };
        let attr_part = &rest[..gt];
        let style = extract_attr(attr_part, "style").unwrap_or_default();
        if style.is_empty() || attr_part.ends_with('/') {
            return (style, String::new());
        }
        let close = format!("</{tag}>");
        let inner = rest[gt + 1..]
            .find(&close)
            .map(|ce| &rest[gt + 1..gt + 1 + ce])
            .unwrap_or("");
        let color = if let Some(cp) = inner.find("<color") {
            let crest = &inner[cp..];
            let cend = crest.find('>').unwrap_or(crest.len());
            if let Some(rgb) = extract_attr(&crest[..cend], "rgb") {
                let hex = rgb.trim_start_matches('#');
                if hex.len() == 8 {
                    format!("#{}", &hex[2..])
                } else if hex.len() == 6 {
                    format!("#{hex}")
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        (style, color)
    };
    let (ts, tc) = parse_side("top");
    let (rs, rc) = parse_side("right");
    let (bs, bc) = parse_side("bottom");
    let (ls, lc) = parse_side("left");
    let (ds, dc) = parse_side("diagonal");
    let head = body.find('>').map(|i| &body[..i]).unwrap_or("");
    let diag_down = head.contains("diagonalDown=\"1\"") || head.contains("diagonalDown=\"true\"");
    let diag_up = head.contains("diagonalUp=\"1\"") || head.contains("diagonalUp=\"true\"");
    let is_legacy_style = |s: &str| matches!(s, "" | "none" | "thin" | "medium" | "thick" | "double");
    let has_color = !tc.is_empty() || !rc.is_empty() || !bc.is_empty() || !lc.is_empty() || !dc.is_empty();
    let has_diag = (diag_down || diag_up) && !ds.is_empty();
    let has_ext_style = !is_legacy_style(&ts) || !is_legacy_style(&rs) || !is_legacy_style(&bs) || !is_legacy_style(&ls);
    if has_color || has_diag || has_ext_style {
        let mut parts = Vec::new();
        let push_side = |out: &mut Vec<String>, k: &str, s: &str, c: &str| {
            if !s.is_empty() && s != "none" {
                if c.is_empty() {
                    out.push(format!("{k}={s}"));
                } else {
                    out.push(format!("{k}={s}@{c}"));
                }
            }
        };
        push_side(&mut parts, "t", &ts, &tc);
        push_side(&mut parts, "r", &rs, &rc);
        push_side(&mut parts, "b", &bs, &bc);
        push_side(&mut parts, "l", &ls, &lc);
        if diag_down && !ds.is_empty() && ds != "none" {
            push_side(&mut parts, "dd", &ds, &dc);
        }
        if diag_up && !ds.is_empty() && ds != "none" {
            push_side(&mut parts, "du", &ds, &dc);
        }
        if parts.is_empty() {
            "none".to_owned()
        } else {
            format!("x:{}", parts.join(";"))
        }
    } else {
        border_ooxml_to_key(&ts, &rs, &bs, &ls)
    }
}

fn border_ooxml_to_key(t: &str, r: &str, b: &str, l: &str) -> String {
    let norm = |s: &str| match s {
        "medium" | "thick" => 2u8,
        "double" => 3u8,
        "" | "none" => 0u8,
        _ => 1u8,
    };
    let (tn, rn, bn, ln) = (norm(t), norm(r), norm(b), norm(l));
    match (tn, rn, bn, ln) {
        (0, 0, 0, 0) => "none".to_owned(),
        (1, 1, 1, 1) => "all".to_owned(),
        (2, 2, 2, 2) => "thick_box".to_owned(),
        (1, 0, 0, 0) => "top".to_owned(),
        (0, 0, 1, 0) => "bottom".to_owned(),
        (0, 0, 0, 1) => "left".to_owned(),
        (0, 1, 0, 0) => "right".to_owned(),
        (1, 0, 3, 0) => "top_bottom".to_owned(),
        _ => {
            let mut out = String::from("e:");
            match tn { 1 => out.push('t'), 2 => out.push('T'), _ => {} }
            match rn { 1 => out.push('r'), 2 => out.push('R'), _ => {} }
            match bn { 1 => out.push('b'), 2 => out.push('B'), 3 => out.push_str("bd"), _ => {} }
            match ln { 1 => out.push('l'), 2 => out.push('L'), _ => {} }
            if out.len() == 2 { "none".to_owned() } else { out }
        }
    }
}
