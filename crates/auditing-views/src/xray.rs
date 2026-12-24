#![forbid(unsafe_code)]

//! X-Ray Formula Debugger: expands live cell references, ranges, nested functions,
//! and `LET`/`LAMBDA`, pinpointing the exact sub-expression node where an error originated.

use crate::stepper::evaluate_formula_steps;

const ERROR_CODES: &[&str] = &[
    "#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!",
];

/// A single evaluated node in an X-Ray Formula Debugger trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XRayNode {
    pub expression: String,
    pub kind: String,
    pub value: String,
    pub error: Option<String>,
}

/// Complete step-by-step X-Ray trace for a formula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XRayTrace {
    pub formula: String,
    pub steps: Vec<XRayNode>,
    pub final_value: String,
    pub error_origin: Option<XRayNode>,
}

impl XRayTrace {
    pub fn to_json(&self) -> String {
        let steps_json = self
            .steps
            .iter()
            .map(node_to_json)
            .collect::<Vec<_>>()
            .join(",");
        let origin_json = match &self.error_origin {
            Some(n) => node_to_json(n),
            None => "null".to_owned(),
        };
        format!(
            "{{\"formula\":\"{}\",\"final_value\":\"{}\",\"error_origin\":{origin_json},\"steps\":[{steps_json}]}}",
            json_escape(&self.formula),
            json_escape(&self.final_value)
        )
    }
}

fn node_to_json(n: &XRayNode) -> String {
    let err = match &n.error {
        Some(e) => format!("\"{}\"", json_escape(e)),
        None => "null".to_owned(),
    };
    format!(
        "{{\"expression\":\"{}\",\"kind\":\"{}\",\"value\":\"{}\",\"error\":{err}}}",
        json_escape(&n.expression),
        json_escape(&n.kind),
        json_escape(&n.value)
    )
}

fn detect_error(s: &str) -> Option<String> {
    let up = s.trim().to_ascii_uppercase();
    for &code in ERROR_CODES {
        if up == code || up.starts_with(code) {
            return Some(code.to_owned());
        }
    }
    None
}

/// Traces a formula against live cell values and a formula evaluator callback.
pub fn xray_trace_formula<F, E>(formula: &str, mut lookup_cell: F, mut eval_fn: E) -> XRayTrace
where
    F: FnMut(&str) -> Option<String>,
    E: FnMut(&str) -> String,
{
    let orig = formula.trim().to_owned();
    let mut current = orig.strip_prefix('=').unwrap_or(&orig).trim().to_owned();
    let mut steps = Vec::new();
    let mut error_origin: Option<XRayNode> = None;

    // Pass 1: expand ranges (A1:A3) and live cell references outside string literals.
    let (expanded, ref_steps, ref_err) = expand_refs_and_ranges(&current, &mut lookup_cell);
    for st in ref_steps {
        if error_origin.is_none() && st.error.is_some() {
            error_origin = Some(st.clone());
        }
        steps.push(st);
    }
    current = expanded;

    // Pass 2: iteratively reduce innermost function calls (`FUNC(...)`, `LET(...)`, `LAMBDA(...)(...)`).
    for _ in 0..64 {
        let Some((start, end, kind, expr)) = find_innermost_call(&current) else {
            break;
        };
        let val = eval_fn(&format!("={expr}"));
        let err = detect_error(&val);
        let node = XRayNode {
            expression: expr,
            kind: kind.to_owned(),
            value: val.clone(),
            error: err.clone(),
        };
        if error_origin.is_none() && node.error.is_some() {
            error_origin = Some(node.clone());
        }
        steps.push(node);
        current.replace_range(start..end, &val);
        if err.is_some() {
            break;
        }
    }

    // Pass 3: evaluate final expression (or arithmetic steps if no error yet).
    let final_value = if let Some(ref orig_err) = error_origin {
        orig_err.error.clone().unwrap_or_else(|| orig_err.value.clone())
    } else if let Some(e) = ref_err {
        e
    } else {
        // Use arithmetic stepper if the remaining expression is pure arithmetic.
        let arith_steps = evaluate_formula_steps(&format!("={current}"), |r| {
            lookup_cell(r).and_then(|v| v.parse::<f64>().ok())
        });
        if arith_steps.len() > 1 || arith_steps.last().is_some_and(|s| detect_error(&s.result).is_some()) {
            for st in &arith_steps {
                let err = detect_error(&st.result);
                let node = XRayNode {
                    expression: st.underlined.clone(),
                    kind: "op".to_owned(),
                    value: st.result.clone(),
                    error: err.clone(),
                };
                if error_origin.is_none() && node.error.is_some() {
                    error_origin = Some(node.clone());
                }
                steps.push(node);
            }
            arith_steps
                .last()
                .map(|s| s.result.clone())
                .unwrap_or_else(|| eval_fn(&format!("={current}")))
        } else {
            let fv = eval_fn(&format!("={current}"));
            let err = detect_error(&fv);
            if err.is_some() && error_origin.is_none() {
                error_origin = Some(XRayNode {
                    expression: current.clone(),
                    kind: "error".to_owned(),
                    value: fv.clone(),
                    error: err,
                });
            }
            fv
        }
    };

    XRayTrace {
        formula: orig,
        steps,
        final_value,
        error_origin,
    }
}

