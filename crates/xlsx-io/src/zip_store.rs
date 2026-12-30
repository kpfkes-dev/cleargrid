#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::deflate::deflate_raw;
use crate::inflate::inflate_raw;
use crate::security::{check_zip_bomb, validate_zip_path, PackageError, ZipLimits};

const LOCAL_FILE_SIG: u32 = 0x0403_4B50;
const CENTRAL_DIR_SIG: u32 = 0x0201_4B50;
const EOCD_SIG: u32 = 0x0605_4B50;

/// Computes standard IEEE 802.3 CRC-32 checksum.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Writes a valid stored (method 0) ZIP archive with CRC-32 checksums and central directory.
pub fn write_zip_store(entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, PackageError> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in entries {
        validate_zip_path(name)?;
        let name_bytes = name.as_bytes();
        let checksum = crc32(data);
        let size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Local file header (30 bytes)
        out.extend_from_slice(&LOCAL_FILE_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method = store
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed size
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header (46 bytes)
        central.extend_from_slice(&CENTRAL_DIR_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method = store
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&checksum.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    let count = entries.len() as u16;
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // disk with cd
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    Ok(out)
}

/// Writes a DEFLATE-compressed (method 8) ZIP archive with CRC-32 checksums and central directory.
pub fn write_zip_deflate(entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, PackageError> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in entries {
        validate_zip_path(name)?;
        let name_bytes = name.as_bytes();
        let checksum = crc32(data);
        let compressed = deflate_raw(data);
        let comp_size = compressed.len() as u32;
        let uncomp_size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Local file header (30 bytes)
        out.extend_from_slice(&LOCAL_FILE_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&8u16.to_le_bytes()); // method = DEFLATE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central directory header (46 bytes)
        central.extend_from_slice(&CENTRAL_DIR_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&8u16.to_le_bytes()); // method = DEFLATE
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&checksum.to_le_bytes());
        central.extend_from_slice(&comp_size.to_le_bytes());
        central.extend_from_slice(&uncomp_size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    let count = entries.len() as u16;
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    Ok(out)
}

/// Reads and validates a stored (method 0) ZIP archive enforcing security limits and CRC-32.
pub fn read_zip_store(bytes: &[u8], limits: &ZipLimits) -> Result<BTreeMap<String, Vec<u8>>, PackageError> {
    let mut eocd_pos = None;
    if bytes.len() >= 22 {
        let min_pos = bytes.len().saturating_sub(22 + 65_535);
        let mut pos = bytes.len() - 22;
        loop {
            if read_u32(bytes, pos)? == EOCD_SIG {
                eocd_pos = Some(pos);
                break;
            }
            if pos == min_pos {
                break;
            }
            pos -= 1;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| PackageError::CorruptZip("missing EOCD".to_owned()))?;
    let total_entries = read_u16(bytes, eocd + 10)? as usize;
    let cd_offset = read_u32(bytes, eocd + 16)? as usize;

    let mut pos = cd_offset;
    let mut out = BTreeMap::new();
    let mut total_uncompressed = 0u64;

    for idx in 0..total_entries {
        if read_u32(bytes, pos)? != CENTRAL_DIR_SIG {
            return Err(PackageError::CorruptZip("invalid central directory signature".to_owned()));
        }
        let method = read_u16(bytes, pos + 10)?;
        let expected_crc = read_u32(bytes, pos + 16)?;
        let comp_size = read_u32(bytes, pos + 20)? as u64;
        let uncomp_size = read_u32(bytes, pos + 24)? as u64;
        let name_len = read_u16(bytes, pos + 28)? as usize;
        let extra_len = read_u16(bytes, pos + 30)? as usize;
        let comment_len = read_u16(bytes, pos + 32)? as usize;
        let local_offset = read_u32(bytes, pos + 42)? as usize;

        let name_start = pos + 46;
        let name_end = name_start.checked_add(name_len).ok_or_else(|| PackageError::CorruptZip("name overflow".to_owned()))?;
        let name_slice = bytes.get(name_start..name_end).ok_or_else(|| PackageError::CorruptZip("truncated name".to_owned()))?;
        let name = std::str::from_utf8(name_slice)
            .map_err(|_| PackageError::CorruptZip("invalid utf8 entry name".to_owned()))?
            .to_owned();

        validate_zip_path(&name)?;
        // Normalize Windows-style backslash separators only after traversal/drive-letter checks pass.
        let name = name.replace('\\', "/");
        check_zip_bomb(comp_size, uncomp_size, idx, total_uncompressed, limits)?;
        if method != 0 && method != 8 {
            return Err(PackageError::UnsupportedCompression(method));
        }

        if read_u32(bytes, local_offset)? != LOCAL_FILE_SIG {
            return Err(PackageError::CorruptZip("invalid local file header".to_owned()));
        }
        let l_name_len = read_u16(bytes, local_offset + 26)? as usize;
        let l_extra_len = read_u16(bytes, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + l_name_len + l_extra_len;
        let data_end = data_start
            .checked_add(comp_size as usize)
            .ok_or_else(|| PackageError::CorruptZip("data overflow".to_owned()))?;
        let raw_slice = bytes
            .get(data_start..data_end)
            .ok_or_else(|| PackageError::CorruptZip("truncated entry data".to_owned()))?;

        let data: Vec<u8> = if method == 0 {
            let actual = raw_slice.len() as u64;
            if actual > limits.max_entry_uncompressed_bytes {
                return Err(PackageError::ZipBomb(format!(
                    "stored entry size {actual} exceeds {}",
                    limits.max_entry_uncompressed_bytes
                )));
            }
            let new_total = total_uncompressed.saturating_add(actual);
            if new_total > limits.max_total_uncompressed_bytes {
                return Err(PackageError::ZipBomb(format!(
                    "total size {new_total} exceeds {}",
                    limits.max_total_uncompressed_bytes
                )));
            }
            raw_slice.to_vec()
        } else {
            let max_out = limits
                .max_entry_uncompressed_bytes
                .min(limits.max_total_uncompressed_bytes.saturating_sub(total_uncompressed))
                as usize;
            let inflated = inflate_raw(raw_slice, max_out)?;
            let actual = inflated.len() as u64;
            check_zip_bomb(comp_size, actual, idx, total_uncompressed, limits)?;
            inflated
        };

        if crc32(&data) != expected_crc {
            return Err(PackageError::CorruptZip(format!("CRC-32 mismatch for {name}")));
        }

        if out.contains_key(&name) {
            return Err(PackageError::CorruptZip(format!(
                "duplicate ZIP entry: {name}"
            )));
        }
        total_uncompressed = total_uncompressed.saturating_add(data.len() as u64);
        out.insert(name, data);
        pos = name_end + extra_len + comment_len;
    }

    Ok(out)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, PackageError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| PackageError::CorruptZip("unexpected EOF reading u16".to_owned()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, PackageError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| PackageError::CorruptZip("unexpected EOF reading u32".to_owned()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
