#![forbid(unsafe_code)]

//! Third extended ECMA-376/365 pack: REGEX* (linear-time `regex` crate),
//! Database `D*` functions (12), `GROUPBY` / `PIVOTBY`, and `LET` / `LAMBDA`.

use std::collections::{BTreeMap, BTreeSet};

use engine_core::{CellError, CellValue};
use regex::RegexBuilder;

use crate::helpers::{as_number, as_text, first_error, wildcard_match};

pub fn dispatch(name: &str, args: &[CellValue]) -> Option<CellValue> {
    if let Some(e) = first_error(args) {
        return Some(CellValue::Error(e));
    }
    let res = match name {
        // --- REGEX* (linear-time, ReDoS-safe) ---
        "REGEXTEST" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let text = match as_text(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let pat = match as_text(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let case_ins = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0) != 0.0;
            let re = match RegexBuilder::new(&pat).case_insensitive(case_ins).build() {
                Ok(r) => r,
                Err(_) => return Some(CellValue::Error(CellError::Value)),
            };
            CellValue::Bool(re.is_match(&text))
        }
        "REGEXEXTRACT" => {
            if args.len() < 2 { return Some(CellValue::Error(CellError::Value)); }
            let text = match as_text(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let pat = match as_text(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let mode = args.get(2).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i32;
            let case_ins = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0) != 0.0;
            let re = match RegexBuilder::new(&pat).case_insensitive(case_ins).build() {
                Ok(r) => r,
                Err(_) => return Some(CellValue::Error(CellError::Value)),
            };
            match mode {
                0 => match re.find(&text) {
                    Some(m) => CellValue::Text(m.as_str().to_owned()),
                    None => CellValue::Error(CellError::Na),
                },
                1 => {
                    let hits: Vec<CellValue> = re
                        .find_iter(&text)
                        .map(|m| CellValue::Text(m.as_str().to_owned()))
                        .collect();
                    if hits.is_empty() {
                        CellValue::Error(CellError::Na)
                    } else {
                        CellValue::Array { rows: 1, cols: hits.len(), values: hits }
                    }
                }
                2 => match re.captures(&text) {
                    Some(caps) => {
                        let groups: Vec<CellValue> = (1..caps.len())
                            .map(|i| {
                                caps.get(i)
                                    .map(|m| CellValue::Text(m.as_str().to_owned()))
                                    .unwrap_or(CellValue::Empty)
                            })
                            .collect();
                        if groups.is_empty() {
                            CellValue::Error(CellError::Na)
                        } else {
                            CellValue::Array { rows: 1, cols: groups.len(), values: groups }
                        }
                    }
                    None => CellValue::Error(CellError::Na),
                },
                _ => CellValue::Error(CellError::Value),
            }
        }
        "REGEXREPLACE" => {
            if args.len() < 3 { return Some(CellValue::Error(CellError::Value)); }
            let text = match as_text(&args[0]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let pat = match as_text(&args[1]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let repl = match as_text(&args[2]) { Ok(v) => v, Err(e) => return Some(CellValue::Error(e)) };
            let occurrence = args.get(3).and_then(|v| as_number(v).ok()).unwrap_or(0.0) as i64;
            let case_ins = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(0.0) != 0.0;
            let re = match RegexBuilder::new(&pat).case_insensitive(case_ins).build() {
                Ok(r) => r,
                Err(_) => return Some(CellValue::Error(CellError::Value)),
            };
            if occurrence == 0 {
                CellValue::Text(re.replace_all(&text, repl.as_str()).into_owned())
            } else if occurrence > 0 {
                let target = (occurrence - 1) as usize;
                let mut count = 0usize;
                let out = re.replace_all(&text, |caps: &regex::Captures<'_>| {
                    let cur = count;
                    count += 1;
                    if cur == target {
                        let mut dst = String::new();
                        caps.expand(&repl, &mut dst);
                        dst
                    } else {
                        caps[0].to_owned()
                    }
                });
                CellValue::Text(out.into_owned())
            } else {
                let all: Vec<_> = re.find_iter(&text).collect();
                let abs_occ = (-occurrence) as usize;
                if abs_occ > all.len() {
                    CellValue::Text(text)
                } else {
                    let target = all.len() - abs_occ;
                    let mut count = 0usize;
                    let out = re.replace_all(&text, |caps: &regex::Captures<'_>| {
                        let cur = count;
                        count += 1;
                        if cur == target {
                            let mut dst = String::new();
                            caps.expand(&repl, &mut dst);
                            dst
                        } else {
                            caps[0].to_owned()
                        }
                    });
                    CellValue::Text(out.into_owned())
                }
            }
        }

        // --- Database D* Suite (12 functions) ---
        "DSUM" => eval_db(args, DbAgg::Sum),
        "DAVERAGE" => eval_db(args, DbAgg::Average),
        "DCOUNT" => eval_db(args, DbAgg::Count),
        "DCOUNTA" => eval_db(args, DbAgg::CountA),
        "DMAX" => eval_db(args, DbAgg::Max),
        "DMIN" => eval_db(args, DbAgg::Min),
        "DPRODUCT" => eval_db(args, DbAgg::Product),
        "DGET" => eval_db(args, DbAgg::Get),
        "DSTDEV" => eval_db(args, DbAgg::Stdev),
        "DSTDEVP" => eval_db(args, DbAgg::StdevP),
        "DVAR" => eval_db(args, DbAgg::Var),
        "DVARP" => eval_db(args, DbAgg::VarP),

        // --- GROUPBY / PIVOTBY ---
        "GROUPBY" => eval_groupby(args),
        "PIVOTBY" => eval_pivotby(args),

        _ => return None,
    };
    Some(res)
}

#[derive(Clone, Copy)]
enum DbAgg {
    Sum, Average, Count, CountA, Max, Min, Product, Get, Stdev, StdevP, Var, VarP,
}

fn to_matrix(v: &CellValue) -> (usize, usize, Vec<CellValue>) {
    match v {
        CellValue::Array { rows, cols, values } => (*rows, *cols, values.clone()),
        other => (1, 1, vec![other.clone()]),
    }
}

fn cell_at(rows: usize, cols: usize, vals: &[CellValue], r: usize, c: usize) -> &CellValue {
    if r < rows && c < cols {
        &vals[r * cols + c]
    } else {
        &CellValue::Empty
    }
}

fn matches_criteria(cell: &CellValue, crit_raw: &str) -> bool {
    let crit = crit_raw.trim();
    if crit.is_empty() {
        return true;
    }
    for op in [">=", "<=", "<>", ">", "<", "="] {
        if let Some(rhs) = crit.strip_prefix(op) {
            if let Ok(rhs_n) = rhs.trim().parse::<f64>() {
                if let Ok(lhs_n) = as_number(cell) {
                    return match op {
                        ">=" => lhs_n >= rhs_n,
                        "<=" => lhs_n <= rhs_n,
                        "<>" => lhs_n != rhs_n,
                        ">" => lhs_n > rhs_n,
                        "<" => lhs_n < rhs_n,
                        "=" => lhs_n == rhs_n,
                        _ => false,
                    };
                }
            }
            let lhs_s = as_text(cell).unwrap_or_default();
            return match op {
                "<>" => !wildcard_match(rhs.trim(), &lhs_s),
                "=" => wildcard_match(rhs.trim(), &lhs_s),
                _ => false,
            };
        }
    }
    if let Ok(rhs_n) = crit.parse::<f64>() {
        if let Ok(lhs_n) = as_number(cell) {
            return lhs_n == rhs_n;
        }
    }
    let lhs_s = as_text(cell).unwrap_or_default();
    wildcard_match(crit, &lhs_s)
}

fn eval_db(args: &[CellValue], agg: DbAgg) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let (db_r, db_c, db_v) = to_matrix(&args[0]);
    let (cr_r, cr_c, cr_v) = to_matrix(&args[2]);
    if db_r < 2 || db_c == 0 || cr_r < 2 || cr_c == 0 {
        return CellValue::Error(CellError::Value);
    }

    // Resolve target field column index (1-based number or header name).
    let field_col = if let CellValue::Number(n) = &args[1] {
        let idx = n.floor() as isize - 1;
        if idx < 0 || idx as usize >= db_c {
            return CellValue::Error(CellError::Value);
        }
        idx as usize
    } else {
        let fname = match as_text(&args[1]) {
            Ok(s) => s,
            Err(e) => return CellValue::Error(e),
        };
        let mut found = None;
        for c in 0..db_c {
            if as_text(cell_at(db_r, db_c, &db_v, 0, c))
                .is_ok_and(|h| h.eq_ignore_ascii_case(fname.trim()))
            {
                found = Some(c);
                break;
            }
        }
        match found {
            Some(c) => c,
            None => return CellValue::Error(CellError::Value),
        }
    };

    // Map criteria header columns to database column indices.
    let mut crit_col_map = Vec::with_capacity(cr_c);
    for cc in 0..cr_c {
        let ch = as_text(cell_at(cr_r, cr_c, &cr_v, 0, cc)).unwrap_or_default();
        let mut found = None;
        for dc in 0..db_c {
            if as_text(cell_at(db_r, db_c, &db_v, 0, dc))
                .is_ok_and(|h| h.eq_ignore_ascii_case(ch.trim()))
            {
                found = Some(dc);
                break;
            }
        }
        crit_col_map.push(found);
    }

    let mut matched_vals: Vec<&CellValue> = Vec::new();
    for r in 1..db_r {
        // Row matches if ANY criteria row matches (OR of ANDs).
        let mut row_hit = false;
        for cr in 1..cr_r {
            let mut all_ok = true;
            for (cc, mapped) in crit_col_map.iter().enumerate() {
                let crit_s = as_text(cell_at(cr_r, cr_c, &cr_v, cr, cc)).unwrap_or_default();
                if crit_s.trim().is_empty() {
                    continue;
                }
                let Some(dc) = mapped else {
                    all_ok = false;
                    break;
                };
                if !matches_criteria(cell_at(db_r, db_c, &db_v, r, *dc), &crit_s) {
                    all_ok = false;
                    break;
                }
            }
            if all_ok {
                row_hit = true;
                break;
            }
        }
        if row_hit {
            matched_vals.push(cell_at(db_r, db_c, &db_v, r, field_col));
        }
    }

    let nums: Vec<f64> = matched_vals
        .iter()
        .filter_map(|v| match v {
            CellValue::Number(n) => Some(*n),
            _ => None,
        })
        .collect();

    match agg {
        DbAgg::Sum => CellValue::number(nums.iter().sum()),
        DbAgg::Count => CellValue::number(nums.len() as f64),
        DbAgg::CountA => CellValue::number(
            matched_vals
                .iter()
                .filter(|v| !matches!(v, CellValue::Empty))
                .count() as f64,
        ),
        DbAgg::Average => {
            if nums.is_empty() {
                CellValue::Error(CellError::Div0)
            } else {
                CellValue::number(nums.iter().sum::<f64>() / nums.len() as f64)
            }
        }
        DbAgg::Max => CellValue::number(nums.iter().copied().fold(0.0_f64, |a, b| a.max(b))),
        DbAgg::Min => {
            if nums.is_empty() {
                CellValue::number(0.0)
            } else {
                CellValue::number(nums.iter().copied().fold(f64::INFINITY, f64::min))
            }
        }
        DbAgg::Product => {
            if nums.is_empty() {
                CellValue::number(0.0)
            } else {
                CellValue::number(nums.iter().product())
            }
        }
        DbAgg::Get => match matched_vals.len() {
            0 => CellValue::Error(CellError::Value),
            1 => matched_vals[0].clone(),
            _ => CellValue::Error(CellError::Num),
        },
        DbAgg::Var => sample_var(&nums, true),
        DbAgg::VarP => sample_var(&nums, false),
        DbAgg::Stdev => match sample_var(&nums, true) {
            CellValue::Number(v) => CellValue::number(v.sqrt()),
            other => other,
        },
        DbAgg::StdevP => match sample_var(&nums, false) {
            CellValue::Number(v) => CellValue::number(v.sqrt()),
            other => other,
        },
    }
}

