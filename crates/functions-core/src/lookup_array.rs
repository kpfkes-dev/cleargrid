#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, as_text, flatten_values, wildcard_match};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    let res = match name {
        "INDEX" => fn_index(args),
        "MATCH" => fn_match(args),
        "VLOOKUP" => fn_vlookup(args),
        "HLOOKUP" => fn_hlookup(args),
        "XLOOKUP" => fn_xlookup(args),
        "XMATCH" => fn_xmatch(args),
        "SEQUENCE" => fn_sequence(args),
        "UNIQUE" => fn_unique(args),
        "SORT" => fn_sort(args),
        "FILTER" => fn_filter(args),
        "TAKE" => fn_take_drop(args, true),
        "DROP" => fn_take_drop(args, false),
        "VSTACK" => fn_vstack(args),
        "HSTACK" => fn_hstack(args),
        "TRANSPOSE" => fn_transpose(args),
        "TOCOL" => fn_tocol_torow(args, true),
        "TOROW" => fn_tocol_torow(args, false),
        "FLATTEN" => fn_flatten(args),
        _ => return None,
    };
    Some(res.unwrap_or_else(CellValue::Error))
}

fn as_matrix(v: &CellValue) -> (usize, usize, Vec<CellValue>) {
    match v {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.clone()),
        other => (1, 1, vec![other.clone()]),
    }
}

fn values_equal_ci(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => (*x - *y).abs() <= 1e-12,
        (CellValue::Bool(x), CellValue::Bool(y)) => x == y,
        (CellValue::Text(pat), CellValue::Text(txt)) => wildcard_match(pat, txt),
        _ => a == b,
    }
}

fn fn_index(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let (rows, cols, values) = as_matrix(&args[0]);
    let r = as_number(&args[1])?.trunc() as usize;
    let c = args.get(2).map_or(Ok(1usize), |v| as_number(v).map(|n| n.trunc() as usize))?;
    if r == 0 || r > rows || c == 0 || c > cols { return Err(CellError::Ref); }
    Ok(values[(r - 1) * cols + (c - 1)].clone())
}

fn fn_match(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let lookup = &args[0];
    let items = flatten_values(&args[1..2]);
    let match_type = args.get(2).map_or(Ok(1), |v| as_number(v).map(|n| n.trunc() as i32))?;
    if match_type == 0 {
        let pos = items.iter().position(|x| values_equal_ci(lookup, x)).ok_or(CellError::Na)?;
        return Ok(CellValue::number((pos + 1) as f64));
    }
    Err(CellError::Na)
}

fn fn_xmatch(args: &[CellValue]) -> Result<CellValue, CellError> {
    fn_match(args)
}

fn fn_vlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let key = &args[0];
    let (rows, cols, values) = as_matrix(&args[1]);
    let col_idx = as_number(&args[2])?.trunc() as usize;
    if col_idx == 0 || col_idx > cols { return Err(CellError::Ref); }
    for r in 0..rows {
        if values_equal_ci(key, &values[r * cols]) {
            return Ok(values[r * cols + (col_idx - 1)].clone());
        }
    }
    Err(CellError::Na)
}

fn fn_hlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let key = &args[0];
    let (rows, cols, values) = as_matrix(&args[1]);
    let row_idx = as_number(&args[2])?.trunc() as usize;
    if row_idx == 0 || row_idx > rows { return Err(CellError::Ref); }
    for c in 0..cols {
        if values_equal_ci(key, &values[c]) {
            return Ok(values[(row_idx - 1) * cols + c].clone());
        }
    }
    Err(CellError::Na)
}

fn fn_xlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 { return Err(CellError::Value); }
    let lookup = &args[0];
    let keys = flatten_values(&args[1..2]);
    let vals = flatten_values(&args[2..3]);
    if let Some(pos) = keys.iter().position(|x| values_equal_ci(lookup, x)) {
        return vals.get(pos).cloned().ok_or(CellError::Ref);
    }
    if let Some(if_not_found) = args.get(3) {
        Ok(if_not_found.clone())
    } else {
        Err(CellError::Na)
    }
}

fn fn_sequence(args: &[CellValue]) -> Result<CellValue, CellError> {
    let rows = args.first().map_or(Ok(1usize), |v| as_number(v).map(|n| n.trunc() as usize))?;
    let cols = args.get(1).map_or(Ok(1usize), |v| as_number(v).map(|n| n.trunc() as usize))?;
    let start = args.get(2).map_or(Ok(1.0), as_number)?;
    let step = args.get(3).map_or(Ok(1.0), as_number)?;
    if rows == 0 || cols == 0 { return Err(CellError::Calc); }
    let mut values = Vec::with_capacity(rows * cols);
    for i in 0..(rows * cols) {
        values.push(CellValue::number(start + step * i as f64));
    }
    CellValue::array(rows, cols, values)
}

