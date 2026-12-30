#![forbid(unsafe_code)]

use std::cmp::Ordering;

use engine_core::{CellError, CellValue};

use crate::helpers::{as_bool, as_number, cmp_text_ci, eq_text_ci, flatten_values, wildcard_match};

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

fn values_equal_exact(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => (*x - *y).abs() <= 1e-12,
        (CellValue::Bool(x), CellValue::Bool(y)) => x == y,
        (CellValue::Text(x), CellValue::Text(y)) => eq_text_ci(x, y),
        _ => a == b,
    }
}

fn values_equal_wildcard(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => (*x - *y).abs() <= 1e-12,
        (CellValue::Bool(x), CellValue::Bool(y)) => x == y,
        (CellValue::Text(pat), CellValue::Text(txt)) => wildcard_match(pat, txt),
        _ => a == b,
    }
}

fn values_equal_ci(a: &CellValue, b: &CellValue) -> bool {
    values_equal_wildcard(a, b)
}

fn approx_cmp(a: &CellValue, b: &CellValue) -> Option<Ordering> {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => Some(x.total_cmp(y)),
        (CellValue::Text(x), CellValue::Text(y)) => Some(cmp_text_ci(x, y)),
        (CellValue::Bool(x), CellValue::Bool(y)) => Some(x.cmp(y)),
        (CellValue::Empty, CellValue::Empty) => Some(Ordering::Equal),
        _ => None,
    }
}

fn sort_cmp(a: &CellValue, b: &CellValue) -> Ordering {
    fn rank(v: &CellValue) -> u8 {
        match v {
            CellValue::Number(_) => 0,
            CellValue::Text(_) => 1,
            CellValue::Bool(_) => 2,
            CellValue::Error(_) => 3,
            CellValue::Empty => 4,
            _ => 5,
        }
    }
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => x.total_cmp(y),
        (CellValue::Text(x), CellValue::Text(y)) => cmp_text_ci(x, y),
        (CellValue::Bool(x), CellValue::Bool(y)) => x.cmp(y),
        _ => rank(a).cmp(&rank(b)),
    }
}

fn fn_index(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 {
        return Err(CellError::Value);
    }
    let (rows, cols, values) = as_matrix(&args[0]);
    if rows == 0 || cols == 0 {
        return Err(CellError::Ref);
    }
    let r_arg = match &args[1] {
        CellValue::Empty => 0isize,
        v => as_number(v)?.trunc() as isize,
    };
    let has_col = args
        .get(2)
        .map(|v| !matches!(v, CellValue::Empty))
        .unwrap_or(false);
    if r_arg < 0 {
        return Err(CellError::Value);
    }

    if !has_col {
        if r_arg == 0 {
            return CellValue::array(rows, cols, values);
        }
        if cols == 1 {
            let r = r_arg as usize;
            if r > rows {
                return Err(CellError::Ref);
            }
            return Ok(values[(r - 1) * cols].clone());
        }
        if rows == 1 {
            let c = r_arg as usize;
            if c > cols {
                return Err(CellError::Ref);
            }
            return Ok(values[c - 1].clone());
        }
        let r = r_arg as usize;
        if r > rows {
            return Err(CellError::Ref);
        }
        let row_vals = values[(r - 1) * cols..r * cols].to_vec();
        return CellValue::array(1, cols, row_vals);
    }

    let c_arg = as_number(&args[2])?.trunc() as isize;
    if c_arg < 0 {
        return Err(CellError::Value);
    }
    let r = r_arg as usize;
    let c = c_arg as usize;
    if r > rows || c > cols {
        return Err(CellError::Ref);
    }
    if r == 0 && c == 0 {
        return CellValue::array(rows, cols, values);
    }
    if r == 0 {
        if c == 0 || c > cols {
            return Err(CellError::Ref);
        }
        let mut out = Vec::with_capacity(rows);
        for rr in 0..rows {
            out.push(values[rr * cols + (c - 1)].clone());
        }
        return CellValue::array(rows, 1, out);
    }
    if c == 0 {
        let out = values[(r - 1) * cols..r * cols].to_vec();
        return CellValue::array(1, cols, out);
    }
    Ok(values[(r - 1) * cols + (c - 1)].clone())
}

