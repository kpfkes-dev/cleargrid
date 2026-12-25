#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, first_error, flatten_values};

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
        "IFERROR" => Ok(match args.first() {
            Some(CellValue::Error(_)) => args.get(1).cloned().unwrap_or(CellValue::Empty),
            Some(v) => v.clone(),
            None => return Some(CellValue::Error(CellError::Value)),
        }),
        "IFNA" => Ok(match args.first() {
            Some(CellValue::Error(CellError::Na)) => args.get(1).cloned().unwrap_or(CellValue::Empty),
            Some(v) => v.clone(),
            None => return Some(CellValue::Error(CellError::Value)),
        }),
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
        "UNICHAR" => fn_char(args),
        "CODE" | "UNICODE" => fn_code(args),
        _ => return None,
    };
    Some(res.unwrap_or_else(CellValue::Error))
}

fn fn_if(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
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
    if let Some(e) = first_error(args) { return Err(e); }
    let mut saw = false;
    let mut acc = is_and;
    for v in flatten_values(args) {
        match v {
            CellValue::Bool(b) => {
                saw = true;
                acc = if is_and { acc && b } else { acc || b };
            }
            CellValue::Number(n) => {
                saw = true;
                let b = n != 0.0;
                acc = if is_and { acc && b } else { acc || b };
            }
            _ => {}
        }
    }
    if !saw { return Err(CellError::Value); }
    Ok(CellValue::Bool(acc))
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
    Ok(CellValue::number(s.chars().count() as f64))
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
    let res: String = if left {
        chars.into_iter().take(n).collect()
    } else {
        let start = chars.len().saturating_sub(n);
        chars.into_iter().skip(start).collect()
    };
    Ok(CellValue::Text(res))
}

fn fn_mid(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let s = as_text(&args[0])?;
    let start = as_number(&args[1])?.trunc() as isize;
    let count = as_number(&args[2])?.trunc() as isize;
    if start < 1 || count < 0 { return Err(CellError::Value); }
    let res: String = s.chars().skip((start - 1) as usize).take(count as usize).collect();
    Ok(CellValue::Text(res))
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
    let sub: String = h_chars[start_1..].iter().collect();
    let (h, n) = if case_sensitive {
        (sub, needle)
    } else {
        (sub.to_lowercase(), needle.to_lowercase())
    };
    match h.find(&n) {
        Some(byte_pos) => {
            let char_pos = h[..byte_pos].chars().count();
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
    let n = as_number(&args[1])?.trunc() as isize;
    if n < 0 { return Err(CellError::Value); }
    Ok(CellValue::Text(text.repeat(n as usize)))
}

fn fn_exact(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    Ok(CellValue::Bool(as_text(&args[0])? == as_text(&args[1])?))
}

fn fn_value(args: &[CellValue]) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    s.trim().parse::<f64>().map(CellValue::number).map_err(|_| CellError::Value)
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
    let parts: Vec<CellValue> = text.split(&col_delim).map(|p| CellValue::Text(p.to_owned())).collect();
    let cols = parts.len();
    CellValue::array(1, cols, parts)
}

fn fn_char(args: &[CellValue]) -> Result<CellValue, CellError> {
    let n = as_number(args.first().ok_or(CellError::Value)?)?.trunc() as u32;
    let ch = char::from_u32(n).ok_or(CellError::Value)?;
    Ok(CellValue::Text(ch.to_string()))
}

fn fn_code(args: &[CellValue]) -> Result<CellValue, CellError> {
    let s = as_text(args.first().ok_or(CellError::Value)?)?;
    let ch = s.chars().next().ok_or(CellError::Value)?;
    Ok(CellValue::number(ch as u32 as f64))
}
