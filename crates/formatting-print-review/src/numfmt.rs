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

/// Formats a `CellValue` using an ECMA-376 number format string (1900 date system).
pub fn format_value(value: &CellValue, code: &str) -> FormattedCell {
    format_value_with_date_system(value, code, false)
}

/// Formats a `CellValue` using an ECMA-376 number format string and explicit
/// workbook date system (`date1904 = true` means serial `0` = `1904-01-01`).
pub fn format_value_with_date_system(
    value: &CellValue,
    code: &str,
    date1904: bool,
) -> FormattedCell {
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
        CellValue::Array { values, .. } => values.first().map_or_else(
            || FormattedCell {
                text: String::new(),
                color: None,
            },
            |v| format_value_with_date_system(v, code, date1904),
        ),
        CellValue::Text(s) => format_text_section(s, code),
        CellValue::Number(raw) => {
            let n = if *raw == 0.0 { 0.0 } else { *raw };
            format_number_sections(n, code, date1904)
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

fn format_number_sections(n: f64, code: &str, date1904: bool) -> FormattedCell {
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
            text: format_date_time(n, trimmed, date1904),
            color,
        };
    }

    if let Some(frac_text) = try_format_fraction(mag, trimmed) {
        let text = if prepend_minus && mag != 0.0 && frac_text.trim() != "0" {
            format!("-{frac_text}")
        } else {
            frac_text
        };
        return FormattedCell { text, color };
    }

    let formatted = format_numeric_pattern(mag, trimmed);
    let text = if prepend_minus && mag != 0.0 {
        format!("-{formatted}")
    } else {
        formatted
    };
    FormattedCell { text, color }
}

fn format_sci_15(n: f64) -> String {
    let raw = format!("{:.14E}", n);
    if let Some((mant, exp)) = raw.split_once('E') {
        let mant = mant.trim_end_matches('0').trim_end_matches('.');
        let exp_num = exp.parse::<i32>().unwrap_or(0);
        let sign = if exp_num >= 0 { '+' } else { '-' };
        return format!("{mant}E{sign}{:02}", exp_num.abs());
    }
    raw
}

fn format_general(n: f64) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    if n.abs() >= 1e15 || n.abs() < 1e-9 {
        return format_sci_15(n);
    }
    let rounded = round_significant(n, 15);
    let abs = rounded.abs();
    if abs != 0.0 && (abs >= 1e15 || abs < 1e-9) {
        return format_sci_15(rounded);
    }
    let s = format!("{}", rounded);
    if s == "-0" { "0".to_owned() } else { s }
}

fn round_significant(n: f64, digits: i32) -> f64 {
    if n == 0.0 || !n.is_finite() {
        return n;
    }
    let d = n.abs().log10().floor() as i32;
    let power = digits - 1 - d;
    if power.abs() > 300 {
        return n;
    }
    let factor = 10_f64.powi(power);
    let scaled = n * factor;
    if !scaled.is_finite() {
        return n;
    }
    let rounded = scaled.round() / factor;
    if rounded.is_finite() { rounded } else { n }
}

