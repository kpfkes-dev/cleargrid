#![forbid(unsafe_code)]

//! WASM plugin ABI validator (header, version, size budget, forbidden host imports).

const WASM_MAGIC: &[u8; 4] = b"\0asm";
const WASM_VERSION_1: &[u8; 4] = &[0x01, 0x00, 0x00, 0x00];
const FORBIDDEN_IMPORTS: &[&[u8]] = &[
    b"wasi_snapshot_preview1",
    b"wasi_unstable",
    b"env_exec",
    b"sock_open",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasmCheck {
    Valid { byte_len: usize },
    InvalidHeader,
    TooLarge { size: usize, limit: usize },
    ForbiddenImport(String),
}

/// Validates a candidate WASM plugin binary against ClearGrid's sandbox ABI rules.
pub fn validate_wasm_plugin_bytes(bytes: &[u8], max_bytes: usize) -> WasmCheck {
    if bytes.len() > max_bytes {
        return WasmCheck::TooLarge {
            size: bytes.len(),
            limit: max_bytes,
        };
    }
    if bytes.len() < 8 || &bytes[0..4] != WASM_MAGIC || &bytes[4..8] != WASM_VERSION_1 {
        return WasmCheck::InvalidHeader;
    }
    for pat in FORBIDDEN_IMPORTS {
        if bytes.windows(pat.len()).any(|w| w == *pat) {
            return WasmCheck::ForbiddenImport(String::from_utf8_lossy(pat).into_owned());
        }
    }
    WasmCheck::Valid {
        byte_len: bytes.len(),
    }
}
