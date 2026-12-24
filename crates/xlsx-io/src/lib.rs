#![forbid(unsafe_code)]

//! ClearGrid `xlsx-io`: lossless, security-hardened ECMA-376 `.xlsx`/`.xltx` package I/O.

pub mod inflate;
pub mod ooxml;
pub mod security;
pub mod zip_store;

pub use inflate::inflate_raw;
pub use ooxml::{
    content_type_for_ext, format_cell_xml, parse_shared_strings_xml, read_package, write_package,
    CellEntry, PackageKind, SheetModel, WorkbookPackage,
};
pub use security::{
    check_zip_bomb, validate_xml_safety, validate_zip_path, xml_escape, xml_unescape, PackageError,
    ZipLimits,
};
pub use zip_store::{crc32, read_zip_store, write_zip_store};
