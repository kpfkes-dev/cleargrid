#![forbid(unsafe_code)]

//! ClearGrid `xlsx-io`: lossless, security-hardened ECMA-376 `.xlsx`/`.xltx` package I/O.

pub mod agile_decrypt;
pub mod atomic;
pub mod cgrid;
pub mod deflate;
pub mod inflate;
pub mod ooxml;
pub mod security;
pub mod xml_maps_and_agile;
pub mod zip_store;

mod ooxml_roundtrip;

pub use agile_decrypt::{decrypt_agile_xlsx, derive_agile_key, segment_iv, MAX_AGILE_SPIN_COUNT};
pub use atomic::{write_file_atomic, write_file_atomic_in_root, write_file_atomic_stream};
pub use cgrid::{diff_cgrid, export_cgrid, import_cgrid, CgridDiffLine, CgridError, CGRID_HEADER};
pub use deflate::deflate_raw;
pub use inflate::inflate_raw;
pub use ooxml::{
    content_type_for_ext, format_cell_xml, parse_shared_strings_xml, read_package, write_package,
    CellEntry, CellStyleSpec, ChartAnchor, ChartSeriesSpec, PackageKind, SavedSqlQuery,
    SheetChartSpec, SheetComment, SheetCondRule, SheetModel, WorkbookPackage,
};
pub use security::{
    check_zip_bomb, validate_xml_safety, validate_zip_path, xml_escape, xml_unescape, PackageError,
    ZipLimits,
};
pub use xml_maps_and_agile::{
    is_cfb_encrypted_container, parse_agile_encryption_info, parse_xml_maps, AgileEncryptionInfo,
    XmlMapEntry, CFB_MAGIC,
};
pub use zip_store::{crc32, read_zip_store, write_zip_deflate, write_zip_store};
