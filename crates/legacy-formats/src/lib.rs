#![forbid(unsafe_code)]

//! ClearGrid `legacy-formats`: CSV/TSV/Fixed-Width, SpreadsheetML 2003, BIFF8, XLSB, ODS primitives.

pub mod binary;
pub mod csv;
pub mod xml2003;

pub use binary::{decode_biff8_record, decode_rk, decode_xlsb_id, decode_xlsb_len, parse_ods_value};
pub use csv::{
    detect_delimiter, detect_encoding, infer_csv_value, parse_csv, parse_csv_line,
    parse_fixed_width, DetectedEncoding,
};
pub use xml2003::{parse_spreadsheetml_2003, Xml2003Sheet};