fn sample_var(nums: &[f64], sample: bool) -> CellValue {
    let denom = if sample {
        if nums.len() < 2 {
            return CellValue::Error(CellError::Div0);
        }
        (nums.len() - 1) as f64
    } else {
        if nums.is_empty() {
            return CellValue::Error(CellError::Div0);
        }
        nums.len() as f64
    };
    let mean = nums.iter().sum::<f64>() / nums.len() as f64;
    let ss: f64 = nums.iter().map(|v| (v - mean).powi(2)).sum();
    CellValue::number(ss / denom)
}

fn agg_vec(vals: &[f64], fn_name: &str) -> f64 {
    match fn_name.to_ascii_uppercase().as_str() {
        "COUNT" | "COUNTA" => vals.len() as f64,
        "AVERAGE" | "AVG" => {
            if vals.is_empty() { 0.0 } else { vals.iter().sum::<f64>() / vals.len() as f64 }
        }
        "MIN" => vals.iter().copied().fold(f64::INFINITY, f64::min),
        "MAX" => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        _ => vals.iter().sum(),
    }
}

/// `GROUPBY(row_fields, values, function_name, [field_headers], [total_depth])`
/// Returns sorted 2-column matrix `[key, agg]`, with a default `Total` row (`total_depth = 1`).
fn eval_groupby(args: &[CellValue]) -> CellValue {
    if args.len() < 3 {
        return CellValue::Error(CellError::Value);
    }
    let (_, _, keys) = to_matrix(&args[0]);
    let (_, _, vals) = to_matrix(&args[1]);
    if keys.len() != vals.len() {
        return CellValue::Error(CellError::Value);
    }
    let fn_name = as_text(&args[2]).unwrap_or_else(|_| "SUM".to_owned());
    let total_depth = args.get(4).and_then(|v| as_number(v).ok()).unwrap_or(1.0).trunc() as i32;
    let mut groups: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut all_nums: Vec<f64> = Vec::new();
    for (k, v) in keys.iter().zip(vals.iter()) {
        let key_s = as_text(k).unwrap_or_default();
        if let Ok(n) = as_number(v) {
            groups.entry(key_s).or_default().push(n);
            all_nums.push(n);
        }
    }
    let show_total = total_depth != 0 && !groups.is_empty();
    let rows = groups.len() + usize::from(show_total);
    let mut out = Vec::with_capacity(rows * 2);
    for (k, vs) in groups {
        out.push(CellValue::Text(k));
        out.push(CellValue::number(agg_vec(&vs, &fn_name)));
    }
    if show_total {
        out.push(CellValue::Text("Total".to_owned()));
        out.push(CellValue::number(agg_vec(&all_nums, &fn_name)));
    }
    CellValue::Array { rows, cols: 2, values: out }
}