/// Parses an Excel-style numeric text value accepted by `VALUE()`:
/// optional currency symbol, thousands separators, percent sign, and
/// accounting parentheses for negative values.
pub fn parse_number(text: &str) -> Option<f64> {
    let mut s = text.trim();
    if s.is_empty() {
        return None;
    }
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') {
        negative = true;
        s = s[1..s.len() - 1].trim();
    }
    let mut percent = 0i32;
    while let Some(stripped) = s.strip_suffix('%') {
        percent += 1;
        s = stripped.trim();
    }
    let mut cleaned = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            ',' | ' ' | '\u{00A0}' | '\u{202F}' => {}
            '$' | '€' | '£' | '¥' | '₹' | '₽' => {}
            other => cleaned.push(other),
        }
    }
    if cleaned.is_empty() {
        return None;
    }
    let mut val = cleaned.parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    if negative {
        val = -val.abs();
    }
    if percent > 0 {
        val /= 100_f64.powi(percent);
    }
    Some(val)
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
        } else if matches!(c, '0' | '#' | '?' | '.') {
            if matches!(c, '0' | '#' | '?') {
                saw_digit = true;
            }
            core.push(c);
        } else if c == ',' {
            if !saw_digit {
                // Leading comma before any digit placeholder is a literal comma.
                prefix.push(',');
            } else {
                core.push(',');
            }
        } else if matches!(c, 'E' | 'e' | '+') && saw_digit {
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

    // Split integer and fractional pattern parts while counting scaling commas:
    // - Commas immediately trailing the integer part (right before '.' or end) scale by 1000 each.
    // - Commas immediately trailing the fractional part also scale by 1000 each (e.g., `#,.#,`).
    // - Commas between integer digit placeholders enable thousands grouping.
    let (raw_int, raw_frac, has_dot) = match core.split_once('.') {
        Some((a, b)) => (a, Some(b), true),
        None => (core.as_str(), None, false),
    };

    let mut scale_commas = 0usize;
    let mut int_trimmed = raw_int;
    while let Some(stripped) = int_trimmed.strip_suffix(',') {
        scale_commas += 1;
        int_trimmed = stripped;
    }
    let frac_trimmed = raw_frac.map(|f| {
        let mut s = f;
        while let Some(stripped) = s.strip_suffix(',') {
            scale_commas += 1;
            s = stripped;
        }
        s
    });
    if scale_commas > 0 {
        mag /= 1000_f64.powi(scale_commas as i32);
    }

    let use_grouping = int_trimmed.contains(',');
    let int_placeholders: Vec<char> = int_trimmed
        .chars()
        .filter(|&c| matches!(c, '0' | '#' | '?'))
        .collect();
    let frac_placeholders: Vec<char> = frac_trimmed
        .map(|f| f.chars().filter(|&c| matches!(c, '0' | '#' | '?')).collect())
        .unwrap_or_default();

    let decimals = frac_placeholders.len();

    // Avoid `inf.` overflow and 300+ digit fixed strings for extreme magnitudes.
    let factor = 10_f64.powi(decimals as i32);
    if !mag.is_finite() || mag >= 1e15 || !(mag * factor).is_finite() {
        return format!("{prefix}{}{suffix}", format_general(mag));
    }

    // Round half away from zero at requested decimal places.
    let rounded = ((mag * factor) + 0.5).floor() / factor;
    let formatted = format!("{rounded:.decimals$}");
    let (int_s, frac_s) = match formatted.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (formatted.as_str(), None),
    };

    // Build integer part respecting '0' (zero pad) and '?' (space pad) placeholders.
    let min_int_width = int_placeholders
        .iter()
        .filter(|&&c| matches!(c, '0' | '?'))
        .count();
    let int_digits: Vec<char> = if int_s == "0" && min_int_width == 0 && (has_dot || mag == 0.0) {
        if has_dot { Vec::new() } else { vec!['0'] }
    } else {
        int_s.chars().collect()
    };

    // Align integer placeholders from the right to fill padding ('0' or ' ').
    let mut padded_rev: Vec<char> = Vec::with_capacity(int_digits.len().max(min_int_width));
    let mut dig_rev = int_digits.iter().rev();
    for &ph in int_placeholders.iter().rev() {
        if let Some(&d) = dig_rev.next() {
            padded_rev.push(d);
        } else if ph == '0' {
            padded_rev.push('0');
        } else if ph == '?' {
            padded_rev.push(' ');
        }
    }
    for &d in dig_rev {
        padded_rev.push(d);
    }

    // Apply thousands grouping only between actual digits (not leading spaces).
    let final_int: String = if use_grouping {
        let mut g = Vec::with_capacity(padded_rev.len() + padded_rev.len() / 3);
        let mut digit_count = 0usize;
        for &ch in &padded_rev {
            if ch != ' ' {
                if digit_count > 0 && digit_count % 3 == 0 {
                    g.push(',');
                }
                g.push(ch);
                digit_count += 1;
            } else {
                g.push(' ');
            }
        }
        g.into_iter().rev().collect()
    } else {
        padded_rev.into_iter().rev().collect()
    };

    let mut out = format!("{prefix}{final_int}");
    if has_dot {
        out.push('.');
        if let Some(frac) = frac_s {
            // Trailing '#' zeros are omitted; trailing '?' zeros become spaces.
            let mut out_frac: Vec<char> = frac.chars().collect();
            for i in (0..out_frac.len()).rev() {
                if out_frac[i] != '0' {
                    break;
                }
                match frac_placeholders.get(i).copied() {
                    Some('#') => {
                        out_frac.pop();
                    }
                    Some('?') => {
                        out_frac[i] = ' ';
                    }
                    _ => break,
                }
            }
            for ch in out_frac {
                out.push(ch);
            }
        }
    }
    out.push_str(&suffix);
    out
}

