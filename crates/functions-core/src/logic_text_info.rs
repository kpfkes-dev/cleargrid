#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, first_error, flatten_values, wildcard_prefix_match};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    let res = match name {
        // Logical
        "TRUE" => Ok(CellValue::Bool(true)),
        "FALSE" => Ok(CellValue::Bool(false)),
        "HYPERLINK" => {
            let Some(link) = args.first() else {
                return Some(CellValue::Error(CellError::Value));
            };
            if let CellValue::Error(e) = link {
                return Some(CellValue::Error(*e));
            }
            if let Some(friendly) = args.get(1) {
                if let CellValue::Error(e) = friendly {
                    return Some(CellValue::Error(*e));
                }
                Ok(friendly.clone())
            } else {
                Ok(link.clone())
            }
        }
        "IF" => fn_if(args),
        "IFS" => fn_ifs(args),
        "AND" => fn_and_or(args, true),
        "OR" => fn_and_or(args, false),
        "NOT" => Ok(CellValue::Bool(!as_bool(args.first().unwrap_or(&CellValue::Bool(false))).unwrap_or(false))),
        "XOR" => fn_xor(args),
        "IFERROR" => fn_if_error(args, false),
        "IFNA" => fn_if_error(args, true),
        "SWITCH" => fn_switch(args),

        // Info
        "ISBLANK" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Empty) | None))),
        "ISERROR" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Error(_))))),
        "ISERR" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Error(e)) if *e != CellError::Na))),
        "ISNA" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Error(CellError::Na))))),
        "ISLOGICAL" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Bool(_))))),
        "ISNUMBER" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Number(_))))),
        "ISTEXT" => Ok(CellValue::Bool(matches!(args.first(), Some(CellValue::Text(_))))),
        "ISNONTEXT" => Ok(CellValue::Bool(!matches!(args.first(), Some(CellValue::Text(_))))),
        "TYPE" => Ok(CellValue::Number(match args.first() {
            Some(CellValue::Number(_)) | Some(CellValue::Empty) | None => 1.0,
            Some(CellValue::Text(_)) => 2.0,
            Some(CellValue::Bool(_)) => 4.0,
            Some(CellValue::Error(_)) => 16.0,
            Some(CellValue::Array { .. }) => 64.0,
            Some(CellValue::Image(_)) => 128.0,
        })),
        "ERROR.TYPE" => match args.first() {
            Some(CellValue::Error(e)) => Ok(CellValue::Number(match e {
                CellError::Null => 1.0,
                CellError::Div0 => 2.0,
                CellError::Value => 3.0,
                CellError::Ref => 4.0,
                CellError::Name => 5.0,
                CellError::Num => 6.0,
                CellError::Na => 7.0,
                CellError::Spill => 9.0,
                CellError::Calc => 14.0,
            })),
            _ => Err(CellError::Na),
        },
        "N" => Ok(match args.first() {
            Some(CellValue::Number(n)) => CellValue::number(*n),
            Some(CellValue::Bool(true)) => CellValue::Number(1.0),
            Some(CellValue::Error(e)) => CellValue::Error(*e),
            _ => CellValue::Number(0.0),
        }),
        "NA" => Ok(CellValue::Error(CellError::Na)),

        // Text
        "LEN" => fn_len(args),
        "LEFT" => fn_left_right(args, true),
        "RIGHT" => fn_left_right(args, false),
        "MID" => fn_mid(args),
        "LOWER" => unary_text(args, |s| s.to_lowercase()),
        "UPPER" => unary_text(args, |s| s.to_uppercase()),
        "PROPER" => unary_text(args, to_proper),
        "TRIM" => unary_text(args, |s| s.split_whitespace().collect::<Vec<_>>().join(" ")),
        "CLEAN" => unary_text(args, |s| s.chars().filter(|c| !c.is_control()).collect()),
        "CONCAT" | "CONCATENATE" => fn_concat(args),
        "TEXTJOIN" => fn_textjoin(args),
        "FIND" => fn_find_search(args, true),
        "SEARCH" => fn_find_search(args, false),
        "SUBSTITUTE" => fn_substitute(args),
        "REPLACE" => fn_replace(args),
        "REPT" => fn_rept(args),
        "EXACT" => fn_exact(args),
        "VALUE" => fn_value(args),
        "TEXTBEFORE" => fn_text_before_after(args, true),
        "TEXTAFTER" => fn_text_before_after(args, false),
        "TEXTSPLIT" => fn_textsplit(args),
        "CHAR" => fn_char(args),
        "UNICHAR" => fn_unichar(args),
        "CODE" => fn_code_win1252(args),
        "UNICODE" => fn_code(args),
        _ => return None,
    };
    Some(res.unwrap_or_else(CellValue::Error))
}

