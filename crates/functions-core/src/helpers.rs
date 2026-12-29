#![forbid(unsafe_code)]

use engine_core::{normalize_number, CellError, CellValue};

use std::cell::Cell;

thread_local! {
    // Kept as a thread-local test/oracle override for NOW/TODAY/RAND* so standalone
    // `CoreFunctions::call` and live evaluators share deterministic mode without
    // threading a separate mode flag through every worksheet function signature.
    static DETERMINISTIC_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Returns true when deterministic clock/RNG mode is active (tests/oracle).
/// Controlled by `set_deterministic_mode(bool)` or env var `CLEARGRID_DETERMINISTIC=1`.
pub fn is_deterministic_mode() -> bool {
    DETERMINISTIC_OVERRIDE.with(|c| {
        c.get().unwrap_or_else(|| {
            std::env::var("CLEARGRID_DETERMINISTIC")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        })
    })
}

/// Overrides deterministic clock/RNG mode for the current thread (used in tests).
pub fn set_deterministic_mode(enabled: bool) {
    DETERMINISTIC_OVERRIDE.with(|c| c.set(Some(enabled)));
}

pub fn first_error(args: &[CellValue]) -> Option<CellError> {
    for a in args {
        match a {
            CellValue::Error(e) => return Some(*e),
            CellValue::Array { values, .. } => {
                if let Some(e) = first_error(values) {
                    return Some(e);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn as_number(v: &CellValue) -> Result<f64, CellError> {
    match v {
        CellValue::Empty => Ok(0.0),
        CellValue::Number(n) => normalize_number(*n),
        CellValue::Bool(true) => Ok(1.0),
        CellValue::Bool(false) => Ok(0.0),
        CellValue::Text(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| CellError::Value)
            .and_then(normalize_number),
        CellValue::Error(e) => Err(*e),
        CellValue::Array { values, .. } => values.first().map_or(Ok(0.0), as_number),
        CellValue::Image(_) => Err(CellError::Value),
    }
}

pub fn as_bool(v: &CellValue) -> Result<bool, CellError> {
    match v {
        CellValue::Empty => Ok(false),
        CellValue::Bool(b) => Ok(*b),
        CellValue::Number(n) => Ok(*n != 0.0),
        CellValue::Text(s) => {
            if s.eq_ignore_ascii_case("TRUE") {
                Ok(true)
            } else if s.eq_ignore_ascii_case("FALSE") {
                Ok(false)
            } else {
                Err(CellError::Value)
            }
        }
        CellValue::Error(e) => Err(*e),
        CellValue::Array { values, .. } => values.first().map_or(Ok(false), as_bool),
        CellValue::Image(_) => Err(CellError::Value),
    }
}

pub fn as_text(v: &CellValue) -> Result<String, CellError> {
    match v {
        CellValue::Empty => Ok(String::new()),
        CellValue::Text(s) => Ok(s.clone()),
        CellValue::Bool(true) => Ok("TRUE".to_owned()),
        CellValue::Bool(false) => Ok("FALSE".to_owned()),
        CellValue::Number(n) => {
            if *n == 0.0 {
                Ok("0".to_owned())
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                Ok(format!("{}", *n as i64))
            } else {
                Ok(format!("{n}"))
            }
        }
        CellValue::Error(e) => Err(*e),
        CellValue::Array { values, .. } => values.first().map_or(Ok(String::new()), as_text),
        CellValue::Image(img) => Ok(img.alt_text.clone()),
    }
}

pub fn collect_numbers(args: &[CellValue], include_bool_in_direct: bool) -> Result<Vec<f64>, CellError> {
    let mut out = Vec::new();
    for a in args {
        match a {
            CellValue::Error(e) => return Err(*e),
            CellValue::Number(n) => out.push(normalize_number(*n)?),
            CellValue::Bool(b) if include_bool_in_direct => out.push(if *b { 1.0 } else { 0.0 }),
            CellValue::Array { values, .. } => {
                for item in values {
                    match item {
                        CellValue::Error(e) => return Err(*e),
                        CellValue::Number(n) => out.push(normalize_number(*n)?),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

const WIN1252_80_9F: [Option<char>; 32] = [
    Some('\u{20AC}'), // 0x80 €
    None,             // 0x81
    Some('\u{201A}'), // 0x82 ‚
    Some('\u{0192}'), // 0x83 ƒ
    Some('\u{201E}'), // 0x84 „
    Some('\u{2026}'), // 0x85 …
    Some('\u{2020}'), // 0x86 †
    Some('\u{2021}'), // 0x87 ‡
    Some('\u{02C6}'), // 0x88 ˆ
    Some('\u{2030}'), // 0x89 ‰
    Some('\u{0160}'), // 0x8A Š
    Some('\u{2039}'), // 0x8B ‹
    Some('\u{0152}'), // 0x8C Œ
    None,             // 0x8D
    Some('\u{017D}'), // 0x8E Ž
    None,             // 0x8F
    None,             // 0x90
    Some('\u{2018}'), // 0x91 ‘
    Some('\u{2019}'), // 0x92 ’
    Some('\u{201C}'), // 0x93 “
    Some('\u{201D}'), // 0x94 ”
    Some('\u{2022}'), // 0x95 •
    Some('\u{2013}'), // 0x96 –
    Some('\u{2014}'), // 0x97 —
    Some('\u{02DC}'), // 0x98 ˜
    Some('\u{2122}'), // 0x99 ™
    Some('\u{0161}'), // 0x9A š
    Some('\u{203A}'), // 0x9B ›
    Some('\u{0153}'), // 0x9C œ
    None,             // 0x9D
    Some('\u{017E}'), // 0x9E ž
    Some('\u{0178}'), // 0x9F Ÿ
];

/// Maps a Windows-1252 byte (1..=255) to its Unicode character for Excel `CHAR()`.
pub(crate) fn win1252_byte_to_char(byte: u8) -> char {
    if (0x80..=0x9F).contains(&byte) {
        WIN1252_80_9F[(byte - 0x80) as usize].unwrap_or(byte as char)
    } else {
        byte as char
    }
}

/// Maps a Unicode character to its Windows-1252 code (1..=255) for Excel `CODE()`.
/// Falls back to the Unicode scalar value for characters outside Windows-1252.
pub(crate) fn char_to_win1252_code(ch: char) -> u32 {
    if let Some(pos) = WIN1252_80_9F.iter().position(|&c| c == Some(ch)) {
        return 0x80 + pos as u32;
    }
    ch as u32
}

pub fn flatten_values(args: &[CellValue]) -> Vec<CellValue> {
    let mut out = Vec::new();
    for a in args {
        match a {
            CellValue::Array { values, .. } => {
                out.extend(flatten_values(values));
            }
            other => out.push(other.clone()),
        }
    }
    out
}

fn chars_eq_ci(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Unicode-aware case-insensitive text equality (lowercase fold).
pub fn eq_text_ci(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

/// Unicode-aware case-insensitive text ordering.
pub fn cmp_text_ci(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

/// Unicode-aware case-insensitive wildcard match (`*`, `?`, `~` escape), full-string match.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() {
            let pc = p[pi];
            if pc == '*' {
                star_pi = Some(pi);
                star_ti = ti;
                pi += 1;
                continue;
            }
            if pc == '?' {
                pi += 1;
                ti += 1;
                continue;
            }
            let match_ch = if pc == '~' && pi + 1 < p.len() {
                pi += 1;
                p[pi]
            } else {
                pc
            };
            if chars_eq_ci(match_ch, t[ti]) {
                pi += 1;
                ti += 1;
                continue;
            }
        }
        if let Some(sp) = star_pi {
            if star_ti >= t.len() {
                return false;
            }
            star_ti += 1;
            pi = sp + 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Unicode-aware case-insensitive wildcard match anchored at the start of `text`.
/// Returns true when the pattern matches some prefix of `text`.
pub fn wildcard_prefix_match(pattern: &[char], text: &[char]) -> bool {
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;
    loop {
        if pi == pattern.len() {
            return true;
        }
        let pc = pattern[pi];
        if pc == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
            continue;
        }
        if ti < text.len() {
            if pc == '?' {
                pi += 1;
                ti += 1;
                continue;
            }
            let match_ch = if pc == '~' && pi + 1 < pattern.len() {
                pi += 1;
                pattern[pi]
            } else {
                pc
            };
            if chars_eq_ci(match_ch, text[ti]) {
                pi += 1;
                ti += 1;
                continue;
            }
        }
        if let Some(sp) = star_pi {
            if star_ti < text.len() {
                star_ti += 1;
                ti = star_ti;
                pi = sp + 1;
                continue;
            }
        }
        return false;
    }
}

pub fn matches_criteria(val: &CellValue, criteria: &CellValue) -> bool {
    if let CellValue::Number(cn) = criteria {
        return matches!(val, CellValue::Number(vn) if (*vn - *cn).abs() <= 1e-12);
    }
    let crit_str = match as_text(criteria) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let (op, rhs) = if let Some(r) = crit_str.strip_prefix(">=") {
        (">=", r)
    } else if let Some(r) = crit_str.strip_prefix("<=") {
        ("<=", r)
    } else if let Some(r) = crit_str.strip_prefix("<>") {
        ("<>", r)
    } else if let Some(r) = crit_str.strip_prefix('>') {
        (">", r)
    } else if let Some(r) = crit_str.strip_prefix('<') {
        ("<", r)
    } else if let Some(r) = crit_str.strip_prefix('=') {
        ("=", r)
    } else {
        ("eq_wild", crit_str.as_str())
    };

    if let Ok(rhs_num) = rhs.trim().parse::<f64>() {
        if let CellValue::Number(vn) = val {
            return match op {
                ">=" => *vn >= rhs_num,
                "<=" => *vn <= rhs_num,
                ">" => *vn > rhs_num,
                "<" => *vn < rhs_num,
                "<>" => (*vn - rhs_num).abs() > 1e-12,
                "=" | "eq_wild" => (*vn - rhs_num).abs() <= 1e-12,
                _ => false,
            };
        }
    }

    let val_str = as_text(val).unwrap_or_default();
    match op {
        "eq_wild" | "=" => wildcard_match(rhs, &val_str),
        "<>" => !wildcard_match(rhs, &val_str),
        ">" => cmp_text_ci(&val_str, rhs) == std::cmp::Ordering::Greater,
        ">=" => cmp_text_ci(&val_str, rhs) != std::cmp::Ordering::Less,
        "<" => cmp_text_ci(&val_str, rhs) == std::cmp::Ordering::Less,
        "<=" => cmp_text_ci(&val_str, rhs) != std::cmp::Ordering::Greater,
        _ => false,
    }
}
