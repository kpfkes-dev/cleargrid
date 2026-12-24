#![forbid(unsafe_code)]

use engine_core::CellValue;

/// Decodes a 32-bit BIFF8 packed RK number (`[MS-XLS]` §2.5.122).
pub fn decode_rk(raw: u32) -> CellValue {
    let div100 = (raw & 0x01) != 0;
    let is_int = (raw & 0x02) != 0;

    let mut val = if is_int {
        ((raw as i32) >> 2) as f64
    } else {
        let bits = (u64::from(raw & 0xFFFF_FFFC)) << 32;
        f64::from_bits(bits)
    };
    if div100 {
        val /= 100.0;
    }
    CellValue::number(val)
}

/// Reads one BIFF8 record header and payload slice `(record_id, payload, total_consumed)`.
pub fn decode_biff8_record(bytes: &[u8]) -> Option<(u16, &[u8], usize)> {
    if bytes.len() < 4 {
        return None;
    }
    let id = u16::from_le_bytes([bytes[0], bytes[1]]);
    let len = u16::from_le_bytes([bytes[2], bytes[3]]) as usize;
    let end = 4usize.checked_add(len)?;
    let payload = bytes.get(4..end)?;
    Some((id, payload, end))
}

/// Decodes a 1–2 byte XLSB record ID (`[MS-XLSB]` §2.1.4).
pub fn decode_xlsb_id(bytes: &[u8]) -> Option<(u32, usize)> {
    let b0 = *bytes.first()?;
    if (b0 & 0x80) == 0 {
        Some((u32::from(b0), 1))
    } else {
        let b1 = *bytes.get(1)?;
        let id = u32::from(b0 & 0x7F) | (u32::from(b1) << 7);
        Some((id, 2))
    }
}

/// Decodes a 1–4 byte XLSB variable-length record size (`[MS-XLSB]` §2.1.4).
pub fn decode_xlsb_len(bytes: &[u8]) -> Option<(u32, usize)> {
    let mut result = 0u32;
    for i in 0..4 {
        let b = *bytes.get(i)?;
        result |= u32::from(b & 0x7F) << (7 * i);
        if (b & 0x80) == 0 {
            return Some((result, i + 1));
        }
    }
    None
}

/// Maps ISO/IEC 26300 (`.ods`) `office:value-type` and raw string into `CellValue`.
pub fn parse_ods_value(value_type: &str, raw: &str) -> CellValue {
    match value_type {
        "float" | "currency" | "percentage" => raw
            .trim()
            .parse::<f64>()
            .map(CellValue::number)
            .unwrap_or(CellValue::Empty),
        "boolean" => CellValue::Bool(raw.eq_ignore_ascii_case("true") || raw == "1"),
        "string" | "date" => CellValue::Text(raw.to_owned()),
        _ => CellValue::Empty,
    }
}