fn fn_if(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    if matches!(args[0], CellValue::Array { .. }) {
        let refs: Vec<&CellValue> = args.iter().collect();
        let Some((rows, cols)) = calc_graph::broadcast_shape(&refs)? else {
            return Err(CellError::Value);
        };
        let fallback = CellValue::Bool(false);
        let false_branch = args.get(2).unwrap_or(&fallback);
        let mut out = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                let cond_v = calc_graph::broadcast_get(&args[0], r, c);
                match as_bool(&cond_v) {
                    Ok(true) => out.push(calc_graph::broadcast_get(&args[1], r, c)),
                    Ok(false) => out.push(calc_graph::broadcast_get(false_branch, r, c)),
                    Err(e) => out.push(CellValue::Error(e)),
                }
            }
        }
        return CellValue::array(rows, cols, out);
    }
    let cond = as_bool(&args[0])?;
    if cond {
        Ok(args[1].clone())
    } else {
        Ok(args.get(2).cloned().unwrap_or(CellValue::Bool(false)))
    }
}

fn fn_ifs(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut i = 0;
    while i + 1 < args.len() {
        if as_bool(&args[i])? {
            return Ok(args[i + 1].clone());
        }
        i += 2;
    }
    Err(CellError::Na)
}

fn fn_and_or(args: &[CellValue], is_and: bool) -> Result<CellValue, CellError> {
    let mut saw = false;
    // Short-circuit evaluation left-to-right: a decisive value ignores later
    // arguments (including errors), while an error seen before a decisive
    // value propagates.
    for v in flatten_values(args) {
        match v {
            CellValue::Error(e) => return Err(e),
            CellValue::Bool(b) => {
                saw = true;
                if b != is_and {
                    return Ok(CellValue::Bool(b));
                }
            }
            CellValue::Number(n) => {
                saw = true;
                let b = n != 0.0;
                if b != is_and {
                    return Ok(CellValue::Bool(b));
                }
            }
            _ => {}
        }
    }
    if !saw { return Err(CellError::Value); }
    Ok(CellValue::Bool(is_and))
}

fn fn_xor(args: &[CellValue]) -> Result<CellValue, CellError> {
    if let Some(e) = first_error(args) { return Err(e); }
    let mut trues = 0usize;
    let mut saw = false;
    for v in flatten_values(args) {
        if let CellValue::Bool(b) = v {
            saw = true;
            if b { trues += 1; }
        } else if let CellValue::Number(n) = v {
            saw = true;
            if n != 0.0 { trues += 1; }
        }
    }
    if !saw { return Err(CellError::Value); }
    Ok(CellValue::Bool(trues % 2 == 1))
}

