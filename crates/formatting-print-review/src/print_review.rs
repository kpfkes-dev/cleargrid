#![forbid(unsafe_code)]

/// Maps proprietary desktop font families to open-source metric-compatible fallbacks.
pub fn fallback_font(font: &str) -> &str {
    if font.eq_ignore_ascii_case("Calibri") {
        "Carlito"
    } else if font.eq_ignore_ascii_case("Cambria") {
        "Caladea"
    } else if font.eq_ignore_ascii_case("Arial") {
        "Liberation Sans"
    } else if font.eq_ignore_ascii_case("Times New Roman") {
        "Liberation Serif"
    } else if font.eq_ignore_ascii_case("Courier New") {
        "Liberation Mono"
    } else {
        font
    }
}

pub struct HeaderFooterContext<'a> {
    pub page: usize,
    pub total_pages: usize,
    pub filename: &'a str,
    pub sheet_name: &'a str,
    pub date_str: &'a str,
}

/// Expands print header/footer tokens (`&P`, `&N`, `&D`, `&F`, `&A`, `&&`).
pub fn expand_header_footer(template: &str, ctx: &HeaderFooterContext<'_>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('P') => out.push_str(&ctx.page.to_string()),
                Some('N') => out.push_str(&ctx.total_pages.to_string()),
                Some('D') => out.push_str(ctx.date_str),
                Some('F') => out.push_str(ctx.filename),
                Some('A') => out.push_str(ctx.sheet_name),
                Some('&') => out.push('&'),
                Some(other) => {
                    out.push('&');
                    out.push(other);
                }
                None => out.push('&'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Computes total printed page count given grid extent, page capacity, and manual breaks.
pub fn compute_page_count(
    total_rows: u32,
    total_cols: u32,
    rows_per_page: u32,
    cols_per_page: u32,
    manual_row_breaks: &[u32],
    manual_col_breaks: &[u32],
) -> u32 {
    if total_rows == 0 || total_cols == 0 || rows_per_page == 0 || cols_per_page == 0 {
        return 0;
    }
    let row_pages = total_rows.div_ceil(rows_per_page) + manual_row_breaks.len() as u32;
    let col_pages = total_cols.div_ceil(cols_per_page) + manual_col_breaks.len() as u32;
    row_pages.saturating_mul(col_pages)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellProtection {
    pub locked: bool,
    pub hidden: bool,
}

impl Default for CellProtection {
    fn default() -> Self {
        Self {
            locked: true,
            hidden: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheetProtection {
    pub enabled: bool,
    pub allow_select_locked: bool,
    pub allow_select_unlocked: bool,
    pub allow_format_cells: bool,
    pub allow_sort: bool,
    pub allow_auto_filter: bool,
}

impl Default for SheetProtection {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_select_locked: true,
            allow_select_unlocked: true,
            allow_format_cells: false,
            allow_sort: false,
            allow_auto_filter: false,
        }
    }
}

pub fn can_edit_cell(sheet: &SheetProtection, cell: &CellProtection) -> bool {
    !sheet.enabled || !cell.locked
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentReply {
    pub author: String,
    pub text: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadedComment {
    pub id: String,
    pub author: String,
    pub text: String,
    pub timestamp: String,
    pub replies: Vec<CommentReply>,
}
