#![forbid(unsafe_code)]

use engine_core::CellValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedCell {
    pub text: String,
    pub color: Option<String>,
}

const NAMED_COLORS: &[&str] = &[
    "Black", "Red", "Green", "Blue", "Yellow", "Magenta", "Cyan", "White",
];

/// Formats a `CellValue` using an ECMA-376 number format string.
pub fn format_value(value: &CellValue, code: &str) -> FormattedCell {
    match value {
        CellValue::Empty => FormattedCell {
            text: String::new(),
            color: None,
        },
        CellValue::Error(e) => FormattedCell {
            text: e.as_str().to_owned(),
            color: None,
        },
        CellValue::Bool(b) => FormattedCell {
            text: if *b { "TRUE" } else { "FALSE" }.to_owned(),
            color: None,
        },
        CellValue::Image(img) => FormattedCell {
            text: img.alt_text.clone(),
            color: None,
        },
        CellValue::Array { values, .. } => values
            .first()
            .map_or_else(
                || FormattedCell {
                    text: String::new(),
                    color: None,
                },
                |v| format_value(v, code),
            ),
        CellValue::Text(s) => format_text_section(s, code),
        CellValue::Number(raw) => {
            let n = if *raw == 0.0 { 0.0 } else { *raw };
            format_number_sections(n, code)
        }
    }
}

fn split_sections(code: &str) -> Vec<String> {
    let mut sections = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            cur.push(c);
            if let Some(next) = chars.next() {
                cur.push(next);
            }
        } else if c == '"' {
            in_quotes = !in_quotes;
            cur.push(c);
        } else if c == ';' && !in_quotes {
            sections.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    sections.push(cur);
    sections
}

fn parse_bracket_meta(section: &str) -> (Option<String>, Option<(String, f64)>, String) {
    let mut color = None;
    let mut cond = None;
    let mut rest = String::new();
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == ']') {
                let inner: String = chars[i + 1..i + 1 + close].iter().collect();
                if let Some(&c_name) = NAMED_COLORS.iter().find(|n| n.eq_ignore_ascii_case(&inner))
                {
                    color = Some(c_name.to_owned());
                    i += close + 2;
                    continue;
                }
                if let Some(parsed_cond) = parse_condition(&inner) {
                    cond = Some(parsed_cond);
                    i += close + 2;
                    continue;
                }
                if let Some(sym) = inner.strip_prefix('$') {
                    let currency = sym.split('-').next().unwrap_or("");
                    rest.push('"');
                    rest.push_str(currency);
                    rest.push('"');
                    i += close + 2;
                    continue;
                }
            }
        }
        rest.push(chars[i]);
        i += 1;
    }
    (color, cond, rest)
}

fn parse_condition(inner: &str) -> Option<(String, f64)> {
    let ops = [">=", "<=", "<>", ">", "<", "="];
    for op in ops {
        if let Some(rhs) = inner.strip_prefix(op) {
            if let Ok(v) = rhs.trim().parse::<f64>() {
                return Some((op.to_owned(), v));
            }
        }
    }
    None
}

fn eval_condition(n: f64, cond: &(String, f64)) -> bool {
    let (op, v) = cond;
    match op.as_str() {
        ">" => n > *v,
        ">=" => n >= *v,
        "<" => n < *v,
        "<=" => n <= *v,
        "=" => (n - *v).abs() <= 1e-12,
        "<>" => (n - *v).abs() > 1e-12,
        _ => false,
    }
}

fn format_text_section(text: &str, code: &str) -> FormattedCell {
    let sections = split_sections(code);
    if sections.len() >= 4 {
        let (color, _, body) = parse_bracket_meta(&sections[3]);
        let mut out = String::new();
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '"' {
                for sc in chars.by_ref() {
                    if sc == '"' {
                        break;
                    }
                    out.push(sc);
                }
            } else if c == '\\' {
                if let Some(nc) = chars.next() {
                    out.push(nc);
                }
            } else if c == '@' {
                out.push_str(text);
            } else {
                out.push(c);
            }
        }
        return FormattedCell { text: out, color };
    }
    FormattedCell {
        text: text.to_owned(),
        color: None,
    }
}