fn fn_if_error(args: &[CellValue], na_only: bool) -> Result<CellValue, CellError> {
    let val = args.first().ok_or(CellError::Value)?;
    let fallback = args.get(1).cloned().unwrap_or(CellValue::Empty);
    let matches_err = |v: &CellValue| match v {
        CellValue::Error(e) => !na_only || *e == CellError::Na,
        _ => false,
    };
    if let Some((rows, cols)) = calc_graph::broadcast_shape(&[val, &fallback])? {
        let mut out = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                let lv = calc_graph::broadcast_get(val, r, c);
                if matches_err(&lv) {
                    out.push(calc_graph::broadcast_get(&fallback, r, c));
                } else {
                    out.push(lv);
                }
            }
        }
        return CellValue::array(rows, cols, out).map_err(|_| CellError::Value);
    }
    Ok(if matches_err(val) {
        fallback
    } else {
        val.clone()
    })
}

fn fn_switch(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let expr = &args[0];
    let mut i = 1;
    while i + 1 < args.len() {
        if &args[i] == expr {
            return Ok(args[i + 1].clone());
        }
        i += 2;
    }
    if i < args.len() {
        Ok(args[i].clone())
    } else {
        Err(CellError::Na)
    }
}

fn unary_text(args: &[CellValue], f: fn(&str) -> String) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    Ok(CellValue::Text(f(&s)))
}

fn to_proper(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start_word = true;
    for c in s.chars() {
        if c.is_alphabetic() {
            if start_word {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start_word = false;
        } else {
            out.push(c);
            start_word = true;
        }
    }
    out
}

fn fn_len(args: &[CellValue]) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    Ok(CellValue::number(s.encode_utf16().count() as f64))
}

fn fn_left_right(args: &[CellValue], left: bool) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    let n = if let Some(v) = args.get(1) {
        let raw = as_number(v)?;
        if raw < 0.0 { return Err(CellError::Value); }
        raw.trunc() as usize
    } else {
        1
    };
    let chars: Vec<char> = s.chars().collect();
    if left {
        let mut used = 0usize;
        let mut out = String::new();
        for ch in chars {
            let u = ch.len_utf16();
            if used + u > n {
                break;
            }
            used += u;
            out.push(ch);
        }
        Ok(CellValue::Text(out))
    } else {
        let mut used = 0usize;
        let mut picked: Vec<char> = Vec::new();
        for ch in chars.into_iter().rev() {
            let u = ch.len_utf16();
            if used + u > n {
                break;
            }
            used += u;
            picked.push(ch);
        }
        picked.reverse();
        Ok(CellValue::Text(picked.into_iter().collect()))
    }
}

fn fn_mid(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let s = as_text(&args[0])?;
    let start = as_number(&args[1])?.trunc() as isize;
    let count = as_number(&args[2])?.trunc() as isize;
    if start < 1 || count < 0 { return Err(CellError::Value); }
    let mut pos = 0usize;
    let mut taken = 0usize;
    let mut out = String::new();
    for ch in s.chars() {
        let u = ch.len_utf16();
        if pos >= (start as usize - 1) && taken + u <= count as usize {
            out.push(ch);
            taken += u;
        }
        pos += u;
    }
    Ok(CellValue::Text(out))
}

fn fn_concat(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut out = String::new();
    for v in flatten_values(args) {
        out.push_str(&as_text(&v)?);
    }
    Ok(CellValue::Text(out))
}

fn fn_textjoin(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let delim = as_text(&args[0])?;
    let ignore_empty = as_bool(&args[1])?;
    let mut parts = Vec::new();
    for v in flatten_values(&args[2..]) {
        let s = as_text(&v)?;
        if ignore_empty && s.is_empty() {
            continue;
        }
        parts.push(s);
    }
    Ok(CellValue::Text(parts.join(&delim)))
}

