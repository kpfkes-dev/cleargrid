#![forbid(unsafe_code)]

//! Excel-compatible `CUBE*` functions evaluated over an [`OlapModel`].

use std::collections::BTreeSet;

use engine_core::{CellError, CellValue};

use crate::dax::{eval_dax, FilterCond, OlapModel};

/// `CUBEVALUE(connection, member_or_measure, ...)`
/// Accepts MDX-style measure `[Measures].[Name]` and member slicers `[Table].[Col].[Value]`.
pub fn cube_value(model: &OlapModel, args: &[&str]) -> CellValue {
    let mut measure_name: Option<String> = None;
    let mut filters = Vec::new();

    for &raw in args {
        let s = raw.trim();
        if let Some(m) = parse_measure_ref(s) {
            measure_name = Some(m);
        } else if let Some(fc) = parse_member_filter(s) {
            filters.push(fc);
        } else {
            return CellValue::Error(CellError::Value);
        }
    }

    let Some(m) = measure_name else {
        return CellValue::Error(CellError::Na);
    };
    match eval_dax(model, &format!("[{m}]"), &filters) {
        Ok(v) => v,
        Err(_) => CellValue::Error(CellError::Na),
    }
}

/// `CUBEMEMBER(connection, member_expr, [caption])`
pub fn cube_member(model: &OlapModel, member_expr: &str, caption: Option<&str>) -> CellValue {
    if parse_measure_ref(member_expr).is_some() {
        return CellValue::Text(caption.unwrap_or(member_expr).to_owned());
    }
    let Some(fc) = parse_member_filter(member_expr) else {
        return CellValue::Error(CellError::Value);
    };
    let Some(tbl) = model.table(&fc.table) else {
        return CellValue::Error(CellError::Na);
    };
    let Some(col) = tbl.col(&fc.col) else {
        return CellValue::Error(CellError::Na);
    };
    let exists = (0..tbl.row_count)
        .filter_map(|r| col.get_key(r))
        .any(|k| k.eq_ignore_ascii_case(&fc.val));
    if exists {
        CellValue::Text(caption.unwrap_or(&fc.val).to_owned())
    } else {
        CellValue::Error(CellError::Na)
    }
}

/// Returns sorted distinct members for `[Table].[Col].Members`.
pub fn cube_set_members(model: &OlapModel, set_expr: &str) -> Result<Vec<String>, CellError> {
    let parts: Vec<&str> = set_expr.trim().split('.').collect();
    if parts.len() != 3 || !parts[2].eq_ignore_ascii_case("Members") {
        return Err(CellError::Value);
    }
    let table = parts[0].trim_matches(|c| c == '[' || c == ']');
    let col = parts[1].trim_matches(|c| c == '[' || c == ']');
    let tbl = model.table(table).ok_or(CellError::Na)?;
    let c = tbl.col(col).ok_or(CellError::Na)?;
    let mut set = BTreeSet::new();
    for r in 0..tbl.row_count {
        if let Some(k) = c.get_key(r) {
            set.insert(k);
        }
    }
    Ok(set.into_iter().collect())
}

/// `CUBESETCOUNT(set_expr)`
pub fn cube_set_count(model: &OlapModel, set_expr: &str) -> CellValue {
    match cube_set_members(model, set_expr) {
        Ok(members) => CellValue::number(members.len() as f64),
        Err(e) => CellValue::Error(e),
    }
}

/// `CUBERANKEDMEMBER(connection, set_expr, rank, [caption])`
pub fn cube_ranked_member(
    model: &OlapModel,
    set_expr: &str,
    rank: usize,
    caption: Option<&str>,
) -> CellValue {
    if rank == 0 {
        return CellValue::Error(CellError::Value);
    }
    match cube_set_members(model, set_expr) {
        Ok(members) => match members.get(rank - 1) {
            Some(m) => CellValue::Text(caption.unwrap_or(m).to_owned()),
            None => CellValue::Error(CellError::Na),
        },
        Err(e) => CellValue::Error(e),
    }
}

fn parse_measure_ref(s: &str) -> Option<String> {
    let rest = s.strip_prefix("[Measures].[")?.strip_suffix(']')?;
    if rest.is_empty() { None } else { Some(rest.to_owned()) }
}

fn parse_member_filter(s: &str) -> Option<FilterCond> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let table = parts[0].trim().strip_prefix('[')?.strip_suffix(']')?.to_owned();
    let col = parts[1].trim().strip_prefix('[')?.strip_suffix(']')?.to_owned();
    let val = parts[2].trim().strip_prefix('[')?.strip_suffix(']')?.to_owned();
    Some(FilterCond { table, col, op: "=".into(), val })
}