/// `PIVOTBY(row_fields, col_fields, values, function_name, [field_headers], [row_total_depth], [row_sort_order], [col_total_depth])`
/// Returns cross-tabulated matrix with headers and default `Total` row & column.
fn eval_pivotby(args: &[CellValue]) -> CellValue {
    if args.len() < 4 {
        return CellValue::Error(CellError::Value);
    }
    let (_, _, rkeys) = to_matrix(&args[0]);
    let (_, _, ckeys) = to_matrix(&args[1]);
    let (_, _, vals) = to_matrix(&args[2]);
    if rkeys.len() != ckeys.len() || rkeys.len() != vals.len() {
        return CellValue::Error(CellError::Value);
    }
    let fn_name = as_text(&args[3]).unwrap_or_else(|_| "SUM".to_owned());
    let row_total_depth = args.get(5).and_then(|v| as_number(v).ok()).unwrap_or(1.0).trunc() as i32;
    let col_total_depth = args.get(7).and_then(|v| as_number(v).ok()).unwrap_or(1.0).trunc() as i32;

    let mut row_set = BTreeSet::new();
    let mut col_set = BTreeSet::new();
    let mut buckets: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    let mut row_nums: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut col_nums: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut all_nums: Vec<f64> = Vec::new();
    for ((rk, ck), v) in rkeys.iter().zip(ckeys.iter()).zip(vals.iter()) {
        let rs = as_text(rk).unwrap_or_default();
        let cs = as_text(ck).unwrap_or_default();
        row_set.insert(rs.clone());
        col_set.insert(cs.clone());
        if let Ok(n) = as_number(v) {
            buckets.entry((rs.clone(), cs.clone())).or_default().push(n);
            row_nums.entry(rs).or_default().push(n);
            col_nums.entry(cs).or_default().push(n);
            all_nums.push(n);
        }
    }

    let rlist: Vec<String> = row_set.into_iter().collect();
    let clist: Vec<String> = col_set.into_iter().collect();
    let show_rtotal = row_total_depth != 0 && !rlist.is_empty();
    let show_ctotal = col_total_depth != 0 && !clist.is_empty();
    let total_rows = 1 + rlist.len() + usize::from(show_rtotal);
    let total_cols = 1 + clist.len() + usize::from(show_ctotal);
    let mut out = Vec::with_capacity(total_rows * total_cols);

    // Header row
    out.push(CellValue::Text(String::new()));
    for cs in &clist {
        out.push(CellValue::Text(cs.clone()));
    }
    if show_ctotal {
        out.push(CellValue::Text("Total".to_owned()));
    }
    // Data rows
    for rs in &rlist {
        out.push(CellValue::Text(rs.clone()));
        for cs in &clist {
            match buckets.get(&(rs.clone(), cs.clone())) {
                Some(vs) => out.push(CellValue::number(agg_vec(vs, &fn_name))),
                None => out.push(CellValue::Text(String::new())),
            }
        }
        if show_ctotal {
            let rv = row_nums.get(rs).map(|vs| agg_vec(vs, &fn_name)).unwrap_or(0.0);
            out.push(CellValue::number(rv));
        }
    }
    // Total row
    if show_rtotal {
        out.push(CellValue::Text("Total".to_owned()));
        for cs in &clist {
            let cv = col_nums.get(cs).map(|vs| agg_vec(vs, &fn_name)).unwrap_or(0.0);
            out.push(CellValue::number(cv));
        }
        if show_ctotal {
            out.push(CellValue::number(agg_vec(&all_nums, &fn_name)));
        }
    }
    CellValue::Array { rows: total_rows, cols: total_cols, values: out }
}