fn fn_find_search(args: &[CellValue], case_sensitive: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let needle = as_text(&args[0])?;
    let haystack = as_text(&args[1])?;
    let start_1 = if let Some(s) = args.get(2) {
        let n = as_number(s)?.trunc() as isize;
        if n < 1 { return Err(CellError::Value); }
        (n - 1) as usize
    } else {
        0
    };
    let h_chars: Vec<char> = haystack.chars().collect();
    if start_1 > h_chars.len() { return Err(CellError::Value); }
    if !case_sensitive {
        // SEARCH: case-insensitive wildcard search (`*`, `?`, `~` escape).
        let p_chars: Vec<char> = needle.chars().collect();
        for i in start_1..=h_chars.len() {
            if wildcard_prefix_match(&p_chars, &h_chars[i..]) {
                return Ok(CellValue::number((i + 1) as f64));
            }
        }
        return Err(CellError::Value);
    }
    let sub: String = h_chars[start_1..].iter().collect();
    match sub.find(&needle) {
        Some(byte_pos) => {
            let char_pos = sub[..byte_pos].chars().count();
            Ok(CellValue::number((start_1 + char_pos + 1) as f64))
        }
        None => Err(CellError::Value),
    }
}

fn fn_substitute(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let text = as_text(&args[0])?;
    let old = as_text(&args[1])?;
    let new = as_text(&args[2])?;
    if old.is_empty() { return Ok(CellValue::Text(text)); }
    if let Some(inst_val) = args.get(3) {
        let inst = as_number(inst_val)?.trunc() as isize;
        if inst < 1 { return Err(CellError::Value); }
        let mut count = 0isize;
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(pos) = rest.find(&old) {
            count += 1;
            out.push_str(&rest[..pos]);
            if count == inst {
                out.push_str(&new);
                out.push_str(&rest[pos + old.len()..]);
                return Ok(CellValue::Text(out));
            }
            out.push_str(&old);
            rest = &rest[pos + old.len()..];
        }
        out.push_str(rest);
        Ok(CellValue::Text(out))
    } else {
        Ok(CellValue::Text(text.replace(&old, &new)))
    }
}

fn fn_replace(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 4 { return Err(CellError::Value); }
    let text = as_text(&args[0])?;
    let start = as_number(&args[1])?.trunc() as isize;
    let num = as_number(&args[2])?.trunc() as isize;
    let new = as_text(&args[3])?;
    if start < 1 || num < 0 { return Err(CellError::Value); }
    let chars: Vec<char> = text.chars().collect();
    let s = ((start - 1) as usize).min(chars.len());
    let e = (s + num as usize).min(chars.len());
    let mut out: String = chars[..s].iter().collect();
    out.push_str(&new);
    out.extend(chars[e..].iter());
    Ok(CellValue::Text(out))
}

fn fn_rept(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let text = as_text(&args[0])?;
    let n_f = as_number(&args[1])?;
    if !n_f.is_finite() || n_f < 0.0 { return Err(CellError::Value); }
    let n_trunc = n_f.trunc();
    if text.is_empty() || n_trunc == 0.0 { return Ok(CellValue::Text(String::new())); }
    let unit_len = text.encode_utf16().count() as u128;
    if n_trunc > 32_767.0 || unit_len.saturating_mul(n_trunc as u128) > 32_767 {
        return Err(CellError::Value);
    }
    Ok(CellValue::Text(text.repeat(n_trunc as usize)))
}

fn fn_exact(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    Ok(CellValue::Bool(as_text(&args[0])? == as_text(&args[1])?))
}

fn fn_value(args: &[CellValue]) -> Result<CellValue, CellError> {
    if let Some(CellValue::Number(n)) = args.first() {
        return Ok(CellValue::number(*n));
    }
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    formatting_print_review::parse_number(&s)
        .map(CellValue::number)
        .ok_or(CellError::Value)
}