fn try_format_fraction(mag: f64, pattern: &str) -> Option<String> {
    if !mag.is_finite() {
        return None;
    }
    // Locate a '/' outside quotes and backslash escapes.
    let chars: Vec<char> = pattern.chars().collect();
    let mut in_quotes = false;
    let mut slash_idx = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == '"' {
            in_quotes = !in_quotes;
        } else if c == '/' && !in_quotes {
            slash_idx = Some(i);
            break;
        }
        i += 1;
    }
    let slash = slash_idx?;
    let before_slash = &pattern[..pattern.char_indices().nth(slash)?.0];
    let after_slash = &pattern[pattern.char_indices().nth(slash)?.0 + 1..];

    // Check optional integer part separated by whitespace from numerator.
    let (int_pat, sep, num_pat) = if let Some(ws_pos) = before_slash.rfind(|c: char| c.is_whitespace()) {
        let int_p = &before_slash[..ws_pos];
        let after_ws = &before_slash[ws_pos..];
        let num_start = after_ws.find(|c: char| !c.is_whitespace()).unwrap_or(after_ws.len());
        let sep_s = &after_ws[..num_start];
        let num_p = &after_ws[num_start..];
        if int_p.chars().any(|c| matches!(c, '0' | '#' | '?')) {
            (Some(int_p), sep_s, num_p)
        } else {
            (None, "", before_slash.trim_start())
        }
    } else {
        (None, "", before_slash)
    };

    // Strip any trailing literal suffix after denominator placeholders.
    let den_end = after_slash
        .find(|c: char| !matches!(c, '0' | '#' | '?' | '1'..='9'))
        .unwrap_or(after_slash.len());
    let den_pat = &after_slash[..den_end];
    let suffix = &after_slash[den_end..];

    if num_pat.is_empty()
        || den_pat.is_empty()
        || !num_pat.chars().all(|c| matches!(c, '0' | '#' | '?'))
    {
        return None;
    }

    let fixed_den = if den_pat.chars().all(|c| c.is_ascii_digit()) {
        let d = den_pat.parse::<u64>().ok()?;
        if d == 0 {
            return None;
        }
        Some(d)
    } else if den_pat.chars().all(|c| matches!(c, '0' | '#' | '?')) {
        None
    } else {
        return None;
    };

    let max_den: u64 = match fixed_den {
        Some(d) => d,
        None => {
            let digits = den_pat.len().min(6) as u32;
            10_u64.saturating_pow(digits).saturating_sub(1).max(1)
        }
    };

    let best_frac = |value: f64| -> (u64, u64) {
        if let Some(d) = fixed_den {
            let n = (value * d as f64).round() as u64;
            return (n, d);
        }
        let mut best_n = 0u64;
        let mut best_d = 1u64;
        let mut best_err = f64::INFINITY;
        for d in 1..=max_den {
            let n = (value * d as f64).round() as u64;
            let err = (value - n as f64 / d as f64).abs();
            if err < best_err - 1e-12 {
                best_err = err;
                best_n = n;
                best_d = d;
                if best_err < 1e-12 {
                    break;
                }
            }
        }
        (best_n, best_d)
    };

    let pad_left_pat = |val: u64, pat: &str| -> String {
        let s = val.to_string();
        if s.len() >= pat.len() {
            return s;
        }
        let pad_len = pat.len() - s.len();
        let mut out = String::with_capacity(pat.len());
        for ch in pat.chars().take(pad_len) {
            if ch == '0' {
                out.push('0');
            } else if ch == '?' {
                out.push(' ');
            }
        }
        out.push_str(&s);
        out
    };

    let pad_right_pat = |val: u64, pat: &str| -> String {
        let s = val.to_string();
        if s.len() >= pat.len() || fixed_den.is_some() {
            return s;
        }
        let mut out = s;
        for ch in pat.chars().skip(out.len()) {
            if ch == '?' {
                out.push(' ');
            }
        }
        out
    };

    if let Some(ip) = int_pat {
        let mut whole = mag.floor() as u64;
        let frac = mag - whole as f64;
        let (mut n, d) = best_frac(frac);
        if n >= d {
            whole += n / d;
            n %= d;
        }
        let int_str = if whole == 0 && !ip.contains('0') {
            if ip.contains('?') {
                " ".repeat(ip.len())
            } else {
                String::new()
            }
        } else {
            pad_left_pat(whole, ip)
        };
        if n == 0 {
            if num_pat.contains('0') || den_pat.contains('0') {
                return Some(format!(
                    "{int_str}{sep}{}/{}{suffix}",
                    pad_left_pat(0, num_pat),
                    pad_right_pat(d, den_pat)
                ));
            }
            if num_pat.contains('?') || den_pat.contains('?') {
                let blanks = " ".repeat(sep.len() + num_pat.len() + 1 + den_pat.len());
                return Some(format!("{int_str}{blanks}{suffix}"));
            }
            return Some(format!("{int_str}{suffix}"));
        }
        Some(format!(
            "{int_str}{sep}{}/{}{suffix}",
            pad_left_pat(n, num_pat),
            pad_right_pat(d, den_pat)
        ))
    } else {
        let (n, d) = best_frac(mag);
        Some(format!(
            "{}/{}{suffix}",
            pad_left_pat(n, num_pat),
            pad_right_pat(d, den_pat)
        ))
    }
}

