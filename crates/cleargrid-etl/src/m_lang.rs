#![forbid(unsafe_code)]

//! Clean-room Power Query M `let ... in ...` script parser & lazy evaluator.

use std::collections::HashMap;

use engine_core::CellValue;

use crate::pipeline::{AggFn, EtlError, Predicate, QueryPlan, Step};
use crate::table::DataTable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MError {
    Syntax(String),
    UnknownBinding(String),
    UnsupportedFunction(String),
    Etl(EtlError),
}

impl std::fmt::Display for MError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(m) => write!(f, "M syntax error: {m}"),
            Self::UnknownBinding(b) => write!(f, "unknown M binding: '{b}'"),
            Self::UnsupportedFunction(n) => write!(f, "unsupported M function: '{n}'"),
            Self::Etl(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for MError {}

impl From<EtlError> for MError {
    fn from(e: EtlError) -> Self {
        Self::Etl(e)
    }
}

/// Evaluates a Power Query M `let ... in ...` expression into a materialized [`DataTable`].
///
/// Supported functions:
/// - `Table.FromCsv("...")`
/// - `Table.SelectColumns(src, {"Col1", "Col2"})`
/// - `Table.SelectRows(src, each [Col] > 100)` (`=`, `<>`, `>`, `>=`, `<`, `<=`)
/// - `Table.Sort(src, {"Col", Order.Descending | Order.Ascending})`
/// - `Table.FirstN(src, n)`
/// - `Table.Skip(src, n)`
/// - `Table.Distinct(src)`
/// - `Table.Group(src, {"KeyCol"}, {{"OutCol", each List.Sum([ValCol])}})`
pub fn eval_m_query(script: &str) -> Result<DataTable, MError> {
    let trimmed = script.trim();
    let rest = trimmed
        .strip_prefix("let")
        .or_else(|| trimmed.strip_prefix("LET"))
        .ok_or_else(|| MError::Syntax("expected leading 'let'".into()))?;
    let in_pos = find_top_level_keyword(rest, "in")
        .ok_or_else(|| MError::Syntax("expected 'in' clause".into()))?;
    let bindings_src = rest[..in_pos].trim();
    let result_name = rest[in_pos + 2..].trim();
    if result_name.is_empty() {
        return Err(MError::Syntax("missing result identifier after 'in'".into()));
    }

    let mut env: HashMap<String, QueryPlan> = HashMap::new();
    for raw_bind in split_top_level(bindings_src, ',') {
        let bind = raw_bind.trim();
        if bind.is_empty() {
            continue;
        }
        let Some(eq_pos) = bind.find('=') else {
            return Err(MError::Syntax(format!("expected '=' in binding '{bind}'")));
        };
        let name = bind[..eq_pos].trim().to_owned();
        let rhs = bind[eq_pos + 1..].trim();
        let plan = eval_m_expr(rhs, &env)?;
        env.insert(name, plan);
    }

    let final_plan = env
        .remove(result_name)
        .ok_or_else(|| MError::UnknownBinding(result_name.to_owned()))?;
    Ok(final_plan.collect()?)
}

fn eval_m_expr(expr: &str, env: &HashMap<String, QueryPlan>) -> Result<QueryPlan, MError> {
    let e = expr.trim();
    let Some(open) = e.find('(') else {
        return env
            .get(e)
            .cloned()
            .ok_or_else(|| MError::UnknownBinding(e.to_owned()));
    };
    if !e.ends_with(')') {
        return Err(MError::Syntax(format!("unclosed call '{e}'")));
    }
    let fn_name = e[..open].trim();
    let args_src = &e[open + 1..e.len() - 1];
    let args = split_top_level(args_src, ',');

    match fn_name {
        "Table.FromCsv" => {
            let csv = parse_string_lit(args.first().map(|s| s.trim()).unwrap_or(""))?;
            Ok(QueryPlan::from_csv(&csv))
        }
        "Table.SelectColumns" => {
            if args.len() < 2 {
                return Err(MError::Syntax("Table.SelectColumns requires 2 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let cols = parse_string_list(args[1])?;
            Ok(src.select_columns(cols))
        }
        "Table.SelectRows" => {
            if args.len() < 2 {
                return Err(MError::Syntax("Table.SelectRows requires 2 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let pred = parse_each_predicate(args[1])?;
            Ok(src.filter(pred))
        }
        "Table.Sort" => {
            if args.len() < 2 {
                return Err(MError::Syntax("Table.Sort requires 2 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let inner = args[1].trim().trim_start_matches('{').trim_end_matches('}');
            let parts = split_top_level(inner, ',');
            let col = parse_string_lit(parts.first().map(|s| s.trim()).unwrap_or(""))?;
            let desc = parts
                .get(1)
                .map(|s| s.trim().eq_ignore_ascii_case("Order.Descending"))
                .unwrap_or(false);
            Ok(src.sort_by(col, desc))
        }
        "Table.FirstN" => {
            if args.len() < 2 {
                return Err(MError::Syntax("Table.FirstN requires 2 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let n = args[1]
                .trim()
                .parse::<usize>()
                .map_err(|_| MError::Syntax("invalid integer for Table.FirstN".into()))?;
            Ok(src.take(n))
        }
        "Table.Skip" => {
            if args.len() < 2 {
                return Err(MError::Syntax("Table.Skip requires 2 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let n = args[1]
                .trim()
                .parse::<usize>()
                .map_err(|_| MError::Syntax("invalid integer for Table.Skip".into()))?;
            Ok(src.skip(n))
        }
        "Table.Distinct" => {
            let src = eval_m_expr(args.first().copied().unwrap_or(""), env)?;
            Ok(src.distinct())
        }
        "Table.Group" => {
            if args.len() < 3 {
                return Err(MError::Syntax("Table.Group requires 3 args".into()));
            }
            let src = eval_m_expr(args[0], env)?;
            let keys = parse_string_list(args[1])?;
            let key_col = keys
                .into_iter()
                .next()
                .ok_or_else(|| MError::Syntax("Table.Group needs a key column".into()))?;
            let agg_outer = args[2].trim().trim_start_matches('{').trim_end_matches('}').trim();
            let agg_inner = agg_outer.trim_start_matches('{').trim_end_matches('}').trim();
            let ap = split_top_level(agg_inner, ',');
            if ap.len() < 2 {
                return Err(MError::Syntax("Table.Group aggregate spec malformed".into()));
            }
            let out_col = parse_string_lit(ap[0].trim())?;
            let spec = ap[1].trim();
            let (agg, val_col) = parse_group_agg(spec)?;
            Ok(src.push(Step::GroupBy {
                key_col,
                value_col: val_col,
                agg,
                out_col,
            }))
        }
        other => Err(MError::UnsupportedFunction(other.to_owned())),
    }
}

fn parse_group_agg(spec: &str) -> Result<(AggFn, String), MError> {
    let body = spec
        .strip_prefix("each")
        .map(str::trim)
        .unwrap_or(spec);
    for (prefix, agg) in [
        ("List.Sum(", AggFn::Sum),
        ("List.Average(", AggFn::Avg),
        ("List.Count(", AggFn::Count),
        ("List.Min(", AggFn::Min),
        ("List.Max(", AggFn::Max),
    ] {
        if let Some(rest) = body.strip_prefix(prefix) {
            let inner = rest.trim_end_matches(')').trim();
            let col = inner
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_owned();
            return Ok((agg, col));
        }
    }
    Err(MError::Syntax(format!("unsupported aggregate expression '{spec}'")))
}

fn parse_each_predicate(src: &str) -> Result<Predicate, MError> {
    let body = src
        .trim()
        .strip_prefix("each")
        .map(str::trim)
        .unwrap_or(src.trim());
    let Some(close_br) = body.find(']') else {
        return Err(MError::Syntax(format!("expected [Column] in '{body}'")));
    };
    if !body.starts_with('[') {
        return Err(MError::Syntax(format!("expected leading '[' in '{body}'")));
    }
    let col = body[1..close_br].trim().to_owned();
    let rest = body[close_br + 1..].trim();
    for op in [">=", "<=", "<>", "=", ">", "<"] {
        if let Some(rhs_raw) = rest.strip_prefix(op) {
            let rhs = rhs_raw.trim();
            let is_str = rhs.starts_with('"') && rhs.ends_with('"');
            return match op {
                "=" => {
                    let val = if is_str {
                        CellValue::Text(parse_string_lit(rhs)?)
                    } else if let Ok(n) = rhs.parse::<f64>() {
                        CellValue::number(n)
                    } else {
                        CellValue::Text(rhs.to_owned())
                    };
                    Ok(Predicate::Eq { col, val })
                }
                "<>" => {
                    let val = if is_str {
                        CellValue::Text(parse_string_lit(rhs)?)
                    } else if let Ok(n) = rhs.parse::<f64>() {
                        CellValue::number(n)
                    } else {
                        CellValue::Text(rhs.to_owned())
                    };
                    Ok(Predicate::Neq { col, val })
                }
                ">" => Ok(Predicate::Gt {
                    col,
                    val: rhs.parse::<f64>().map_err(|_| MError::Syntax(format!("bad number '{rhs}'")))?,
                }),
                ">=" => Ok(Predicate::Gte {
                    col,
                    val: rhs.parse::<f64>().map_err(|_| MError::Syntax(format!("bad number '{rhs}'")))?,
                }),
                "<" => Ok(Predicate::Lt {
                    col,
                    val: rhs.parse::<f64>().map_err(|_| MError::Syntax(format!("bad number '{rhs}'")))?,
                }),
                "<=" => Ok(Predicate::Lte {
                    col,
                    val: rhs.parse::<f64>().map_err(|_| MError::Syntax(format!("bad number '{rhs}'")))?,
                }),
                _ => Err(MError::Syntax(format!("bad operator '{op}'"))),
            };
        }
    }
    Err(MError::Syntax(format!("missing comparison operator in '{body}'")))
}

fn parse_string_lit(raw: &str) -> Result<String, MError> {
    let t = raw.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Ok(t[1..t.len() - 1].replace("\"\"", "\"").replace("\\n", "\n"))
    } else {
        Err(MError::Syntax(format!("expected string literal, got '{t}'")))
    }
}

fn parse_string_list(raw: &str) -> Result<Vec<String>, MError> {
    let t = raw.trim();
    let inner = t
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| MError::Syntax(format!("expected list {{...}}, got '{t}'")))?;
    let mut out = Vec::new();
    for item in split_top_level(inner, ',') {
        let s = item.trim();
        if !s.is_empty() {
            out.push(parse_string_lit(s)?);
        }
    }
    Ok(out)
}

fn split_top_level(s: &str, delim: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0i32;
    let mut brace = 0i32;
    let mut in_str = false;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 2;
                    continue;
                }
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren -= 1,
            b'{' => brace += 1,
            b'}' => brace -= 1,
            _ if b == delim as u8 && paren == 0 && brace == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

fn find_top_level_keyword(s: &str, kw: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_str = false;
    let mut paren = 0i32;
    let mut brace = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 2;
                    continue;
                }
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren -= 1,
            b'{' => brace += 1,
            b'}' => brace -= 1,
            _ if paren == 0 && brace == 0 && s[i..].starts_with(kw) => {
                let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                let after = i + kw.len();
                let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
                if before_ok && after_ok {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}
