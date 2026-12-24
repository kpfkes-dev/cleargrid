#![forbid(unsafe_code)]

//! Instant Workbook Risk X-Ray: fast single-pass audit on workbook open flagging
//! errors, circular references, volatile functions, external links, hardcoded magic
//! numbers in formulas, and hidden sheets.

use std::collections::{BTreeMap, BTreeSet};

const ERROR_CODES: &[&str] = &[
    "#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!",
];

const VOLATILE_FNS: &[&str] = &[
    "NOW", "TODAY", "RAND", "RANDBETWEEN", "OFFSET", "INDIRECT", "INFO", "CELL",
];

const NETWORK_FNS: &[&str] = &[
    "WEBSERVICE", "IMPORTCSV", "IMPORTTEXT", "IMPORTHTML", "IMPORTXML", "IMPORTRANGE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskSeverity {
    Info,
    Warning,
    Critical,
}

impl RiskSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskFinding {
    pub severity: RiskSeverity,
    pub category: String,
    pub location: String,
    pub message: String,
}

/// Lightweight sheet snapshot passed to `audit_workbook_risk`.
#[derive(Debug, Clone)]
pub struct RiskSheetInput {
    pub name: String,
    pub hidden: bool,
    /// `(cell_ref, raw_value_or_formula)` pairs.
    pub cells: Vec<(String, String)>,
}

/// Summary report emitted by the 1-second workbook risk audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskReport {
    pub risk_score: u8,
    pub formula_count: usize,
    pub error_cells: usize,
    pub volatile_formulas: usize,
    pub hardcoded_in_formulas: usize,
    pub circular_refs: usize,
    pub external_links: usize,
    pub hidden_sheets: usize,
    pub findings: Vec<RiskFinding>,
}