#[derive(Debug, Clone)]
enum DtToken {
    Lit(String),
    Year { len: usize },
    Month { len: usize, is_minute: bool },
    Day { len: usize },
    Hour { len: usize },
    Second { len: usize },
    ElapsedHour { len: usize },
    ElapsedMin { len: usize },
    ElapsedSec { len: usize },
    FracSec { digits: usize },
    AmPm,
    AP { upper: bool },
}

fn is_date_time_pattern(p: &str) -> bool {
    let chars: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|&ch| ch == ']') {
                let inner: String = chars[i + 1..i + 1 + close].iter().collect();
                let lo = inner.to_ascii_lowercase();
                if matches!(lo.as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    return true;
                }
                i += close + 2;
                continue;
            }
        }
        let lc = c.to_ascii_lowercase();
        if matches!(lc, 'y' | 'm' | 'd' | 'h' | 's') {
            return true;
        }
        if lc == 'a' {
            let rest: String = chars[i..].iter().take(5).collect();
            if rest.len() >= 5 && rest[..5].eq_ignore_ascii_case("am/pm") {
                return true;
            }
            if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case("a/p") {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn tokenize_date_time(pattern: &str) -> Vec<DtToken> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens: Vec<DtToken> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            i += 1;
            let mut lit = String::new();
            while i < chars.len() && chars[i] != '"' {
                lit.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            tokens.push(DtToken::Lit(lit));
            continue;
        }
        if c == '\\' {
            if i + 1 < chars.len() {
                tokens.push(DtToken::Lit(chars[i + 1].to_string()));
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if c == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|&ch| ch == ']') {
                let inner: String = chars[i + 1..i + 1 + close].iter().collect();
                let lo = inner.to_ascii_lowercase();
                match lo.as_str() {
                    "h" | "hh" => {
                        tokens.push(DtToken::ElapsedHour { len: lo.len() });
                        i += close + 2;
                        continue;
                    }
                    "m" | "mm" => {
                        tokens.push(DtToken::ElapsedMin { len: lo.len() });
                        i += close + 2;
                        continue;
                    }
                    "s" | "ss" => {
                        tokens.push(DtToken::ElapsedSec { len: lo.len() });
                        i += close + 2;
                        continue;
                    }
                    _ => {}
                }
            }
        }
        let lc = c.to_ascii_lowercase();
        if lc == 'a' {
            if i + 5 <= chars.len() {
                let s5: String = chars[i..i + 5].iter().collect();
                if s5.eq_ignore_ascii_case("am/pm") {
                    tokens.push(DtToken::AmPm);
                    i += 5;
                    continue;
                }
            }
            if i + 3 <= chars.len() {
                let s3: String = chars[i..i + 3].iter().collect();
                if s3.eq_ignore_ascii_case("a/p") {
                    tokens.push(DtToken::AP {
                        upper: c.is_ascii_uppercase(),
                    });
                    i += 3;
                    continue;
                }
            }
        }
        if matches!(lc, 'y' | 'm' | 'd' | 'h' | 's') {
            let start = i;
            while i < chars.len() && chars[i].to_ascii_lowercase() == lc {
                i += 1;
            }
            let len = i - start;
            match lc {
                'y' => tokens.push(DtToken::Year { len }),
                'm' => tokens.push(DtToken::Month {
                    len,
                    is_minute: false,
                }),
                'd' => tokens.push(DtToken::Day { len }),
                'h' => tokens.push(DtToken::Hour { len }),
                's' => tokens.push(DtToken::Second { len }),
                _ => {}
            }
            continue;
        }
        if c == '.' && matches!(tokens.last(), Some(DtToken::Second { .. } | DtToken::ElapsedSec { .. })) {
            let mut j = i + 1;
            while j < chars.len() && chars[j] == '0' {
                j += 1;
            }
            if j > i + 1 {
                tokens.push(DtToken::FracSec {
                    digits: j - (i + 1),
                });
                i = j;
                continue;
            }
        }
        tokens.push(DtToken::Lit(c.to_string()));
        i += 1;
    }

    // Disambiguate `m`/`mm`: minute if preceded by hour token or followed by second token.
    let mut prev_date_tok: Option<usize> = None;
    let is_hour_tok = |t: &DtToken| matches!(t, DtToken::Hour { .. } | DtToken::ElapsedHour { .. });
    let is_sec_tok = |t: &DtToken| matches!(t, DtToken::Second { .. } | DtToken::ElapsedSec { .. });
    let is_dt_tok = |t: &DtToken| !matches!(t, DtToken::Lit(_) | DtToken::FracSec { .. });

    for idx in 0..tokens.len() {
        let is_m12 = matches!(tokens[idx], DtToken::Month { len: 1 | 2, .. });
        if is_m12 {
            let after_hour = prev_date_tok.is_some_and(|p| is_hour_tok(&tokens[p]));
            let before_sec = tokens[idx + 1..]
                .iter()
                .find(|t| is_dt_tok(t))
                .is_some_and(is_sec_tok);
            if after_hour || before_sec {
                if let DtToken::Month { is_minute, .. } = &mut tokens[idx] {
                    *is_minute = true;
                }
            }
        }
        if is_dt_tok(&tokens[idx]) {
            prev_date_tok = Some(idx);
        }
    }

    tokens
}