fn fn_text_before_after(args: &[CellValue], before: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let text = as_text(&args[0])?;
    let delim = as_text(&args[1])?;
    let instance = if let Some(v) = args.get(2) { as_number(v)?.trunc() as isize } else { 1 };
    if instance == 0 { return Err(CellError::Value); }
    if delim.is_empty() { return Ok(CellValue::Text(if before { String::new() } else { text })); }

    let matches: Vec<usize> = text.match_indices(&delim).map(|(idx, _)| idx).collect();
    let idx = if instance > 0 {
        let i = (instance - 1) as usize;
        *matches.get(i).ok_or(CellError::Na)?
    } else {
        let abs = (-instance) as usize;
        if abs > matches.len() { return Err(CellError::Na); }
        matches[matches.len() - abs]
    };
    if before {
        Ok(CellValue::Text(text[..idx].to_owned()))
    } else {
        Ok(CellValue::Text(text[idx + delim.len()..].to_owned()))
    }
}

fn fn_textsplit(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let text = as_text(&args[0])?;
    let col_delim = as_text(&args[1])?;
    let row_delim = match args.get(2) {
        Some(CellValue::Empty) | None => String::new(),
        Some(v) => as_text(v)?,
    };
    let ignore_empty = match args.get(3) {
        Some(CellValue::Empty) | None => false,
        Some(v) => as_bool(v)?,
    };
    let pad_with = args
        .get(5)
        .cloned()
        .unwrap_or(CellValue::Error(CellError::Na));

    let split_rows: Vec<&str> = if row_delim.is_empty() {
        vec![text.as_str()]
    } else if ignore_empty {
        text.split(&row_delim).filter(|s| !s.is_empty()).collect()
    } else {
        text.split(&row_delim).collect()
    };
    let rows = split_rows.len();
    let mut grid: Vec<Vec<CellValue>> = Vec::with_capacity(rows);
    let mut max_cols = 0usize;
    for rp in split_rows {
        let parts: Vec<&str> = if col_delim.is_empty() {
            vec![rp]
        } else if ignore_empty {
            rp.split(&col_delim).filter(|s| !s.is_empty()).collect()
        } else {
            rp.split(&col_delim).collect()
        };
        let row_vals: Vec<CellValue> = parts
            .into_iter()
            .map(|p| CellValue::Text(p.to_owned()))
            .collect();
        max_cols = max_cols.max(row_vals.len());
        grid.push(row_vals);
    }
    if rows == 0 || max_cols == 0 {
        return Err(CellError::Calc);
    }
    if rows
        .checked_mul(max_cols)
        .map_or(true, |n| n > calc_graph::MAX_ARRAY_CELLS)
    {
        return Err(CellError::Num);
    }
    let mut out = Vec::with_capacity(rows * max_cols);
    for row in grid {
        let len = row.len();
        out.extend(row);
        for _ in len..max_cols {
            out.push(pad_with.clone());
        }
    }
    CellValue::array(rows, max_cols, out)
}

fn fn_char(args: &[CellValue]) -> Result<CellValue, CellError> {
    let raw = as_number(args.first().ok_or(CellError::Value)?)?;
    if !raw.is_finite() {
        return Err(CellError::Value);
    }
    let n = raw.trunc();
    if !(1.0..=255.0).contains(&n) {
        return Err(CellError::Value);
    }
    let ch = crate::helpers::win1252_byte_to_char(n as u8);
    Ok(CellValue::Text(ch.to_string()))
}

fn fn_unichar(args: &[CellValue]) -> Result<CellValue, CellError> {
    let raw = as_number(args.first().ok_or(CellError::Value)?)?;
    if !raw.is_finite() {
        return Err(CellError::Value);
    }
    let n = raw.trunc();
    if !(1.0..=0x10_FFFF as f64).contains(&n) {
        return Err(CellError::Value);
    }
    let ch = char::from_u32(n as u32).ok_or(CellError::Value)?;
    Ok(CellValue::Text(ch.to_string()))
}

fn fn_code_win1252(args: &[CellValue]) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    let ch = s.chars().next().ok_or(CellError::Value)?;
    Ok(CellValue::number(crate::helpers::char_to_win1252_code(ch) as f64))
}

fn fn_code(args: &[CellValue]) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    let ch = s.chars().next().ok_or(CellError::Value)?;
    Ok(CellValue::number(ch as u32 as f64))
}