impl RiskReport {
    pub fn to_json(&self) -> String {
        let items = self
            .findings
            .iter()
            .map(|f| {
                format!(
                    "{{\"severity\":\"{}\",\"category\":\"{}\",\"location\":\"{}\",\"message\":\"{}\"}}",
                    f.severity.as_str(),
                    json_escape(&f.category),
                    json_escape(&f.location),
                    json_escape(&f.message)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"risk_score\":{},\"formula_count\":{},\"error_cells\":{},\"volatile_formulas\":{},\"hardcoded_in_formulas\":{},\"circular_refs\":{},\"external_links\":{},\"hidden_sheets\":{},\"findings\":[{items}]}}",
            self.risk_score,
            self.formula_count,
            self.error_cells,
            self.volatile_formulas,
            self.hardcoded_in_formulas,
            self.circular_refs,
            self.external_links,
            self.hidden_sheets
        )
    }
}

/// Runs a fast workbook-wide risk audit and returns a scored `RiskReport`.
pub fn audit_workbook_risk(sheets: &[RiskSheetInput]) -> RiskReport {
    let mut findings = Vec::new();
    let mut formula_count = 0usize;
    let mut error_cells = 0usize;
    let mut volatile_formulas = 0usize;
    let mut hardcoded_in_formulas = 0usize;
    let mut external_links = 0usize;
    let mut hidden_sheets = 0usize;

    // Dependency graph for cycle detection: `"Sheet!A1"` -> set of `"Sheet!B1"`.
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for sh in sheets {
        if sh.hidden {
            hidden_sheets += 1;
            findings.push(RiskFinding {
                severity: RiskSeverity::Info,
                category: "hidden_sheet".to_owned(),
                location: sh.name.clone(),
                message: format!("Sheet '{}' is hidden", sh.name),
            });
        }

        for (cell_ref, raw) in &sh.cells {
            let loc = format!("{}!{}", sh.name, cell_ref.to_ascii_uppercase());
            let trimmed = raw.trim();
            let upper = trimmed.to_ascii_uppercase();

            // 1. Error literals
            if let Some(&err) = ERROR_CODES.iter().find(|&&c| upper == c) {
                error_cells += 1;
                let sev = if matches!(err, "#REF!" | "#DIV/0!" | "#VALUE!") {
                    RiskSeverity::Critical
                } else {
                    RiskSeverity::Warning
                };
                findings.push(RiskFinding {
                    severity: sev,
                    category: "error_cell".to_owned(),
                    location: loc,
                    message: format!("Cell contains error {err}"),
                });
                continue;
            }

            if !trimmed.starts_with('=') {
                continue;
            }
            formula_count += 1;

            // 2. Inline error codes inside formula
            if let Some(&err) = ERROR_CODES.iter().find(|&&c| upper.contains(c)) {
                error_cells += 1;
                findings.push(RiskFinding {
                    severity: RiskSeverity::Critical,
                    category: "formula_error".to_owned(),
                    location: loc.clone(),
                    message: format!("Formula references error literal {err}"),
                });
            }

            // 3. Volatile functions
            if let Some(vf) = find_called_fn(&upper, VOLATILE_FNS) {
                volatile_formulas += 1;
                findings.push(RiskFinding {
                    severity: RiskSeverity::Warning,
                    category: "volatile".to_owned(),
                    location: loc.clone(),
                    message: format!("Volatile function {vf}() triggers full recalc"),
                });
            }

            // 4. External workbook / network links
            let has_ext_book = upper.contains('[') && upper.contains(']');
            let has_url = upper.contains("HTTP://") || upper.contains("HTTPS://");
            let net_fn = find_called_fn(&upper, NETWORK_FNS);
            if has_ext_book || has_url || net_fn.is_some() {
                external_links += 1;
                findings.push(RiskFinding {
                    severity: RiskSeverity::Warning,
                    category: "external_link".to_owned(),
                    location: loc.clone(),
                    message: "Formula depends on external workbook or network resource".to_owned(),
                });
            }

            // 5. Hardcoded magic numbers inside formula
            if has_magic_number(&trimmed[1..]) {
                hardcoded_in_formulas += 1;
                findings.push(RiskFinding {
                    severity: RiskSeverity::Info,
                    category: "hardcoded_constant".to_owned(),
                    location: loc.clone(),
                    message: "Formula embeds hardcoded numeric constant".to_owned(),
                });
            }

            // 6. Collect same-sheet/cross-sheet edges for cycle detection
            let deps = extract_refs(&sh.name, &trimmed[1..]);
            if !deps.is_empty() {
                edges.insert(loc, deps);
            }
        }
    }

    // Detect circular references via iterative 3-color DFS.
    let cycle_nodes = find_cycle_nodes(&edges);
    let circular_refs = cycle_nodes.len();
    for node in cycle_nodes {
        findings.push(RiskFinding {
            severity: RiskSeverity::Critical,
            category: "circular_ref".to_owned(),
            location: node.clone(),
            message: format!("Circular dependency involves {node}"),
        });
    }

    let raw_score = error_cells * 20
        + circular_refs * 25
        + volatile_formulas * 5
        + external_links * 8
        + hardcoded_in_formulas * 2
        + hidden_sheets * 3;
    let risk_score = raw_score.min(100) as u8;

    RiskReport {
        risk_score,
        formula_count,
        error_cells,
        volatile_formulas,
        hardcoded_in_formulas,
        circular_refs,
        external_links,
        hidden_sheets,
        findings,
    }
}

fn find_called_fn<'a>(upper_formula: &str, fns: &'a [&'a str]) -> Option<&'a str> {
    let bytes = upper_formula.as_bytes();
    for &name in fns {
        let mut from = 0;
        while let Some(pos) = upper_formula[from..].find(name) {
            let abs = from + pos;
            let prev_ok = abs == 0
                || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
            let end = abs + name.len();
            if prev_ok && bytes.get(end) == Some(&b'(') {
                return Some(name);
            }
            from = end;
        }
    }
    None
}

fn has_magic_number(body: &str) -> bool {
    let bytes = body.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if !in_str && bytes[i].is_ascii_digit() {
            let prev_is_ident = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'$');
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if !prev_is_ident {
                if let Ok(n) = body[start..i].parse::<f64>() {
                    let benign = matches!(n, 0.0 | 1.0 | 2.0 | 10.0 | 100.0 | 1000.0);
                    if !benign {
                        return true;
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    false
}

fn extract_refs(default_sheet: &str, body: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if !in_str && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'$') {
            let start = i;
            if bytes[i] == b'$' {
                i += 1;
            }
            let col_start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            let col_end = i;
            if col_end > col_start && col_end - col_start <= 3 {
                if i < bytes.len() && bytes[i] == b'$' {
                    i += 1;
                }
                let row_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let row_end = i;
                let prev_ok = start == 0
                    || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
                let next_ok =
                    i >= bytes.len() || !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'(');
                if row_end > row_start && prev_ok && next_ok {
                    let clean: String = body[col_start..row_end]
                        .chars()
                        .filter(|c| *c != '$')
                        .collect::<String>()
                        .to_ascii_uppercase();
                    out.insert(format!("{default_sheet}!{clean}"));
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

fn find_cycle_nodes(edges: &BTreeMap<String, BTreeSet<String>>) -> BTreeSet<String> {
    // 0 = unvisited, 1 = on stack, 2 = done
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    let mut cycles = BTreeSet::new();

    for start in edges.keys() {
        if color.get(start.as_str()).copied().unwrap_or(0) != 0 {
            continue;
        }
        let mut stack: Vec<(&str, Vec<&str>)> = Vec::new();
        let nexts = edges
            .get(start)
            .map(|s| s.iter().map(String::as_str).collect())
            .unwrap_or_default();
        color.insert(start.as_str(), 1);
        stack.push((start.as_str(), nexts));

        while let Some((node, rem)) = stack.last_mut() {
            if let Some(nxt) = rem.pop() {
                match color.get(nxt).copied().unwrap_or(0) {
                    1 => {
                        cycles.insert((*node).to_owned());
                        cycles.insert(nxt.to_owned());
                    }
                    0 if edges.contains_key(nxt) => {
                        color.insert(nxt, 1);
                        let nn = edges
                            .get(nxt)
                            .map(|s| s.iter().map(String::as_str).collect())
                            .unwrap_or_default();
                        stack.push((nxt, nn));
                    }
                    _ => {}
                }
            } else {
                color.insert(*node, 2);
                stack.pop();
            }
        }
    }
    cycles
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
