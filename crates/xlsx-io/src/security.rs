#![forbid(unsafe_code)]

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageError {
    PathTraversal(String),
    ZipBomb(String),
    XxeForbidden,
    CorruptZip(String),
    CorruptXml(String),
    UnsupportedExt(String),
    UnsupportedCompression(u16),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathTraversal(p) => write!(f, "path traversal blocked: {p}"),
            Self::ZipBomb(msg) => write!(f, "zip-bomb guard triggered: {msg}"),
            Self::XxeForbidden => f.write_str("XXE/DTD declarations are forbidden"),
            Self::CorruptZip(msg) => write!(f, "corrupt zip: {msg}"),
            Self::CorruptXml(msg) => write!(f, "corrupt xml: {msg}"),
            Self::UnsupportedExt(ext) => write!(f, "unsupported extension: {ext}"),
            Self::UnsupportedCompression(m) => write!(f, "unsupported zip compression method: {m}"),
        }
    }
}

impl std::error::Error for PackageError {}

/// Security limits for untrusted archive ingestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipLimits {
    pub max_entries: usize,
    pub max_entry_uncompressed_bytes: u64,
    pub max_total_uncompressed_bytes: u64,
    pub max_compression_ratio: u64,
}

impl Default for ZipLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_entry_uncompressed_bytes: 64 * 1024 * 1024,
            max_total_uncompressed_bytes: 256 * 1024 * 1024,
            max_compression_ratio: 300,
        }
    }
}

/// Rejects ZIP entry paths containing `..` segments, absolute prefixes, drive letters, or `\0`.
pub fn validate_zip_path(path: &str) -> Result<(), PackageError> {
    if path.is_empty() || path.contains('\0') {
        return Err(PackageError::PathTraversal(path.to_owned()));
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(PackageError::PathTraversal(path.to_owned()));
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(PackageError::PathTraversal(path.to_owned()));
    }
    for seg in path.split(['/', '\\']) {
        if seg == ".." {
            return Err(PackageError::PathTraversal(path.to_owned()));
        }
    }
    Ok(())
}

/// Rejects XML payloads containing `<!DOCTYPE` or `<!ENTITY` declarations (XXE protection).
pub fn validate_xml_safety(xml: &str) -> Result<(), PackageError> {
    let upper = xml.to_ascii_uppercase();
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err(PackageError::XxeForbidden);
    }
    Ok(())
}

/// Enforces entry count, per-entry size, total size, and compression ratio guards.
pub fn check_zip_bomb(
    compressed: u64,
    uncompressed: u64,
    entry_index: usize,
    total_so_far: u64,
    limits: &ZipLimits,
) -> Result<(), PackageError> {
    if entry_index >= limits.max_entries {
        return Err(PackageError::ZipBomb(format!(
            "entry count exceeds {}",
            limits.max_entries
        )));
    }
    if uncompressed > limits.max_entry_uncompressed_bytes {
        return Err(PackageError::ZipBomb(format!(
            "entry size {uncompressed} exceeds {}",
            limits.max_entry_uncompressed_bytes
        )));
    }
    let new_total = total_so_far.saturating_add(uncompressed);
    if new_total > limits.max_total_uncompressed_bytes {
        return Err(PackageError::ZipBomb(format!(
            "total size {new_total} exceeds {}",
            limits.max_total_uncompressed_bytes
        )));
    }
    if uncompressed > 0 {
        if compressed == 0 {
            return Err(PackageError::ZipBomb("zero compressed bytes with non-empty output".to_owned()));
        }
        if u128::from(uncompressed) > u128::from(compressed) * u128::from(limits.max_compression_ratio) {
            return Err(PackageError::ZipBomb(format!(
                "compression ratio {}:1 exceeds {}:1",
                uncompressed / compressed,
                limits.max_compression_ratio
            )));
        }
    }
    Ok(())
}

/// Escapes text for safe inclusion inside XML attributes and element bodies,
/// omitting control characters that are illegal in XML 1.0.
pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Unescapes standard XML entities and numeric character references (`&#...;`, `&#x...;`).
pub fn xml_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}
