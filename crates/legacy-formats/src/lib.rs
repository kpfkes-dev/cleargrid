#![forbid(unsafe_code)]

//! ClearGrid `legacy-formats`: CSV/TSV/Fixed-Width, SpreadsheetML 2003, BIFF8, XLSB, ODS primitives.

pub mod binary;
pub mod csv;
pub mod sql_sheet;
pub mod xml2003;

pub use binary::{decode_biff8_record, decode_rk, decode_xlsb_id, decode_xlsb_len, parse_ods_value};
pub use csv::{
    detect_delimiter, detect_encoding, infer_csv_value, parse_csv, parse_csv_line,
    parse_csv_strict, parse_fixed_width, CsvError, DetectedEncoding,
};
pub use sql_sheet::{
    execute_sql, execute_sql_with_base_dir, execute_sql_with_tables, execute_sql_workbook,
    is_parquet_magic, is_unc_or_network_path, SqlError, SqlResult, SqlTable,
};
pub use xml2003::{parse_spreadsheetml_2003, Xml2003Sheet};
