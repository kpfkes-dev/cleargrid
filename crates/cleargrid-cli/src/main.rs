#![forbid(unsafe_code)]

use std::io::{self, Read};

use calc_graph::eval_standalone_formula;
use engine_core::{
    col_index_to_label, col_label_to_index, format_sheet_name, parse_a1_ref, parse_error_code,
    resolve_r1c1_ref, CellCoord, CellValue,
};
use formula_parser::{parse_formula, ParseError};
use functions_core::eval_with_core_functions;

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("failed to read stdin");
        std::process::exit(1);
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        println!(
            "{{\"status\":\"ok\",\"engine\":\"cleargrid\",\"version\":\"{}\"}}",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

    let op = extract_json_string(trimmed, "op").unwrap_or_default();
    let out = match op.as_str() {
        "col_index_to_label" => {
            let col = extract_json_u32(trimmed, "col").unwrap_or(0);
            match col_index_to_label(col) {
                Ok(label) => json_text(&label),
                Err(e) => json_error(e.as_str()),
            }
        }
        "col_label_to_index" => {
            let label = extract_json_string(trimmed, "label").unwrap_or_default();
            match col_label_to_index(&label) {
                Ok(idx) => json_number(f64::from(idx)),
                Err(e) => json_error(e.as_str()),
            }
        }
        "parse_a1" => {
            let r = extract_json_string(trimmed, "ref").unwrap_or_default();
            match parse_a1_ref(&r) {
                Ok(a1) => json_text(&a1.format()),
                Err(e) => json_error(e.as_str()),
            }
        }
        "resolve_r1c1" => {
            let r = extract_json_string(trimmed, "ref").unwrap_or_default();
            let orow = extract_json_u32(trimmed, "origin_row").unwrap_or(1);
            let ocol = extract_json_u32(trimmed, "origin_col").unwrap_or(1);
            match CellCoord::new(orow, ocol).and_then(|o| resolve_r1c1_ref(&r, o)) {
                Ok(coord) => json_text(&coord.format_a1()),
                Err(e) => json_error(e.as_str()),
            }
        }
        "format_sheet_name" => {
            let name = extract_json_string(trimmed, "name").unwrap_or_default();
            json_text(&format_sheet_name(&name))
        }
        "parse_error" => {
            let code = extract_json_string(trimmed, "code").unwrap_or_default();
            match parse_error_code(&code) {
                Some(e) => json_error(e.as_str()),
                None => json_text("INVALID"),
            }
        }
        "normalize_number" => {
            let bits = extract_json_string(trimmed, "bits").unwrap_or_default();
            let raw = match bits.as_str() {
                "neg_zero" => -0.0_f64,
                "nan" => f64::NAN,
                "pos_inf" => f64::INFINITY,
                "neg_inf" => f64::NEG_INFINITY,
                "subnormal" => f64::from_bits(1),
                _ => f64::NAN,
            };
            match CellValue::number(raw) {
                CellValue::Number(v) => json_number(v),
                CellValue::Error(e) => json_error(e.as_str()),
                _ => json_error("#NUM!"),
            }
        }
        "parse_sexp" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            match parse_formula(&f) {
                Ok(expr) => json_text(&expr.format_sexp()),
                Err(ParseError::Empty) | Err(ParseError::Syntax(_)) => json_error("SYNTAX"),
                Err(ParseError::InvalidRef(e)) => json_error(e.as_str()),
            }
        }
        "eval_expr" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            match eval_standalone_formula(&f) {
                CellValue::Number(v) => json_number(v),
                CellValue::Text(s) => json_text(&s),
                CellValue::Bool(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
                CellValue::Error(e) => json_error(e.as_str()),
                CellValue::Empty => json_text(""),
                CellValue::Array { .. } => json_error("#VALUE!"),
                CellValue::Image(_) => json_error("#VALUE!"),
            }
        }
        "eval_fn" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            match eval_with_core_functions(&f) {
                CellValue::Number(v) => json_number(v),
                CellValue::Text(s) => json_text(&s),
                CellValue::Bool(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
                CellValue::Error(e) => json_error(e.as_str()),
                CellValue::Empty => json_text(""),
                CellValue::Array { .. } => json_error("#VALUE!"),
                CellValue::Image(_) => json_error("#VALUE!"),
            }
        }
        other => json_error(&format!("UNKNOWN_OP:{other}")),
    };
    println!("{out}");
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn json_text(s: &str) -> String {
    format!("{{\"type\":\"text\",\"value\":\"{}\"}}", json_escape(s))
}

fn json_error(s: &str) -> String {
    format!("{{\"type\":\"error\",\"value\":\"{}\"}}", json_escape(s))
}

fn json_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{{\"type\":\"number\",\"value\":{:.1}}}", n)
    } else {
        format!("{{\"type\":\"number\",\"value\":{n}}}")
    }
}

fn find_key_value_start(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    while let Some(pos) = json[search_from..].find(&needle) {
        let abs = search_from + pos + needle.len();
        let rest = &json[abs..];
        let trimmed = rest.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let offset = abs + (rest.len() - trimmed.len()) + 1 + (after_colon.len() - after_colon.trim_start().len());
            return Some(offset);
        }
        search_from = abs;
    }
    None
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let start = find_key_value_start(json, key)?;
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 1;
            let esc = *bytes.get(i)?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                _ => out.push(esc as char),
            }
            i += 1;
        } else if b == b'"' {
            return Some(out);
        } else {
            let ch = json[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let start = find_key_value_start(json, key)?;
    let rest = &json[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u32>().ok()
}
