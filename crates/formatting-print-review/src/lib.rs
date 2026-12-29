#![forbid(unsafe_code)]

//! ClearGrid `formatting-print-review`: number formats, fallback fonts, print layout, protection.

pub mod numfmt;
pub mod print_review;

pub use numfmt::{format_value, format_value_with_date_system, parse_number, FormattedCell};
pub use print_review::{
    can_edit_cell, compute_page_count, expand_header_footer, fallback_font, CellProtection,
    CommentReply, HeaderFooterContext, SheetProtection, ThreadedComment,
};
