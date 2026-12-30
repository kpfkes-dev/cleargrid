#![forbid(unsafe_code)]

use engine_core::{CellCoord, CellError, CellValue};

pub const MAX_EXCEL_ROWS: u32 = 1_048_576;
pub const MAX_EXCEL_COLS: u32 = 16_384;

pub fn col_to_letters(mut col: u32) -> String {
    let mut out = String::new();
    col += 1;
    while col > 0 {
        let rem = (col - 1) % 26;
        out.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    out.chars().rev().collect()
}

pub fn letters_to_col(s: &str) -> Option<u32> {
    let mut acc: u32 = 0;
    let mut any = false;
    for ch in s.bytes() {
        let u = ch.to_ascii_uppercase();
        if !u.is_ascii_alphabetic() {
            return None;
        }
        any = true;
        acc = acc.checked_mul(26)?.checked_add((u - b'A' + 1) as u32)?;
    }
    if any && acc > 0 {
        Some(acc - 1)
    } else {
        None
    }
}

pub fn addr_a1(row: u32, col: u32) -> String {
    format!("{}{}", col_to_letters(col), row.saturating_add(1))
}

pub fn parse_a1(token: &str) -> Option<(u32, u32)> {
    let t = token.trim().trim_start_matches('$');
    let mut col_part = String::new();
    let mut row_part = String::new();
    let mut seen_digit = false;
    for ch in t.chars() {
        if ch == '$' {
            continue;
        }
        if ch.is_ascii_alphabetic() && !seen_digit {
            col_part.push(ch);
        } else if ch.is_ascii_digit() {
            seen_digit = true;
            row_part.push(ch);
        } else {
            return None;
        }
    }
    if col_part.is_empty() || row_part.is_empty() {
        return None;
    }
    let col = letters_to_col(&col_part)?;
    let row = row_part.parse::<u32>().ok()?.checked_sub(1)?;
    if row >= MAX_EXCEL_ROWS || col >= MAX_EXCEL_COLS {
        return None;
    }
    Some((row, col))
}

pub fn parse_range(range: &str) -> Option<(u32, u32, u32, u32)> {
    let r = range.trim();
    let r = if let Some(idx) = r.rfind('!') { &r[idx + 1..] } else { r };
    if let Some((a, b)) = r.split_once(':') {
        let (r0, c0) = parse_a1(a)?;
        let (r1, c1) = parse_a1(b)?;
        Some((r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1)))
    } else {
        let (r0, c0) = parse_a1(r)?;
        Some((r0, c0, r0, c0))
    }
}

pub fn range_a1(r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    if r0 == r1 && c0 == c1 {
        addr_a1(r0, c0)
    } else {
        format!("{}:{}", addr_a1(r0, c0), addr_a1(r1, c1))
    }
}

pub fn extract_cell_refs(formula: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if in_str {
            i += 1;
            continue;
        }
        if b == b'$' || b.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'_') {
                i += 1;
            }
            let tok = &formula[start..i];
            if i < bytes.len() && (bytes[i] == b'(' || bytes[i] == b'!') {
                continue;
            }
            if let Some(rc) = parse_a1(tok)
                && !out.contains(&rc) {
                    out.push(rc);
                }
            continue;
        }
        i += 1;
    }
    out
}