fn fn_unique(args: &[CellValue]) -> Result<CellValue, CellError> {
    let items = flatten_values(&args[..1]);
    let mut out: Vec<CellValue> = Vec::new();
    for item in items {
        if !out.iter().any(|existing| existing == &item) {
            out.push(item);
        }
    }
    let rows = out.len();
    CellValue::array(rows, 1, out)
}

fn fn_sort(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut items = flatten_values(&args[..1]);
    let order = args.get(2).map_or(Ok(1), |v| as_number(v).map(|n| n.trunc() as i32))?;
    items.sort_by(|a, b| match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => x.total_cmp(y),
        (CellValue::Text(x), CellValue::Text(y)) => x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase()),
        _ => as_text(a).unwrap_or_default().cmp(&as_text(b).unwrap_or_default()),
    });
    if order < 0 {
        items.reverse();
    }
    let rows = items.len();
    CellValue::array(rows, 1, items)
}

fn fn_filter(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let vals = flatten_values(&args[..1]);
    let inc = flatten_values(&args[1..2]);
    let mut out = Vec::new();
    for (i, v) in vals.into_iter().enumerate() {
        if inc.get(i).and_then(|b| as_bool(b).ok()).unwrap_or(false) {
            out.push(v);
        }
    }
    if out.is_empty() {
        return args.get(2).cloned().ok_or(CellError::Calc);
    }
    let rows = out.len();
    CellValue::array(rows, 1, out)
}

fn fn_take_drop(args: &[CellValue], is_take: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let items = flatten_values(&args[..1]);
    let n = as_number(&args[1])?.trunc() as isize;
    let out: Vec<CellValue> = if is_take {
        if n >= 0 {
            items.into_iter().take(n as usize).collect()
        } else {
            let skip = items.len().saturating_sub((-n) as usize);
            items.into_iter().skip(skip).collect()
        }
    } else if n >= 0 {
        items.into_iter().skip(n as usize).collect()
    } else {
        let keep = items.len().saturating_sub((-n) as usize);
        items.into_iter().take(keep).collect()
    };
    let rows = out.len();
    if rows == 0 { return Err(CellError::Calc); }
    CellValue::array(rows, 1, out)
}

fn fn_vstack(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mut max_cols = 1usize;
    let mats: Vec<_> = args.iter().map(as_matrix).collect();
    for (_, c, _) in &mats {
        max_cols = max_cols.max(*c);
    }
    let total_rows: usize = mats.iter().map(|(r, _, _)| *r).sum();
    let mut out = Vec::with_capacity(total_rows * max_cols);
    for (r, c, vals) in mats {
        for ri in 0..r {
            for ci in 0..max_cols {
                if ci < c {
                    out.push(vals[ri * c + ci].clone());
                } else {
                    out.push(CellValue::Error(CellError::Na));
                }
            }
        }
    }
    CellValue::array(total_rows, max_cols, out)
}

fn fn_hstack(args: &[CellValue]) -> Result<CellValue, CellError> {
    let mats: Vec<_> = args.iter().map(as_matrix).collect();
    let max_rows = mats.iter().map(|(r, _, _)| *r).max().unwrap_or(1);
    let total_cols: usize = mats.iter().map(|(_, c, _)| *c).sum();
    let mut out = Vec::with_capacity(max_rows * total_cols);
    for ri in 0..max_rows {
        for (r, c, vals) in &mats {
            for ci in 0..*c {
                if ri < *r {
                    out.push(vals[ri * *c + ci].clone());
                } else {
                    out.push(CellValue::Error(CellError::Na));
                }
            }
        }
    }
    CellValue::array(max_rows, total_cols, out)
}

fn fn_transpose(args: &[CellValue]) -> Result<CellValue, CellError> {
    let (rows, cols, values) = as_matrix(args.first().ok_or(CellError::Value)?);
    let mut out = Vec::with_capacity(rows * cols);
    for c in 0..cols {
        for r in 0..rows {
            out.push(values[r * cols + c].clone());
        }
    }
    CellValue::array(cols, rows, out)
}

fn fn_tocol_torow(args: &[CellValue], to_col: bool) -> Result<CellValue, CellError> {
    let items = flatten_values(&args[..1]);
    let len = items.len();
    if to_col {
        CellValue::array(len, 1, items)
    } else {
        CellValue::array(1, len, items)
    }
}

fn fn_flatten(args: &[CellValue]) -> Result<CellValue, CellError> {
    let items = flatten_values(args);
    let len = items.len();
    CellValue::array(len, 1, items)
}