fn format_date_time(serial: f64, pattern: &str, date1904: bool) -> String {
    const MONTHS_SHORT: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const MONTHS_LONG: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ];
    const DAYS_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const DAYS_LONG: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];

    let tokens = tokenize_date_time(pattern);
    let has_ampm = tokens
        .iter()
        .any(|t| matches!(t, DtToken::AmPm | DtToken::AP { .. }));
    let max_frac = tokens
        .iter()
        .filter_map(|t| match t {
            DtToken::FracSec { digits } => Some(*digits),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .min(6);

    let scale = 10_u64.pow(max_frac as u32);
    let total_ticks = (serial.max(0.0) * 86_400.0 * scale as f64).round() as u128;
    let total_secs = (total_ticks / scale as u128) as u64;
    let frac_ticks = (total_ticks % scale as u128) as u64;

    let day_serial = (total_secs / 86_400) as i64;
    let day_serial_1900 = if date1904 { day_serial + 1462 } else { day_serial };
    let (y, m, d) = serial_1900_to_civil(day_serial_1900);
    let dow = civil_weekday_sun0(y, m, d) as usize;

    let sec_of_day = total_secs % 86_400;
    let hh24 = sec_of_day / 3600;
    let mm = (sec_of_day % 3600) / 60;
    let ss = sec_of_day % 60;
    let is_pm = hh24 >= 12;
    let hh12 = match hh24 % 12 {
        0 => 12,
        v => v,
    };
    let hh_disp = if has_ampm { hh12 } else { hh24 };

    let elapsed_h = total_secs / 3600;
    let elapsed_m = total_secs / 60;

    let mut out = String::new();
    for tok in tokens {
        match tok {
            DtToken::Lit(s) => out.push_str(&s),
            DtToken::Year { len } => {
                if len <= 2 {
                    out.push_str(&format!("{:02}", y.rem_euclid(100)));
                } else {
                    out.push_str(&format!("{y:04}"));
                }
            }
            DtToken::Month { len, is_minute } => {
                if is_minute {
                    if len == 1 {
                        out.push_str(&format!("{mm}"));
                    } else {
                        out.push_str(&format!("{mm:02}"));
                    }
                } else {
                    let mi = (m.saturating_sub(1) as usize).min(11);
                    match len {
                        1 => out.push_str(&format!("{m}")),
                        2 => out.push_str(&format!("{m:02}")),
                        3 => out.push_str(MONTHS_SHORT[mi]),
                        4 => out.push_str(MONTHS_LONG[mi]),
                        _ => {
                            if let Some(ch) = MONTHS_LONG[mi].chars().next() {
                                out.push(ch);
                            }
                        }
                    }
                }
            }
            DtToken::Day { len } => match len {
                1 => out.push_str(&format!("{d}")),
                2 => out.push_str(&format!("{d:02}")),
                3 => out.push_str(DAYS_SHORT[dow]),
                _ => out.push_str(DAYS_LONG[dow]),
            },
            DtToken::Hour { len } => {
                if len == 1 {
                    out.push_str(&format!("{hh_disp}"));
                } else {
                    out.push_str(&format!("{hh_disp:02}"));
                }
            }
            DtToken::Second { len } => {
                if len == 1 {
                    out.push_str(&format!("{ss}"));
                } else {
                    out.push_str(&format!("{ss:02}"));
                }
            }
            DtToken::ElapsedHour { len } => {
                if len <= 1 {
                    out.push_str(&format!("{elapsed_h}"));
                } else {
                    out.push_str(&format!("{elapsed_h:02}"));
                }
            }
            DtToken::ElapsedMin { len } => {
                if len <= 1 {
                    out.push_str(&format!("{elapsed_m}"));
                } else {
                    out.push_str(&format!("{elapsed_m:02}"));
                }
            }
            DtToken::ElapsedSec { len } => {
                if len <= 1 {
                    out.push_str(&format!("{total_secs}"));
                } else {
                    out.push_str(&format!("{total_secs:02}"));
                }
            }
            DtToken::FracSec { digits } => {
                out.push('.');
                let mut f = format!("{frac_ticks:0width$}", width = max_frac);
                if digits <= f.len() {
                    f.truncate(digits);
                } else {
                    while f.len() < digits {
                        f.push('0');
                    }
                }
                out.push_str(&f);
            }
            DtToken::AmPm => out.push_str(if is_pm { "PM" } else { "AM" }),
            DtToken::AP { upper } => {
                let s = match (is_pm, upper) {
                    (false, false) => "a",
                    (false, true) => "A",
                    (true, false) => "p",
                    (true, true) => "P",
                };
                out.push_str(s);
            }
        }
    }
    out
}

/// Day of week (0 = Sunday .. 6 = Saturday) via Sakamoto's algorithm.
fn civil_weekday_sun0(y: i32, m: u32, d: u32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let mi = (m.saturating_sub(1) as usize).min(11);
    (y + y / 4 - y / 100 + y / 400 + T[mi] + d as i32).rem_euclid(7)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extreme_magnitudes_use_scientific_notation_not_inf_or_huge_strings() {
        let a = format_value(&CellValue::Number(1e308), "0.00").text;
        assert_eq!(a, "1E+308");
        assert!(!a.contains("inf"));

        let b = format_value(&CellValue::Number(-1.23e300), "#,##0").text;
        assert_eq!(b, "-1.23E+300");
        assert!(b.len() < 20);

        let c = format_value(&CellValue::Number(1e308), "$#,##0.00").text;
        assert_eq!(c, "$1E+308");
    }
}