pub fn shift_formula_refs(formula: &str, drow: i64, dcol: i64) -> String {
    if !formula.starts_with('=') || (drow == 0 && dcol == 0) {
        return formula.to_owned();
    }
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if in_str {
            let ch = formula[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'$' || b.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'_') {
                i += 1;
            }
            let tok = &formula[start..i];
            let next_ch = bytes.get(i).copied();
            if next_ch == Some(b'(') || next_ch == Some(b'!') {
                out.push_str(tok);
                continue;
            }
            let abs_col = tok.starts_with('$');
            let rest = if abs_col { &tok[1..] } else { tok };
            let col_end = rest.bytes().position(|c| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
            if col_end == 0 || col_end == rest.len() {
                out.push_str(tok);
                continue;
            }
            let col_str = &rest[..col_end];
            let after_col = &rest[col_end..];
            let abs_row = after_col.starts_with('$');
            let row_str = if abs_row { &after_col[1..] } else { after_col };
            if row_str.is_empty() || !row_str.bytes().all(|c| c.is_ascii_digit()) {
                out.push_str(tok);
                continue;
            }
            let (Some(c0), Ok(r1)) = (letters_to_col(col_str), row_str.parse::<i64>()) else {
                out.push_str(tok);
                continue;
            };
            let new_c = if abs_col { c0 as i64 } else { c0 as i64 + dcol };
            let new_r = if abs_row { r1 } else { r1 + drow };
            if new_c < 0 || new_r < 1 {
                out.push_str("#REF!");
            } else {
                if abs_col {
                    out.push('$');
                }
                out.push_str(&col_to_letters(new_c as u32));
                if abs_row {
                    out.push('$');
                }
                out.push_str(&new_r.to_string());
            }
            continue;
        }
        let ch = formula[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[allow(dead_code)]
pub fn format_number_value(v: f64, fmt: &str, custom: &str) -> String {
    format_number_value_with_date_system(v, fmt, custom, false)
}

pub fn format_number_value_with_date_system(
    v: f64,
    fmt: &str,
    custom: &str,
    date1904: bool,
) -> String {
    if !v.is_finite() {
        return "#NUM!".to_owned();
    }
    let v = if v == 0.0 { 0.0 } else { v };
    let mode = if fmt == "custom" && !custom.is_empty() {
        custom
    } else {
        fmt
    };
    match mode {
        "currency" | "$#,##0.00" => {
            if v < 0.0 {
                format!("-${}", format_thousands(-v, 2))
            } else {
                format!("${}", format_thousands(v, 2))
            }
        }
        "$#,##0" => {
            if v < 0.0 {
                format!("-${}", format_thousands(-v, 0))
            } else {
                format!("${}", format_thousands(v, 0))
            }
        }
        "$#,##0;($#,##0)" => {
            if v < 0.0 {
                format!("(${})", format_thousands(-v, 0))
            } else {
                format!("${}", format_thousands(v, 0))
            }
        }
        "accounting" | "_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)" => {
            if v.abs() < 1e-12 {
                "$ -".to_owned()
            } else if v < 0.0 {
                format!("$ ({})", format_thousands(-v, 2))
            } else {
                format!("$ {}", format_thousands(v, 2))
            }
        }
        "percent" | "0%" => format!("{:.0}%", v * 100.0),
        "0.0%" => format!("{:.1}%", v * 100.0),
        "percent1" | "+0.0%;-0.0%;0.0%" => {
            let p = v * 100.0;
            if p > 0.0001 {
                format!("+{:.1}%", p)
            } else {
                format!("{:.1}%", p)
            }
        }
        "percent2" | "0.00%" => format!("{:.2}%", v * 100.0),
        "comma" | "#,##0.00" => format_thousands(v, 2),
        "number0" | "#,##0" | "#,##0;[Red]-#,##0" => format_thousands(v, 0),
        "number2" | "0.00" => format!("{:.2}", v),
        "integer" | "0" => format!("{:.0}", v),
        "scientific" | "0.00E+00" => format!("{:.2E}", v),
        "date" | "short_date" | "d-mmm-yy" => format_serial_date_with_system(v, date1904),
        "m/d/yyyy" => formatting_print_review::numfmt::format_value_with_date_system(
            &engine_core::CellValue::Number(v),
            "m/d/yyyy",
            date1904,
        )
        .text,
        "long_date" | "dddd, mmmm d, yyyy" => format_serial_date_long_with_system(v, date1904),
        "fraction" | "# ?/?" => format_fraction(v),
        "text" | "@" => {
            if (v - v.round()).abs() < 1e-10 && v.abs() < 1e12 {
                format!("{:.0}", v.round())
            } else {
                let s = format!("{:.10}", v);
                s.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        }
        "time" | "hh:mm" => {
            let frac = (v - v.floor()).abs();
            let total_min = (frac * 1440.0).round() as u32;
            format!("{:02}:{:02}", (total_min / 60) % 24, total_min % 60)
        }
        "" | "general" | "General" => {
            if (v - v.round()).abs() < 1e-10 && v.abs() < 1e12 {
                format!("{:.0}", v.round())
            } else {
                let s = format!("{:.10}", v);
                s.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        }
        other => {
            let formatted = formatting_print_review::numfmt::format_value_with_date_system(
                &engine_core::CellValue::Number(v),
                other,
                date1904,
            );
            formatted.text
        }
    }
}

pub fn format_thousands(v: f64, decimals: usize) -> String {
    let neg = v < 0.0;
    let abs = v.abs();
    let raw = format!("{:.*}", decimals, abs);
    let (int_part, frac_part) = raw.split_once('.').unwrap_or((&raw, ""));
    let mut with_commas = String::new();
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let int_fmt: String = with_commas.chars().rev().collect();
    let sign = if neg { "-" } else { "" };
    if decimals > 0 {
        format!("{}{}.{}", sign, int_fmt, frac_part)
    } else {
        format!("{}{}", sign, int_fmt)
    }
}

#[allow(dead_code)]
pub fn format_serial_date(serial: f64) -> String {
    format_serial_date_with_system(serial, false)
}

pub fn format_serial_date_with_system(serial: f64, date1904: bool) -> String {
    let Some((y, m, d, _)) = serial_to_ymd_with_system(serial, date1904) else {
        return "#NUM!".to_owned();
    };
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mon = months.get((m as usize).saturating_sub(1)).copied().unwrap_or("Jan");
    format!("{}-{}-{:02}", d, mon, y.rem_euclid(100))
}

fn serial_to_ymd_with_system(serial: f64, date1904: bool) -> Option<(i64, u64, u64, usize)> {
    const MAX_SERIAL_1900: i64 = 2_958_465; // 9999-12-31
    if !serial.is_finite() {
        return None;
    }
    let floored = serial.floor();
    if floored < 0.0 || floored > MAX_SERIAL_1900 as f64 {
        return None;
    }
    let raw_days = floored as i64;
    let days = if date1904 {
        let d = raw_days.checked_add(1462)?;
        if d > MAX_SERIAL_1900 {
            return None;
        }
        d
    } else {
        if raw_days <= 0 {
            return None;
        }
        raw_days
    };
    // Preserve Excel's fictitious 1900-02-29 leap day at serial 60.
    if days == 60 {
        return Some((1900, 2, 29, 3));
    }
    let adj = if days > 60 { days - 1 } else { days };
    let z = adj + 719468 - 25_568;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    // Excel serial 1 = 1900-01-01 (Monday), day 60 is legacy 1900-02-29
    let weekday = (adj.rem_euclid(7)) as usize; // adj=1 => 1=Monday, 0=Sunday
    Some((y, m, d, weekday))
}

#[allow(dead_code)]
pub fn format_serial_date_long(serial: f64) -> String {
    format_serial_date_long_with_system(serial, false)
}

pub fn format_serial_date_long_with_system(serial: f64, date1904: bool) -> String {
    let Some((y, m, d, wd)) = serial_to_ymd_with_system(serial, date1904) else {
        return "#NUM!".to_owned();
    };
    let days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let months = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let dn = days.get(wd).copied().unwrap_or("Monday");
    let mn = months.get((m as usize).saturating_sub(1)).copied().unwrap_or("January");
    format!("{dn}, {mn} {d}, {y}")
}

pub fn format_fraction(v: f64) -> String {
    if !v.is_finite() {
        return "#NUM!".to_owned();
    }
    let neg = v < 0.0;
    let abs = v.abs();
    let whole = abs.floor() as i64;
    let frac = abs - whole as f64;
    if frac < 1e-6 {
        return if neg { format!("-{whole}") } else { format!("{whole}") };
    }
    let mut best_n = 0i64;
    let mut best_d = 1i64;
    let mut best_err = f64::MAX;
    for d in 1..=99i64 {
        let n = (frac * d as f64).round() as i64;
        if n == 0 || n == d {
            continue;
        }
        let err = (frac - n as f64 / d as f64).abs();
        if err < best_err - 1e-12 {
            best_err = err;
            best_n = n;
            best_d = d;
            if err < 1e-6 {
                break;
            }
        }
    }
    if best_n == 0 {
        return if neg { format!("-{whole}") } else { format!("{whole}") };
    }
    let sign = if neg { "-" } else { "" };
    if whole == 0 {
        format!("{sign}{best_n}/{best_d}")
    } else {
        format!("{sign}{whole} {best_n}/{best_d}")
    }
}

pub fn cell_value_to_string(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            if !n.is_finite() {
                "#NUM!".to_owned()
            } else if (*n - n.round()).abs() < 1e-10 && n.abs() < 1e12 {
                format!("{:.0}", n.round())
            } else {
                format!("{:.10}", n).trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { values, .. } => values
            .first()
            .map(cell_value_to_string)
            .unwrap_or_default(),
        CellValue::Image(img) => img.alt_text.clone(),
    }
}

pub fn parse_raw_to_cell_value(raw: &str) -> CellValue {
    let t = raw.trim();
    if t.is_empty() {
        return CellValue::Empty;
    }
    if t.eq_ignore_ascii_case("TRUE") {
        return CellValue::Bool(true);
    }
    if t.eq_ignore_ascii_case("FALSE") {
        return CellValue::Bool(false);
    }
    if let Some(err) = parse_error(t) {
        return CellValue::Error(err);
    }
    let clean = t.trim_start_matches('$').replace(',', "");
    if let Some(pct) = clean.strip_suffix('%')
        && let Ok(n) = pct.trim().parse::<f64>() {
            return CellValue::Number(n / 100.0);
        }
    if let Ok(n) = clean.parse::<f64>()
        && n.is_finite() {
            return CellValue::Number(if n == 0.0 { 0.0 } else { n });
        }
    CellValue::Text(raw.to_owned())
}

pub fn parse_error(s: &str) -> Option<CellError> {
    match s {
        "#NULL!" => Some(CellError::Null),
        "#DIV/0!" => Some(CellError::Div0),
        "#VALUE!" => Some(CellError::Value),
        "#REF!" => Some(CellError::Ref),
        "#NAME?" => Some(CellError::Name),
        "#NUM!" => Some(CellError::Num),
        "#N/A" => Some(CellError::Na),
        "#SPILL!" => Some(CellError::Spill),
        "#CALC!" => Some(CellError::Calc),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn coord_to_a1(c: CellCoord) -> String {
    addr_a1(c.row0().get(), c.col0().get())
}

pub fn cond_bar_fraction(val: f64, min_v: f64, max_v: f64) -> f32 {
    if !val.is_finite() || !min_v.is_finite() || !max_v.is_finite() {
        return 0.0;
    }
    let span = max_v - min_v;
    if span <= 1e-12 {
        return if val > 0.0 { 1.0 } else { 0.0 };
    }
    ((val - min_v) / span).clamp(0.0, 1.0) as f32
}

#[allow(dead_code)]
pub fn cond_icon_tier(val: f64, min_v: f64, max_v: f64) -> i8 {
    let f = cond_bar_fraction(val, min_v, max_v);
    if f >= 0.66 {
        1
    } else if f >= 0.33 {
        0
    } else {
        -1
    }
}

pub fn locale_display_names(code: &str) -> (&'static str, &'static str) {
    match code {
        "en" => ("English (United States)", "English (US)"),
        "ru" => ("Russian", "Русский"),
        "uk" => ("Ukrainian", "Українська"),
        "de" => ("German", "Deutsch"),
        "fr" => ("French", "Français"),
        "es" => ("Spanish", "Español"),
        "ar" => ("Arabic (RTL)", "العربية"),
        "ja" => ("Japanese", "日本語"),
        "zh" => ("Chinese (Simplified)", "简体中文"),
        _ => ("English (United States)", "English (US)"),
    }
}

pub fn csv_escape(s: &str, sep: char) -> String {
    if s.contains(sep) || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

pub fn parse_delimited(text: &str, sep: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if ch != '\r' {
            field.push(ch);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::parse_delimited;

    #[test]
    fn parse_delimited_strips_leading_utf8_bom() {
        let rows = parse_delimited("\u{feff}Name,Value\nAlice,42\n", ',');
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], "Name");
        assert_eq!(rows[0][1], "Value");
        assert_eq!(rows[1], vec!["Alice", "42"]);

        let plain = parse_delimited("Name,Value\n", ',');
        assert_eq!(plain[0][0], "Name");
    }
}