fn format_number_sections(n: f64, code: &str) -> FormattedCell {
    let sections = split_sections(code);
    let parsed: Vec<_> = sections.iter().map(|s| parse_bracket_meta(s)).collect();

    let has_cond = parsed.iter().any(|(_, c, _)| c.is_some());
    let (color, body, prepend_minus) = if has_cond {
        let mut chosen = None;
        for (col, cond, body) in &parsed {
            if let Some(c) = cond {
                if eval_condition(n, c) {
                    chosen = Some((col.clone(), body.clone(), false));
                    break;
                }
            } else {
                chosen = Some((col.clone(), body.clone(), false));
                break;
            }
        }
        chosen.unwrap_or_else(|| (None, "General".to_owned(), n < 0.0))
    } else if parsed.len() == 1 {
        (parsed[0].0.clone(), parsed[0].2.clone(), n < 0.0)
    } else if parsed.len() == 2 {
        if n < 0.0 {
            (parsed[1].0.clone(), parsed[1].2.clone(), false)
        } else {
            (parsed[0].0.clone(), parsed[0].2.clone(), false)
        }
    } else if n > 0.0 {
        (parsed[0].0.clone(), parsed[0].2.clone(), false)
    } else if n < 0.0 {
        (parsed[1].0.clone(), parsed[1].2.clone(), false)
    } else {
        (parsed[2].0.clone(), parsed[2].2.clone(), false)
    };

    let mag = n.abs();
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("General") {
        let mut s = format_general(mag);
        if prepend_minus && mag != 0.0 {
            s.insert(0, '-');
        }
        return FormattedCell { text: s, color };
    }

    if is_date_time_pattern(trimmed) {
        return FormattedCell {
            text: format_date_time(n, trimmed),
            color,
        };
    }

    let formatted = format_numeric_pattern(mag, trimmed);
    let text = if prepend_minus && mag != 0.0 {
        format!("-{formatted}")
    } else {
        formatted
    };
    FormattedCell { text, color }
}