/// Rewrites nested `LET(...)`, `LAMBDA(...)(...)`, and eta-reduced `GROUPBY`/`PIVOTBY`
/// calls inside arbitrary formula expressions before passing to the standard parser/evaluator.
pub fn rewrite_let_lambda(
    formula: &str,
    eval_fn: &dyn Fn(&str) -> CellValue,
    depth: usize,
) -> String {
    if depth > 12 {
        return formula.to_owned();
    }
    let trimmed = formula.trim();
    let has_eq = trimmed.starts_with('=');
    let body = trimmed.strip_prefix('=').unwrap_or(trimmed);

    let mut out = String::with_capacity(body.len());
    let mut i = 0;
    let bytes = body.as_bytes();
    let mut in_str = false;

    while i < bytes.len() {
        let ch = body[i..].chars().next().unwrap();
        if ch == '"' {
            in_str = !in_str;
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if !in_str && (ch.is_ascii_alphabetic() || ch == '_') {
            let prev_is_ident = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'.');
            if !prev_is_ident {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
                {
                    i += 1;
                }
                let ident = &body[start..i];
                let upper = ident.to_ascii_uppercase();
                if bytes.get(i) == Some(&b'(') && (upper == "LET" || upper == "LAMBDA") {
                    let rest = &body[i + 1..];
                    if let Some(close_idx) = find_matching_paren(rest) {
                        let inner = &rest[..close_idx];
                        let after = &rest[close_idx + 1..];
                        if upper == "LET" {
                            let val = eval_let_inner(inner, eval_fn, depth + 1);
                            out.push_str(&cell_value_to_formula_lit(&val).unwrap_or_else(|| "#VALUE!".to_owned()));
                            i = i + 1 + close_idx + 1;
                            continue;
                        } else {
                            let after_trim_len = after.len() - after.trim_start().len();
                            let after_t = after.trim_start();
                            if after_t.starts_with('(') {
                                if let Some(call_close) = find_matching_paren(&after_t[1..]) {
                                    let call_inner = &after_t[1..1 + call_close];
                                    let val = eval_lambda_call(inner, call_inner, eval_fn, depth + 1);
                                    out.push_str(&cell_value_to_formula_lit(&val).unwrap_or_else(|| "#VALUE!".to_owned()));
                                    i = i + 1 + close_idx + 1 + after_trim_len + 1 + call_close + 1;
                                    continue;
                                }
                            }
                            // Unapplied LAMBDA (e.g. passed to GROUPBY/PIVOTBY): emit bare string/name if simple
                            out.push_str(ident);
                            continue;
                        }
                    }
                } else if bytes.get(i) == Some(&b'(')
                    && matches!(
                        upper.as_str(),
                        "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY"
                    )
                {
                    let rest = &body[i + 1..];
                    if let Some(close_idx) = find_matching_paren(rest) {
                        let inner = &rest[..close_idx];
                        let val = eval_array_lambda_hof(&upper, inner, eval_fn, depth + 1);
                        if let Some(lit) = cell_value_to_formula_lit(&val) {
                            out.push_str(&lit);
                            i = i + 1 + close_idx + 1;
                            continue;
                        }
                    }
                } else if bytes.get(i) == Some(&b'(') && (upper == "GROUPBY" || upper == "PIVOTBY") {
                    let rest = &body[i + 1..];
                    if let Some(close_idx) = find_matching_paren(rest) {
                        let inner = &rest[..close_idx];
                        let mut args = split_top_level_args(inner);
                        let fn_idx = if upper == "GROUPBY" { 2 } else { 3 };
                        if let Some(fn_arg) = args.get_mut(fn_idx) {
                            let t = fn_arg.trim();
                            let t_up = t.to_ascii_uppercase();
                            // Eta-reduced identifier like SUM, AVERAGE, COUNT, MIN, MAX -> "SUM"
                            if !t.starts_with('"')
                                && !t.is_empty()
                                && t.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_' || b == b'.')
                            {
                                *fn_arg = format!("\"{t_up}\"");
                            } else if t_up.starts_with("LAMBDA(") && t.ends_with(')') {
                                // Extract inner function name from LAMBDA(x, SUM(x)) -> "SUM"
                                let l_inner = &t[7..t.len() - 1];
                                let parts = split_top_level_args(l_inner);
                                if let Some(lbody) = parts.last() {
                                    if let Some(paren) = lbody.find('(') {
                                        let agg = lbody[..paren].trim().to_ascii_uppercase();
                                        *fn_arg = format!("\"{agg}\"");
                                    }
                                }
                            }
                        }
                        let rebuilt = args.join(",");
                        out.push_str(&format!("{ident}({rebuilt})"));
                        i = i + 1 + close_idx + 1;
                        continue;
                    }
                }
                out.push_str(ident);
                continue;
            }
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    if has_eq {
        format!("={out}")
    } else {
        out
    }
}

fn eval_let_inner(
    inner: &str,
    eval_fn: &dyn Fn(&str) -> CellValue,
    depth: usize,
) -> CellValue {
    let args = split_top_level_args(inner);
    if args.len() < 3 || args.len() % 2 == 0 {
        return CellValue::Error(CellError::Value);
    }
    let mut bindings: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while i + 1 < args.len() {
        let name = args[i].trim().to_owned();
        let sub = substitute_idents(&args[i + 1], &bindings);
        let rewritten = rewrite_let_lambda(&format!("={sub}"), eval_fn, depth);
        let val = eval_fn(&rewritten);
        let Some(lit) = cell_value_to_formula_lit(&val) else {
            return CellValue::Error(CellError::Value);
        };
        bindings.push((name, lit));
        i += 2;
    }
    let final_sub = substitute_idents(args.last().unwrap(), &bindings);
    let final_rw = rewrite_let_lambda(&format!("={final_sub}"), eval_fn, depth);
    eval_fn(&final_rw)
}

fn eval_lambda_call(
    lambda_inner: &str,
    call_inner: &str,
    eval_fn: &dyn Fn(&str) -> CellValue,
    depth: usize,
) -> CellValue {
    let l_args = split_top_level_args(lambda_inner);
    let call_args = split_top_level_args(call_inner);
    if l_args.len() < 2 || call_args.len() != l_args.len() - 1 {
        return CellValue::Error(CellError::Value);
    }
    let mut bindings: Vec<(String, String)> = Vec::new();
    for (param, carg) in l_args[..l_args.len() - 1].iter().zip(call_args.iter()) {
        let rw = rewrite_let_lambda(&format!("={carg}"), eval_fn, depth);
        let val = eval_fn(&rw);
        let Some(lit) = cell_value_to_formula_lit(&val) else {
            return CellValue::Error(CellError::Value);
        };
        bindings.push((param.trim().to_owned(), lit));
    }
    let final_sub = substitute_idents(l_args.last().unwrap(), &bindings);
    let final_rw = rewrite_let_lambda(&format!("={final_sub}"), eval_fn, depth);
    eval_fn(&final_rw)
}

/// Evaluates top-level `=LET(name1, expr1, ..., body)` and `=LAMBDA(p1, ..., body)(arg1, ...)`
/// via lexical text substitution before delegating to the standard formula evaluator.
pub fn try_eval_let_lambda(
    formula: &str,
    eval_fn: &dyn Fn(&str) -> CellValue,
) -> Option<CellValue> {
    let body = formula.trim().strip_prefix('=').unwrap_or(formula.trim()).trim();
    let upper = body.to_ascii_uppercase();
    if upper.starts_with("LET(") && body.ends_with(')') {
        return Some(eval_let_inner(&body[4..body.len() - 1], eval_fn, 0));
    }
    if upper.starts_with("LAMBDA(") {
        let rest = &body[7..];
        let Some(close_idx) = find_matching_paren(rest) else {
            return Some(CellValue::Error(CellError::Value));
        };
        let lambda_inner = &rest[..close_idx];
        let after = rest[close_idx + 1..].trim();
        if !(after.starts_with('(') && after.ends_with(')')) {
            return Some(CellValue::Error(CellError::Calc));
        }
        return Some(eval_lambda_call(
            lambda_inner,
            &after[1..after.len() - 1],
            eval_fn,
            0,
        ));
    }
    None
}

fn cell_value_to_formula_lit(v: &CellValue) -> Option<String> {
    match v {
        CellValue::Number(n) => Some(format!("{n}")),
        CellValue::Bool(true) => Some("TRUE".to_owned()),
        CellValue::Bool(false) => Some("FALSE".to_owned()),
        CellValue::Text(s) => Some(format!("\"{}\"", s.replace('"', "\"\""))),
        CellValue::Error(e) => Some(e.as_str().to_owned()),
        CellValue::Empty => Some("0".to_owned()),
        CellValue::Array { rows, cols, values } => {
            if *rows == 0 || *cols == 0 || values.len() != rows * cols {
                return None;
            }
            let mut row_strs = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut col_strs = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    col_strs.push(cell_value_to_formula_lit(&values[r * cols + c])?);
                }
                row_strs.push(col_strs.join(","));
            }
            Some(format!("{{{}}}", row_strs.join(";")))
        }
        _ => None,
    }
}