fn fn_match(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 {
        return Err(CellError::Value);
    }
    let lookup = &args[0];
    if let CellValue::Error(e) = lookup {
        return Err(*e);
    }
    if matches!(lookup, CellValue::Array { .. }) {
        return Err(CellError::Na);
    }
    let items = flatten_values(&args[1..2]);
    if items.is_empty() {
        return Err(CellError::Na);
    }
    let match_type = match args.get(2) {
        Some(CellValue::Empty) | None => 1,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    if match_type == 0 {
        let pos = items
            .iter()
            .position(|x| values_equal_ci(lookup, x))
            .ok_or(CellError::Na)?;
        return Ok(CellValue::number((pos + 1) as f64));
    }
    if match_type > 0 {
        let mut found: Option<usize> = None;
        for (i, item) in items.iter().enumerate() {
            if let Some(ord) = approx_cmp(item, lookup)
                && ord != Ordering::Greater {
                    found = Some(i);
                }
        }
        return found
            .map(|i| CellValue::number((i + 1) as f64))
            .ok_or(CellError::Na);
    }
    // match_type < 0: smallest value >= lookup on a descending vector.
    // If the vector is not descending, fall back to the ascending <= rule so
    // unsorted one-dimensional vectors still resolve deterministically.
    let descending = items.windows(2).all(|w| match approx_cmp(&w[0], &w[1]) {
        Some(ord) => ord != Ordering::Less,
        None => true,
    });
    let mut found: Option<usize> = None;
    for (i, item) in items.iter().enumerate() {
        if let Some(ord) = approx_cmp(item, lookup) {
            let ok = if descending {
                ord != Ordering::Less
            } else {
                ord != Ordering::Greater
            };
            if ok {
                found = Some(i);
            }
        }
    }
    found
        .map(|i| CellValue::number((i + 1) as f64))
        .ok_or(CellError::Na)
}

fn fn_xmatch(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 {
        return Err(CellError::Value);
    }
    let lookup = &args[0];
    if let CellValue::Error(e) = lookup {
        return Err(*e);
    }
    let items = flatten_values(&args[1..2]);
    if items.is_empty() {
        return Err(CellError::Na);
    }
    let match_mode = match args.get(2) {
        Some(CellValue::Empty) | None => 0,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    let search_mode = match args.get(3) {
        Some(CellValue::Empty) | None => 1,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    if let Some(pos) = xmatch_index(lookup, &items, match_mode, search_mode) {
        return Ok(CellValue::number((pos + 1) as f64));
    }
    // Explicit reverse exact search historically requested nearest smaller when
    // no exact key exists; keep that deterministic fallback.
    if match_mode == 0 && search_mode < 0
        && let Some(pos) = xmatch_index(lookup, &items, -1, search_mode) {
            return Ok(CellValue::number((pos + 1) as f64));
        }
    Err(CellError::Na)
}

fn xmatch_index(
    lookup: &CellValue,
    items: &[CellValue],
    match_mode: i32,
    search_mode: i32,
) -> Option<usize> {
    let reverse = search_mode < 0;
    let indices: Vec<usize> = if reverse {
        (0..items.len()).rev().collect()
    } else {
        (0..items.len()).collect()
    };
    match match_mode {
        0 => indices
            .into_iter()
            .find(|&i| values_equal_exact(lookup, &items[i])),
        2 => indices
            .into_iter()
            .find(|&i| values_equal_wildcard(lookup, &items[i])),
        -1 => {
            if let Some(i) = indices
                .into_iter()
                .find(|&i| values_equal_exact(lookup, &items[i]))
            {
                return Some(i);
            }
            // Exact or next smaller: largest key strictly less than lookup.
            let mut best: Option<usize> = None;
            for (i, item) in items.iter().enumerate() {
                if approx_cmp(item, lookup) == Some(Ordering::Less) {
                    match best {
                        None => best = Some(i),
                        Some(b) => {
                            if approx_cmp(item, &items[b]) == Some(Ordering::Greater) {
                                best = Some(i);
                            }
                        }
                    }
                }
            }
            best
        }
        1 => {
            if let Some(i) = indices
                .into_iter()
                .find(|&i| values_equal_exact(lookup, &items[i]))
            {
                return Some(i);
            }
            // Exact or next larger: smallest key strictly greater than lookup.
            let mut best: Option<usize> = None;
            for (i, item) in items.iter().enumerate() {
                if approx_cmp(item, lookup) == Some(Ordering::Greater) {
                    match best {
                        None => best = Some(i),
                        Some(b) => {
                            if approx_cmp(item, &items[b]) == Some(Ordering::Less) {
                                best = Some(i);
                            }
                        }
                    }
                }
            }
            best
        }
        _ => None,
    }
}

fn fn_vlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 {
        return Err(CellError::Value);
    }
    let key = &args[0];
    if let CellValue::Error(e) = key {
        return Err(*e);
    }
    if matches!(key, CellValue::Array { .. }) {
        return Err(CellError::Na);
    }
    let (rows, cols, values) = as_matrix(&args[1]);
    let col_idx = as_number(&args[2])?.trunc() as isize;
    let approx = match args.get(3) {
        Some(CellValue::Empty) | None => true,
        Some(v) => as_bool(v)?,
    };
    let matched = if !approx {
        (0..rows).find(|&r| values_equal_ci(key, &values[r * cols]))
    } else if matches!(key, CellValue::Empty) {
        None
    } else {
        let mut best: Option<usize> = None;
        for r in 0..rows {
            if let Some(ord) = approx_cmp(&values[r * cols], key)
                && ord != Ordering::Greater {
                    best = Some(r);
                }
        }
        best
    };
    let Some(r) = matched else {
        return Err(CellError::Na);
    };
    if col_idx < 1 {
        return Err(CellError::Value);
    }
    let col_idx = col_idx as usize;
    if col_idx > cols {
        return Err(CellError::Ref);
    }
    Ok(values[r * cols + (col_idx - 1)].clone())
}

fn fn_hlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 {
        return Err(CellError::Value);
    }
    let key = &args[0];
    if let CellValue::Error(e) = key {
        return Err(*e);
    }
    if matches!(key, CellValue::Array { .. }) {
        return Err(CellError::Na);
    }
    let (rows, cols, values) = as_matrix(&args[1]);
    let row_idx = as_number(&args[2])?.trunc() as isize;
    if row_idx < 1 || row_idx as usize > rows {
        return Err(CellError::Ref);
    }
    let row_idx = row_idx as usize;
    let approx = match args.get(3) {
        Some(CellValue::Empty) | None => true,
        Some(v) => as_bool(v)?,
    };
    if !approx {
        for c in 0..cols {
            if values_equal_ci(key, &values[c]) {
                return Ok(values[(row_idx - 1) * cols + c].clone());
            }
        }
        return Err(CellError::Na);
    }
    let mut best: Option<usize> = None;
    for (c, v) in values.iter().enumerate().take(cols) {
        if let Some(ord) = approx_cmp(v, key)
            && ord != Ordering::Greater {
                best = Some(c);
            }
    }
    match best {
        Some(c) => Ok(values[(row_idx - 1) * cols + c].clone()),
        None => Err(CellError::Na),
    }
}

fn fn_xlookup(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 3 {
        return Err(CellError::Value);
    }
    let lookup = &args[0];
    if let CellValue::Error(e) = lookup {
        return Err(*e);
    }
    let keys = flatten_values(&args[1..2]);
    let vals = flatten_values(&args[2..3]);
    let match_mode = match args.get(4) {
        Some(CellValue::Empty) | None => 0,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    let search_mode = match args.get(5) {
        Some(CellValue::Empty) | None => 1,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    if let Some(pos) = xmatch_index(lookup, &keys, match_mode, search_mode) {
        return vals.get(pos).cloned().ok_or(CellError::Ref);
    }
    if let Some(if_not_found) = args.get(3) {
        Ok(if_not_found.clone())
    } else {
        Err(CellError::Na)
    }
}

fn fn_sequence(args: &[CellValue]) -> Result<CellValue, CellError> {
    let rows_f = args.first().map_or(Ok(1.0), as_number)?;
    let cols_f = args.get(1).map_or(Ok(1.0), as_number)?;
    let start = args.get(2).map_or(Ok(1.0), as_number)?;
    let step = args.get(3).map_or(Ok(1.0), as_number)?;
    let rows = if rows_f <= 0.0 {
        0usize
    } else if rows_f.trunc() > calc_graph::MAX_ARRAY_CELLS as f64 {
        return Err(CellError::Num);
    } else {
        rows_f.trunc() as usize
    };
    let cols = if cols_f <= 0.0 {
        0usize
    } else if cols_f.trunc() > calc_graph::MAX_ARRAY_CELLS as f64 {
        return Err(CellError::Num);
    } else {
        cols_f.trunc() as usize
    };
    if rows == 0 || cols == 0 {
        return Err(CellError::Calc);
    }
    let total = rows
        .checked_mul(cols)
        .ok_or(CellError::Num)?;
    if total > calc_graph::MAX_ARRAY_CELLS {
        return Err(CellError::Num);
    }
    let mut values = Vec::with_capacity(total);
    for i in 0..total {
        values.push(CellValue::number(start + step * i as f64));
    }
    CellValue::array(rows, cols, values)
}

fn fn_unique(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.is_empty() {
        return Err(CellError::Value);
    }
    let (rows, cols, values) = as_matrix(&args[0]);
    let by_col = match args.get(1) {
        Some(CellValue::Empty) | None => false,
        Some(v) => as_bool(v)?,
    };
    let exactly_once = match args.get(2) {
        Some(CellValue::Empty) | None => false,
        Some(v) => as_bool(v)?,
    };
    if !by_col {
        let mut keys: Vec<Vec<CellValue>> = Vec::with_capacity(rows);
        let mut counts: Vec<usize> = Vec::new();
        for r in 0..rows {
            let key = values[r * cols..(r + 1) * cols].to_vec();
            if let Some(pos) = keys
                .iter()
                .position(|k| k.len() == key.len() && k.iter().zip(&key).all(|(a, b)| values_equal_exact(a, b)))
            {
                counts[pos] += 1;
            } else {
                keys.push(key);
                counts.push(1);
            }
        }
        let kept_rows: Vec<usize> = keys
            .iter()
            .enumerate()
            .filter(|(i, _)| !exactly_once || counts[*i] == 1)
            .map(|(i, _)| i)
            .collect();
        if kept_rows.is_empty() {
            return Err(CellError::Calc);
        }
        let mut out = Vec::with_capacity(kept_rows.len() * cols);
        for &ki in &kept_rows {
            out.extend(keys[ki].iter().cloned());
        }
        CellValue::array(kept_rows.len(), cols, out)
    } else {
        let mut keys: Vec<Vec<CellValue>> = Vec::with_capacity(cols);
        let mut counts: Vec<usize> = Vec::new();
        for c in 0..cols {
            let key: Vec<CellValue> = (0..rows).map(|r| values[r * cols + c].clone()).collect();
            if let Some(pos) = keys
                .iter()
                .position(|k| k.len() == key.len() && k.iter().zip(&key).all(|(a, b)| values_equal_exact(a, b)))
            {
                counts[pos] += 1;
            } else {
                keys.push(key);
                counts.push(1);
            }
        }
        let kept_cols: Vec<usize> = keys
            .iter()
            .enumerate()
            .filter(|(i, _)| !exactly_once || counts[*i] == 1)
            .map(|(i, _)| i)
            .collect();
        if kept_cols.is_empty() {
            return Err(CellError::Calc);
        }
        let mut out = Vec::with_capacity(rows * kept_cols.len());
        #[allow(clippy::needless_range_loop)]
        for r in 0..rows {
            for &ki in &kept_cols {
                out.push(keys[ki][r].clone());
            }
        }
        CellValue::array(rows, kept_cols.len(), out)
    }
}

fn fn_sort(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.is_empty() {
        return Err(CellError::Value);
    }
    let (rows, cols, values) = as_matrix(&args[0]);
    let sort_index = match args.get(1) {
        Some(CellValue::Empty) | None => 1isize,
        Some(v) => as_number(v)?.trunc() as isize,
    };
    let sort_order = match args.get(2) {
        Some(CellValue::Empty) | None => 1i32,
        Some(v) => as_number(v)?.trunc() as i32,
    };
    let by_col = match args.get(3) {
        Some(CellValue::Empty) | None => false,
        Some(v) => as_bool(v)?,
    };
    let desc = sort_order < 0;
    if by_col {
        if sort_index < 1 || sort_index as usize > rows {
            return Err(CellError::Value);
        }
        let key_row = (sort_index - 1) as usize;
        let mut order_idx: Vec<usize> = (0..cols).collect();
        order_idx.sort_by(|&a, &b| {
            let ord = sort_cmp(&values[key_row * cols + a], &values[key_row * cols + b]);
            if desc {
                ord.reverse()
            } else {
                ord
            }
        });
        let mut out = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for &ci in &order_idx {
                out.push(values[r * cols + ci].clone());
            }
        }
        return CellValue::array(rows, cols, out);
    }
    if rows == 1 {
        if sort_index < 1 || sort_index as usize > cols {
            return Err(CellError::Value);
        }
        let mut out = values;
        out.sort_by(|a, b| {
            let ord = sort_cmp(a, b);
            if desc {
                ord.reverse()
            } else {
                ord
            }
        });
        return CellValue::array(1, cols, out);
    }
    if sort_index < 1 || sort_index as usize > cols {
        return Err(CellError::Value);
    }
    let key_col = (sort_index - 1) as usize;
    let mut order_idx: Vec<usize> = (0..rows).collect();
    order_idx.sort_by(|&a, &b| {
        let ord = sort_cmp(&values[a * cols + key_col], &values[b * cols + key_col]);
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });
    let mut out = Vec::with_capacity(rows * cols);
    for &ri in &order_idx {
        out.extend_from_slice(&values[ri * cols..(ri + 1) * cols]);
    }
    CellValue::array(rows, cols, out)
}

fn fn_filter(args: &[CellValue]) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let (in_rows, in_cols, vals) = as_matrix(&args[0]);
    let (inc_rows, inc_cols, inc) = as_matrix(&args[1]);
    if in_rows == 1 && inc_rows == 1 && in_cols == inc_cols {
        let mut out = Vec::new();
        for (v, b) in vals.into_iter().zip(inc.iter()) {
            if as_bool(b).unwrap_or(false) {
                out.push(v);
            }
        }
        if out.is_empty() {
            return args.get(2).cloned().ok_or(CellError::Calc);
        }
        let cols = out.len();
        return CellValue::array(1, cols, out);
    }
    let inc_flat = flatten_values(&args[1..2]);
    let mut out = Vec::new();
    let mut kept_rows = 0usize;
    for r in 0..in_rows {
        if inc_flat.get(r).and_then(|b| as_bool(b).ok()).unwrap_or(false) {
            kept_rows += 1;
            out.extend_from_slice(&vals[r * in_cols..(r + 1) * in_cols]);
        }
    }
    if kept_rows == 0 {
        return args.get(2).cloned().ok_or(CellError::Calc);
    }
    CellValue::array(kept_rows, in_cols, out)
}

fn fn_take_drop(args: &[CellValue], is_take: bool) -> Result<CellValue, CellError> {
    if args.len() < 2 { return Err(CellError::Value); }
    let (total_r, total_c, vals) = as_matrix(&args[0]);
    let row_arg = match args.get(1) {
        Some(CellValue::Empty) | None => None,
        Some(v) => Some(as_number(v)?.trunc() as isize),
    };
    let col_arg = match args.get(2) {
        Some(CellValue::Empty) | None => None,
        Some(v) => Some(as_number(v)?.trunc() as isize),
    };
    let slice_range = |total: usize, arg: Option<isize>| -> Result<(usize, usize), CellError> {
        let Some(n) = arg else { return Ok((0, total)); };
        let range = if is_take {
            if n >= 0 {
                (0, (n as usize).min(total))
            } else {
                let take = (-n) as usize;
                (total.saturating_sub(take), total)
            }
        } else if n >= 0 {
            ((n as usize).min(total), total)
        } else {
            let drop = (-n) as usize;
            (0, total.saturating_sub(drop))
        };
        if range.0 >= range.1 { Err(CellError::Calc) } else { Ok(range) }
    };
    let (r0, r1) = slice_range(total_r, row_arg)?;
    let (c0, c1) = slice_range(total_c, col_arg)?;
    let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
    for r in r0..r1 {
        for c in c0..c1 {
            out.push(vals[r * total_c + c].clone());
        }
    }
    CellValue::array(r1 - r0, c1 - c0, out)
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
    let items = flatten_values(&args[..args.len().min(1)]);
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