fn expand_refs_and_ranges<F: FnMut(&str) -> Option<String>>(
    expr: &str,
    lookup: &mut F,
) -> (String, Vec<XRayNode>, Option<String>) {
    let mut out = String::with_capacity(expr.len());
    let mut steps = Vec::new();
    let mut first_err = None;
    let bytes = expr.as_bytes();
    let mut i = 0;
    let mut in_str = false;

    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            out.push('"');
            i += 1;
            continue;
        }
        if !in_str && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'$') {
            let start = i;
            // Collect identifier/reference token possibly including `Sheet!` and `:EndRef`.
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'$'
                    || bytes[i] == b'!'
                    || bytes[i] == b'_'
                    || bytes[i] == b'.'
                    || bytes[i] == b':')
            {
                i += 1;
            }
            let tok = &expr[start..i];
            let is_func = bytes.get(i) == Some(&b'(');
            if !is_func {
                if let Some((a, b)) = tok.split_once(':') {
                    if is_a1_ref(a) && is_a1_ref(b) {
                        let expanded = expand_range(a, b, lookup);
                        let err = expanded.iter().find_map(|v| detect_error(v));
                        let lit = format!("{{{}}}", expanded.join(","));
                        if first_err.is_none() {
                            first_err = err.clone();
                        }
                        steps.push(XRayNode {
                            expression: tok.to_owned(),
                            kind: "range".to_owned(),
                            value: lit.clone(),
                            error: err,
                        });
                        out.push_str(&lit);
                        continue;
                    }
                } else if is_a1_ref(tok) {
                    // Don't expand LET parameter names if followed by `,` inside LET? Leave pure A1 refs expandable.
                    let val = lookup(tok).unwrap_or_else(|| "0".to_owned());
                    let err = detect_error(&val);
                    if first_err.is_none() {
                        first_err = err.clone();
                    }
                    steps.push(XRayNode {
                        expression: tok.to_owned(),
                        kind: "ref".to_owned(),
                        value: val.clone(),
                        error: err,
                    });
                    out.push_str(&val);
                    continue;
                }
            }
            out.push_str(tok);
            continue;
        }
        let ch = expr[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, steps, first_err)
}

fn is_a1_ref(s: &str) -> bool {
    let cell = s.rsplit_once('!').map_or(s, |(_, c)| c);
    let clean: String = cell.chars().filter(|c| *c != '$').collect();
    let Some(split) = clean.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let col = &clean[..split];
    let row = &clean[split..];
    !col.is_empty()
        && col.len() <= 3
        && col.bytes().all(|b| b.is_ascii_alphabetic())
        && !row.is_empty()
        && row.bytes().all(|b| b.is_ascii_digit())
}

fn parse_a1(s: &str) -> Option<(u32, u32)> {
    let clean: String = s.chars().filter(|c| *c != '$').collect();
    let split = clean.find(|c: char| c.is_ascii_digit())?;
    let mut col = 0u32;
    for b in clean[..split].bytes() {
        col = col * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1;
    }
    let row = clean[split..].parse::<u32>().ok()?;
    Some((row, col))
}

fn col_label(mut col: u32) -> String {
    let mut buf = Vec::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        buf.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    buf.into_iter().rev().collect()
}

fn expand_range<F: FnMut(&str) -> Option<String>>(a: &str, b: &str, lookup: &mut F) -> Vec<String> {
    let (prefix, ca) = a.rsplit_once('!').map_or(("", a), |(p, c)| (p, c));
    let (_, cb) = b.rsplit_once('!').map_or(("", b), |(p, c)| (p, c));
    let (Some((r1, c1)), Some((r2, c2))) = (parse_a1(ca), parse_a1(cb)) else {
        return vec![];
    };
    let mut vals = Vec::new();
    for r in r1.min(r2)..=r1.max(r2) {
        for c in c1.min(c2)..=c1.max(c2) {
            let key = if prefix.is_empty() {
                format!("{}{r}", col_label(c))
            } else {
                format!("{prefix}!{}{r}", col_label(c))
            };
            vals.push(lookup(&key).unwrap_or_else(|| "0".to_owned()));
            if vals.len() >= 256 {
                return vals;
            }
        }
    }
    vals
}

fn find_innermost_call(expr: &str) -> Option<(usize, usize, &'static str, String)> {
    let bytes = expr.as_bytes();
    let mut in_str = false;
    let mut stack: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if !in_str && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            if bytes.get(i) == Some(&b'(') {
                let name = expr[start..i].to_ascii_uppercase();
                let kind = match name.as_str() {
                    "LET" => "let",
                    "LAMBDA" => "lambda",
                    _ => "func",
                };
                stack.push((start, i, kind));
                i += 1;
                continue;
            }
            continue;
        }
        if !in_str && bytes[i] == b')' {
            if let Some((start, _open, kind)) = stack.pop() {
                let mut end = i + 1;
                // Include trailing `(...)` for immediately applied `LAMBDA(...)(...)`.
                if kind == "lambda" && bytes.get(end) == Some(&b'(') {
                    let mut d = 0usize;
                    let mut s = false;
                    let mut j = end;
                    while j < bytes.len() {
                        if bytes[j] == b'"' {
                            s = !s;
                        } else if !s {
                            if bytes[j] == b'(' {
                                d += 1;
                            } else if bytes[j] == b')' {
                                d -= 1;
                                if d == 0 {
                                    end = j + 1;
                                    break;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                return Some((start, end, kind, expr[start..end].to_owned()));
            }
        }
        i += 1;
    }
    None
}

fn json_escape(val: &str) -> String {
    let mut esc = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\r' => esc.push_str("\\r"),
            '\t' => esc.push_str("\\t"),
            c => esc.push(c),
        }
    }
    esc
}