fn format_general(n: f64) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn format_numeric_pattern(mut mag: f64, pattern: &str) -> String {
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut core = String::new();
    let mut saw_digit = false;
    let mut chars = pattern.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '"' {
            let mut lit = String::new();
            for sc in chars.by_ref() {
                if sc == '"' {
                    break;
                }
                lit.push(sc);
            }
            if !saw_digit {
                prefix.push_str(&lit);
            } else {
                suffix.push_str(&lit);
            }
        } else if c == '\\' {
            if let Some(nc) = chars.next() {
                if !saw_digit {
                    prefix.push(nc);
                } else {
                    suffix.push(nc);
                }
            }
        } else if matches!(c, '0' | '#' | '.' | ',' | 'E' | 'e' | '+') {
            if matches!(c, '0' | '#') {
                saw_digit = true;
            }
            core.push(c);
        } else if c == '%' {
            mag *= 100.0;
            suffix.push('%');
        } else if !saw_digit {
            prefix.push(c);
        } else {
            suffix.push(c);
        }
    }

    if core.is_empty() {
        return format!("{prefix}{suffix}");
    }

    // Scientific notation (e.g., 0.00E+00)
    if let Some(e_pos) = core.find(['E', 'e']) {
        let mant_pat = &core[..e_pos];
        let decimals = mant_pat.split('.').nth(1).map_or(0, |f| f.len());
        let sci = format!("{mag:.decimals$E}");
        let (mant, exp) = sci.split_once('E').unwrap_or((&sci, "0"));
        let exp_num = exp.parse::<i32>().unwrap_or(0);
        let sign = if exp_num >= 0 { '+' } else { '-' };
        return format!("{prefix}{mant}E{sign}{:02}{suffix}", exp_num.abs());
    }

    // Trailing comma scaling (`#,##0,` divides by 1000 per comma).
    let mut scale_commas = 0usize;
    let mut core_trimmed = core.as_str();
    while let Some(stripped) = core_trimmed.strip_suffix(',') {
        scale_commas += 1;
        core_trimmed = stripped;
    }
    if scale_commas > 0 {
        mag /= 1000_f64.powi(scale_commas as i32);
    }

    let use_grouping = core_trimmed.contains(',');
    let clean_core: String = core_trimmed.chars().filter(|&c| c != ',').collect();
    let (int_pat, frac_pat) = match clean_core.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (clean_core.as_str(), None),
    };
    let decimals = frac_pat.map_or(0, |f| f.len());
    let min_int_zeros = int_pat.chars().filter(|&c| c == '0').count();

    // Round half away from zero at requested decimal places.
    let factor = 10_f64.powi(decimals as i32);
    let rounded = ((mag * factor) + 0.5).floor() / factor;
    let formatted = format!("{rounded:.decimals$}");
    let (int_s, frac_s) = match formatted.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (formatted.as_str(), None),
    };

    let mut int_padded = int_s.to_owned();
    while int_padded.len() < min_int_zeros {
        int_padded.insert(0, '0');
    }

    let final_int = if use_grouping {
        let mut g = String::with_capacity(int_padded.len() + int_padded.len() / 3);
        for (idx, ch) in int_padded.chars().rev().enumerate() {
            if idx > 0 && idx % 3 == 0 {
                g.push(',');
            }
            g.push(ch);
        }
        g.chars().rev().collect()
    } else {
        int_padded
    };

    let mut out = format!("{prefix}{final_int}");
    if let Some(frac) = frac_s {
        if !frac.is_empty() {
            out.push('.');
            out.push_str(frac);
        }
    }
    out.push_str(&suffix);
    out
}

fn is_date_time_pattern(p: &str) -> bool {
    let lo = p.to_ascii_lowercase();
    lo.contains("yyyy")
        || lo.contains("dd")
        || lo.contains("hh")
        || lo.contains("ss")
        || lo.contains("[h]")
        || lo.contains("[mm]")
}

fn format_date_time(serial: f64, pattern: &str) -> String {
    let total_secs = (serial.max(0.0) * 86_400.0).round() as u64;
    let day_serial = serial.floor() as i64;
    let (y, m, d) = serial_1900_to_civil(day_serial);
    let sec_of_day = total_secs % 86_400;
    let hh = sec_of_day / 3600;
    let mm = (sec_of_day % 3600) / 60;
    let ss = sec_of_day % 60;
    let elapsed_h = total_secs / 3600;

    let mut out = pattern.to_owned();
    out = replace_ci(&out, "[h]", &format!("{elapsed_h}"));
    out = replace_ci(&out, "yyyy", &format!("{y:04}"));
    out = replace_ci(&out, "yy", &format!("{:02}", y % 100));
    out = replace_ci(&out, "dd", &format!("{d:02}"));
    out = replace_ci(&out, "hh", &format!("{hh:02}"));
    out = replace_ci(&out, "ss", &format!("{ss:02}"));
    out = replace_ci(&out, "mm", &format!("{:02}", if pattern.to_ascii_lowercase().contains("h") || pattern.to_ascii_lowercase().contains("s") { mm } else { m as u64 }));
    out
}

fn replace_ci(s: &str, needle_lower: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let bytes = s.as_bytes();
    let nlen = needle_lower.len();
    while i < bytes.len() {
        if i + nlen <= bytes.len() && s[i..i + nlen].eq_ignore_ascii_case(needle_lower) {
            out.push_str(replacement);
            i += nlen;
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn serial_1900_to_civil(serial: i64) -> (i32, u32, u32) {
    if serial == 60 {
        return (1900, 2, 29);
    }
    let adj = if serial > 60 { serial - 1 } else { serial };
    // Epoch 1899-12-31 -> civil days from 1970-01-01
    let z = adj - 25_568 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}
