#![forbid(unsafe_code)]

//! ClearGrid `engine-core`: headless spreadsheet data model, addressing, and command log.

pub mod address;
pub mod error;
pub mod history;
pub mod value;
pub mod workbook;

pub use address::{
    col_index_to_label, col_label_to_index, format_sheet_name, is_valid_sheet_name, parse_a1_ref,
    resolve_r1c1_ref, unescape_sheet_name, A1Ref, CellCoord, CellRange1, Col0, Col1, RangeRef,
    Row0, Row1, SheetRangeRef, MAX_COLS, MAX_ROWS,
};
pub use error::{parse_error_code, CellError};
pub use history::{CommandHistory, HistoryNode, HistoryNodeId};
pub use value::{normalize_number, round_to_15_sig_digits, CellValue, InlineImageRef};
pub use workbook::{
    resolve_table_ref, Command, DateSystem, NamedRange, Sheet, TableDef, Workbook, TILE_COLS,
    TILE_ROWS,
};