fn eval_array_lambda_hof(
    name: &str,
    inner: &str,
    eval_fn: &dyn Fn(&str) -> CellValue,
    depth: usize,
) -> CellValue {
    let args = split_top_level_args(inner);
    if args.is_empty() {
        return CellValue::Error(CellError::Value);
    }
    let lambda_str = args.last().unwrap().trim();
    let l_up = lambda_str.to_ascii_uppercase();
    if !(l_up.starts_with("LAMBDA(") && lambda_str.ends_with(')')) {
        return CellValue::Error(CellError::Calc);
    }
    let lambda_inner = &lambda_str[7..lambda_str.len() - 1];
    let l_parts = split_top_level_args(lambda_inner);
    if l_parts.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let params: Vec<String> = l_parts[..l_parts.len() - 1]
        .iter()
        .map(|s| s.trim().to_owned())
        .collect();
    let body_expr = l_parts.last().unwrap().trim();

    let eval_with = |vals: &[CellValue]| -> CellValue {
        if vals.len() != params.len() {
            return CellValue::Error(CellError::Value);
        }
        let mut bindings = Vec::with_capacity(params.len());
        for (p, v) in params.iter().zip(vals.iter()) {
            let Some(lit) = cell_value_to_formula_lit(v) else {
                return CellValue::Error(CellError::Value);
            };
            bindings.push((p.clone(), lit));
        }
        let sub = substitute_idents(body_expr, &bindings);
        let rw = rewrite_let_lambda(&format!("={sub}"), eval_fn, depth);
        eval_fn(&rw)
    };

    let eval_arg = |raw: &str| -> CellValue {
        let rw = rewrite_let_lambda(&format!("={raw}"), eval_fn, depth);
        eval_fn(&rw)
    };

    match name {
        "MAKEARRAY" => {
            if args.len() != 3 {
                return CellValue::Error(CellError::Value);
            }
            let r_val = eval_arg(&args[0]);
            let c_val = eval_arg(&args[1]);
            let (rows, cols) = match (as_number(&r_val), as_number(&c_val)) {
                (Ok(r), Ok(c)) if r.is_finite() && c.is_finite() && r >= 1.0 && c >= 1.0 => {
                    let rt = r.trunc();
                    let ct = c.trunc();
                    if rt > calc_graph::MAX_ARRAY_CELLS as f64
                        || ct > calc_graph::MAX_ARRAY_CELLS as f64
                    {
                        return CellValue::Error(CellError::Num);
                    }
                    let rows = rt as usize;
                    let cols = ct as usize;
                    if rows.checked_mul(cols).is_none_or(|n| n > calc_graph::MAX_ARRAY_CELLS) {
                        return CellValue::Error(CellError::Num);
                    }
                    (rows, cols)
                }
                _ => return CellValue::Error(CellError::Value),
            };
            let mut out = Vec::with_capacity(rows * cols);
            for r in 1..=rows {
                for c in 1..=cols {
                    out.push(eval_with(&[
                        CellValue::number(r as f64),
                        CellValue::number(c as f64),
                    ]));
                }
            }
            CellValue::Array { rows, cols, values: out }
        }
        "MAP" => {
            if args.len() < 2 {
                return CellValue::Error(CellError::Value);
            }
            let mats: Vec<(usize, usize, Vec<CellValue>)> =
                args[..args.len() - 1].iter().map(|a| to_matrix(&eval_arg(a))).collect();
            let (rows, cols) = (mats[0].0, mats[0].1);
            if mats.iter().any(|(r, c, _)| *r != rows || *c != cols) {
                return CellValue::Error(CellError::Value);
            }
            let mut out = Vec::with_capacity(rows * cols);
            for idx in 0..(rows * cols) {
                let elems: Vec<CellValue> = mats.iter().map(|(_, _, v)| v[idx].clone()).collect();
                out.push(eval_with(&elems));
            }
            CellValue::Array { rows, cols, values: out }
        }
        "REDUCE" => {
            if args.len() != 3 {
                return CellValue::Error(CellError::Value);
            }
            let mut acc = eval_arg(&args[0]);
            let (_, _, vals) = to_matrix(&eval_arg(&args[1]));
            for v in vals {
                acc = eval_with(&[acc, v]);
            }
            acc
        }
        "SCAN" => {
            if args.len() != 3 {
                return CellValue::Error(CellError::Value);
            }
            let mut acc = eval_arg(&args[0]);
            let (rows, cols, vals) = to_matrix(&eval_arg(&args[1]));
            let mut out = Vec::with_capacity(vals.len());
            for v in vals {
                acc = eval_with(&[acc, v]);
                out.push(acc.clone());
            }
            CellValue::Array { rows, cols, values: out }
        }
        "BYROW" => {
            if args.len() != 2 {
                return CellValue::Error(CellError::Value);
            }
            let (rows, cols, vals) = to_matrix(&eval_arg(&args[0]));
            let mut out = Vec::with_capacity(rows);
            for r in 0..rows {
                let row_arr = CellValue::Array {
                    rows: 1,
                    cols,
                    values: vals[r * cols..(r + 1) * cols].to_vec(),
                };
                out.push(eval_with(&[row_arr]));
            }
            CellValue::Array { rows, cols: 1, values: out }
        }
        "BYCOL" => {
            if args.len() != 2 {
                return CellValue::Error(CellError::Value);
            }
            let (rows, cols, vals) = to_matrix(&eval_arg(&args[0]));
            let mut out = Vec::with_capacity(cols);
            for c in 0..cols {
                let mut col_vals = Vec::with_capacity(rows);
                for r in 0..rows {
                    col_vals.push(vals[r * cols + c].clone());
                }
                let col_arr = CellValue::Array {
                    rows,
                    cols: 1,
                    values: col_vals,
                };
                out.push(eval_with(&[col_arr]));
            }
            CellValue::Array { rows: 1, cols, values: out }
        }
        _ => CellValue::Error(CellError::Calc),
    }
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut in_str = false;
    for (i, ch) in s.char_indices() {
        if ch == '"' {
            in_str = !in_str;
        } else if !in_str {
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
    }
    None
}

fn split_top_level_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_str = false;
    for ch in s.chars() {
        if ch == '"' {
            in_str = !in_str;
            cur.push(ch);
        } else if !in_str && ch == '(' {
            depth += 1;
            cur.push(ch);
        } else if !in_str && ch == ')' {
            depth = depth.saturating_sub(1);
            cur.push(ch);
        } else if !in_str && ch == '{' {
            brace_depth += 1;
            cur.push(ch);
        } else if !in_str && ch == '}' {
            brace_depth = brace_depth.saturating_sub(1);
            cur.push(ch);
        } else if !in_str && depth == 0 && brace_depth == 0 && ch == ',' {
            out.push(cur.trim().to_owned());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

fn substitute_idents(expr: &str, bindings: &[(String, String)]) -> String {
    if bindings.is_empty() {
        return expr.to_owned();
    }
    let mut out = String::with_capacity(expr.len());
    let mut i = 0usize;
    let bytes = expr.as_bytes();
    let mut in_str = false;
    while i < bytes.len() {
        let ch = expr[i..].chars().next().unwrap();
        if ch == '"' {
            in_str = !in_str;
            out.push(ch);
            i += ch.len_utf8();
        } else if !in_str && (ch.is_ascii_alphabetic() || ch == '_') {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            let ident = &expr[start..i];
            let upper = ident.to_ascii_uppercase();
            // Capture-avoiding substitution: respect shadowed names inside nested LET/LAMBDA.
            if bytes.get(i) == Some(&b'(') && (upper == "LET" || upper == "LAMBDA") {
                let rest = &expr[i + 1..];
                if let Some(close_idx) = find_matching_paren(rest) {
                    let inner = &rest[..close_idx];
                    let inner_args = split_top_level_args(inner);
                    if upper == "LET" && inner_args.len() >= 3 && inner_args.len() % 2 == 1 {
                        let mut active: Vec<(String, String)> = bindings.to_vec();
                        let mut rebuilt = Vec::with_capacity(inner_args.len());
                        let mut k = 0;
                        while k + 1 < inner_args.len() {
                            let param = inner_args[k].trim();
                            let val_expr = substitute_idents(&inner_args[k + 1], &active);
                            rebuilt.push(param.to_owned());
                            rebuilt.push(val_expr);
                            active.retain(|(name, _)| !name.eq_ignore_ascii_case(param));
                            k += 2;
                        }
                        let body_expr = substitute_idents(inner_args.last().unwrap(), &active);
                        rebuilt.push(body_expr);
                        out.push_str(ident);
                        out.push('(');
                        out.push_str(&rebuilt.join(","));
                        out.push(')');
                        i = i + 1 + close_idx + 1;
                        continue;
                    } else if upper == "LAMBDA" && inner_args.len() >= 2 {
                        let mut active: Vec<(String, String)> = bindings.to_vec();
                        let mut rebuilt = Vec::with_capacity(inner_args.len());
                        for param in &inner_args[..inner_args.len() - 1] {
                            let p = param.trim();
                            rebuilt.push(p.to_owned());
                            active.retain(|(name, _)| !name.eq_ignore_ascii_case(p));
                        }
                        let body_expr = substitute_idents(inner_args.last().unwrap(), &active);
                        rebuilt.push(body_expr);
                        out.push_str(ident);
                        out.push('(');
                        out.push_str(&rebuilt.join(","));
                        out.push(')');
                        i = i + 1 + close_idx + 1;
                        continue;
                    }
                }
            }
            if let Some((_, val)) = bindings
                .iter()
                .rev()
                .find(|(k, _)| k.eq_ignore_ascii_case(ident))
            {
                out.push_str(val);
            } else {
                out.push_str(ident);
            }
        } else {
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}
