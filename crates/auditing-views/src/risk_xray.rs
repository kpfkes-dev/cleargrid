#![forbid(unsafe_code)]

//! Instant Workbook Risk X-Ray: fast single-pass audit on workbook open flagging
//! errors, circular references, volatile functions, external links, hardcoded magic
//! numbers in formulas, and hidden sheets.

use std::collections::{BTreeMap, BTreeSet};

pub const RISK_BASELINE_VERSION: u32 = 1;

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

    fn sort_rank(self) -> u8 {
        match self {
            Self::Critical => 0,
            Self::Warning => 1,
            Self::Info => 2,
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

impl RiskFinding {
    /// Splits `location` into `(sheet, cell)`. Sheet-level findings (e.g. `hidden_sheet`)
    /// return `(sheet, "")`.
    pub fn sheet_and_cell(&self) -> (&str, &str) {
        match self.location.split_once('!') {
            Some((sheet, cell)) => (sheet, cell),
            None => (self.location.as_str(), ""),
        }
    }
}

/// Deterministic fingerprint entry stored in a Risk X-Ray baseline JSON file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RiskBaselineEntry {
    pub sheet: String,
    pub location: String,
    pub kind: String,
    pub severity: String,
}

impl RiskBaselineEntry {
    pub fn from_finding(finding: &RiskFinding) -> Self {
        let (sheet, cell) = finding.sheet_and_cell();
        Self {
            sheet: sheet.to_owned(),
            location: cell.to_owned(),
            kind: finding.category.clone(),
            severity: finding.severity.as_str().to_owned(),
        }
    }
}

/// Deterministic baseline of acknowledged Risk X-Ray findings for CI regression gating.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RiskBaseline {
    pub version: u32,
    pub entries: BTreeSet<RiskBaselineEntry>,
}

impl RiskBaseline {
    pub fn new() -> Self {
        Self {
            version: RISK_BASELINE_VERSION,
            entries: BTreeSet::new(),
        }
    }

    pub fn from_report(report: &RiskReport) -> Self {
        let mut baseline = Self::new();
        for finding in &report.findings {
            baseline
                .entries
                .insert(RiskBaselineEntry::from_finding(finding));
        }
        baseline
    }

    pub fn contains(&self, finding: &RiskFinding) -> bool {
        let (sheet, cell) = finding.sheet_and_cell();
        self.entries
            .iter()
            .any(|e| e.sheet == sheet && e.location == cell && e.kind == finding.category)
    }

    /// Splits `report.findings` into `(new_findings, acked_findings)`.
    pub fn partition<'a>(
        &self,
        report: &'a RiskReport,
    ) -> (Vec<&'a RiskFinding>, Vec<&'a RiskFinding>) {
        let mut new_findings = Vec::new();
        let mut acked_findings = Vec::new();
        for f in &report.findings {
            if self.contains(f) {
                acked_findings.push(f);
            } else {
                new_findings.push(f);
            }
        }
        (new_findings, acked_findings)
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{{\n  \"version\": {},\n  \"entries\": [",
            self.version.max(RISK_BASELINE_VERSION)
        ));
        if !self.entries.is_empty() {
            out.push('\n');
            let total = self.entries.len();
            for (idx, e) in self.entries.iter().enumerate() {
                let comma = if idx + 1 < total { "," } else { "" };
                out.push_str(&format!(
                    "    {{\"sheet\":\"{}\",\"location\":\"{}\",\"kind\":\"{}\",\"severity\":\"{}\"}}{comma}\n",
                    json_escape(&e.sheet),
                    json_escape(&e.location),
                    json_escape(&e.kind),
                    json_escape(&e.severity),
                ));
            }
            out.push_str("  ");
        }
        out.push_str("]\n}\n");
        out
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut p = JsonParser::new(text);
        p.skip_ws();
        p.expect_byte(b'{')?;
        let mut version: Option<u32> = None;
        let mut entries = BTreeSet::new();
        let mut saw_entries = false;
        loop {
            p.skip_ws();
            if p.peek() == Some(b'}') {
                p.pos += 1;
                break;
            }
            let key = p.parse_string()?;
            p.skip_ws();
            p.expect_byte(b':')?;
            p.skip_ws();
            match key.as_str() {
                "version" => {
                    version = Some(p.parse_u32()?);
                }
                "entries" => {
                    saw_entries = true;
                    p.expect_byte(b'[')?;
                    loop {
                        p.skip_ws();
                        if p.peek() == Some(b']') {
                            p.pos += 1;
                            break;
                        }
                        entries.insert(parse_baseline_entry(&mut p)?);
                        p.skip_ws();
                        match p.peek() {
                            Some(b',') => p.pos += 1,
                            Some(b']') => {
                                p.pos += 1;
                                break;
                            }
                            _ => return Err("expected ',' or ']' in baseline entries".to_owned()),
                        }
                    }
                }
                other => return Err(format!("unexpected baseline field: {other}")),
            }
            p.skip_ws();
            match p.peek() {
                Some(b',') => p.pos += 1,
                Some(b'}') => {
                    p.pos += 1;
                    break;
                }
                _ => return Err("expected ',' or '}' in baseline object".to_owned()),
            }
        }
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err("trailing content after baseline JSON".to_owned());
        }
        let ver = version.unwrap_or(RISK_BASELINE_VERSION);
        if ver != RISK_BASELINE_VERSION {
            return Err(format!("unsupported baseline version: {ver}"));
        }
        if !saw_entries {
            return Err("missing 'entries' array in baseline JSON".to_owned());
        }
        Ok(Self {
            version: ver,
            entries,
        })
    }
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
    audit_workbook_risk_with_errors(sheets, &[])
}

/// Runs a workbook-wide risk audit including evaluated formula error tuples
/// `(sheet_name, cell_ref, error_code)` without double-counting literal error cells.
pub fn audit_workbook_risk_with_errors(
    sheets: &[RiskSheetInput],
    evaluated_errors: &[(String, String, String)],
) -> RiskReport {
    let mut findings = Vec::new();
    let mut formula_count = 0usize;
    let mut error_cells = 0usize;
    let mut volatile_formulas = 0usize;
    let mut hardcoded_in_formulas = 0usize;
    let mut external_links = 0usize;
    let mut hidden_sheets = 0usize;
    let mut flagged_error_locs: BTreeSet<String> = BTreeSet::new();

    // Dependency graph for cycle detection: `"Sheet!A1"` -> set of `"Sheet!B1"`.
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let sheet_names: BTreeMap<String, String> = sheets
        .iter()
        .map(|s| (s.name.to_lowercase(), s.name.clone()))
        .collect();
    let mut formula_coords: BTreeMap<String, Vec<(u32, u32, String)>> = BTreeMap::new();
    for sh in sheets {
        let mut coords = Vec::new();
        for (cell_ref, raw) in &sh.cells {
            if raw.trim().starts_with('=') {
                let clean = cell_ref.to_ascii_uppercase();
                if let Some((r, c)) = parse_cell_coords(&clean) {
                    coords.push((r, c, clean));
                }
            }
        }
        if !coords.is_empty() {
            formula_coords.insert(sh.name.clone(), coords);
        }
    }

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
                flagged_error_locs.insert(loc.clone());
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

            let body_no_strings = strip_string_literals(&trimmed[1..]);
            let body_no_quoted = strip_single_quoted_names(&body_no_strings);
            let upper_no_strings = body_no_strings.to_ascii_uppercase();
            let upper_no_quoted = body_no_quoted.to_ascii_uppercase();

            // 2. Inline error codes inside formula (ignoring string literals)
            if let Some(&err) = ERROR_CODES.iter().find(|&&c| upper_no_strings.contains(c)) {
                error_cells += 1;
                flagged_error_locs.insert(loc.clone());
                findings.push(RiskFinding {
                    severity: RiskSeverity::Critical,
                    category: "formula_error".to_owned(),
                    location: loc.clone(),
                    message: format!("Formula references error literal {err}"),
                });
            }

            // 3. Volatile functions (ignoring string literals and single-quoted sheet names)
            if let Some(vf) = find_called_fn(&upper_no_quoted, VOLATILE_FNS) {
                volatile_formulas += 1;
                findings.push(RiskFinding {
                    severity: RiskSeverity::Warning,
                    category: "volatile".to_owned(),
                    location: loc.clone(),
                    message: format!("Volatile function {vf}() triggers full recalc"),
                });
            }

            // 4. External workbook / network links (ignoring string literals and table structured refs)
            let has_ext_book = has_external_workbook_ref(&body_no_strings);
            let has_url =
                upper_no_strings.contains("HTTP://") || upper_no_strings.contains("HTTPS://");
            let net_fn = find_called_fn(&upper_no_quoted, NETWORK_FNS);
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
            let deps = extract_refs(&sh.name, &trimmed[1..], &sheet_names, &formula_coords);
            if !deps.is_empty() {
                edges.insert(loc, deps);
            }
        }
    }

    // Include evaluated/cached formula errors not already flagged as literals.
    for (sheet, cell_ref, err_code) in evaluated_errors {
        let loc = format!("{sheet}!{}", cell_ref.to_ascii_uppercase());
        if !flagged_error_locs.insert(loc.clone()) {
            continue;
        }
        let upper = err_code.trim().to_ascii_uppercase();
        if !ERROR_CODES.contains(&upper.as_str()) {
            continue;
        }
        error_cells += 1;
        let sev = if matches!(upper.as_str(), "#REF!" | "#DIV/0!" | "#VALUE!") {
            RiskSeverity::Critical
        } else {
            RiskSeverity::Warning
        };
        findings.push(RiskFinding {
            severity: sev,
            category: "formula_error".to_owned(),
            location: loc,
            message: format!("Formula evaluates to error {upper}"),
        });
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

    // Deterministic canonical ordering for stable CLI diffs and baselines.
    findings.sort_by(|a, b| {
        a.location
            .cmp(&b.location)
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.severity.sort_rank().cmp(&b.severity.sort_rank()))
            .then_with(|| a.message.cmp(&b.message))
    });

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

/// Replaces the contents of Excel double-quoted string literals (`"..."`, with `""` escapes)
/// with empty quotes `""` so downstream lexical scans never match inside strings.
fn strip_string_literals(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    let mut in_str = false;
    while let Some(ch) = chars.next() {
        if in_str {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                } else {
                    in_str = false;
                    out.push('"');
                }
            }
        } else if ch == '"' {
            in_str = true;
            out.push('"');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Replaces the contents of Excel single-quoted sheet names (`'...'`, with `''` escapes)
/// with empty quotes `''` so lexical function scans ignore sheet names like `'NOW('!A1`.
fn strip_single_quoted_names(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    let mut in_quoted = false;
    while let Some(ch) = chars.next() {
        if in_quoted {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    in_quoted = false;
                    out.push('\'');
                }
            }
        } else if ch == '\'' {
            in_quoted = true;
            out.push('\'');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Detects external workbook references (`[Book.xlsx]Sheet1!A1`, `'[Book.xlsx]Sheet 1'!A1`,
/// `[1]Sheet1!A1`) without flagging structured table references (`Table1[Sales]`).
fn has_external_workbook_ref(body_no_strings: &str) -> bool {
    let bytes = body_no_strings.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            // Single-quoted sheet prefix: `'[Book.xlsx]Sheet 1'!A1`
            i += 1;
            let mut saw_bracket_pair = false;
            let mut bracket_depth = 0usize;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    if bytes.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    if saw_bracket_pair && bytes.get(i) == Some(&b'!') {
                        return true;
                    }
                    break;
                }
                if bytes[i] == b'[' {
                    bracket_depth += 1;
                } else if bytes[i] == b']' && bracket_depth > 0 {
                    bracket_depth -= 1;
                    if bracket_depth == 0 {
                        saw_bracket_pair = true;
                    }
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'[' {
            let mut depth = 0usize;
            let mut j = i;
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'[' {
                    depth += 1;
                } else if bytes[j] == b']' {
                    depth -= 1;
                    j += 1;
                    if depth == 0 {
                        closed = true;
                        break;
                    }
                    continue;
                }
                j += 1;
            }
            if closed {
                // Unquoted external workbook ref is followed by sheet name(s) and `!`.
                let mut k = j;
                while k < bytes.len() {
                    let b = bytes[k];
                    if b == b'!' {
                        return true;
                    }
                    if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':') {
                        k += 1;
                    } else {
                        break;
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    false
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

fn canonical_sheet(name: &str, sheet_names: &BTreeMap<String, String>) -> String {
    sheet_names
        .get(&name.to_lowercase())
        .cloned()
        .unwrap_or_else(|| name.to_owned())
}

fn parse_cell_coords(cell_ref: &str) -> Option<(u32, u32)> {
    let bytes = cell_ref.as_bytes();
    let mut i = 0usize;
    let mut col: u32 = 0;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        col = col.checked_mul(26)?.checked_add(u32::from(bytes[i].to_ascii_uppercase() - b'A' + 1))?;
        i += 1;
    }
    if i == 0 || i > 3 || col == 0 {
        return None;
    }
    let row: u32 = cell_ref[i..].parse().ok()?;
    if row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn record_range_members(
    sheet: &str,
    start_cell: &str,
    end_cell: &str,
    formula_coords: &BTreeMap<String, Vec<(u32, u32, String)>>,
    out: &mut BTreeSet<String>,
) {
    let (Some((r1, c1)), Some((r2, c2))) = (parse_cell_coords(start_cell), parse_cell_coords(end_cell)) else {
        return;
    };
    let (rlo, rhi) = (r1.min(r2), r1.max(r2));
    let (clo, chi) = (c1.min(c2), c1.max(c2));
    if let Some(coords) = formula_coords.get(sheet) {
        for (r, c, label) in coords {
            if *r >= rlo && *r <= rhi && *c >= clo && *c <= chi {
                out.insert(format!("{sheet}!{label}"));
            }
        }
    }
}

fn try_parse_cell_ref(body: &str, start: usize) -> Option<(String, usize)> {
    let bytes = body.as_bytes();
    let mut i = start;
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    let col_end = i;
    if col_end == col_start || col_end - col_start > 3 {
        return None;
    }
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let row_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let row_end = i;
    if row_end == row_start {
        return None;
    }
    let next_ok = i >= bytes.len()
        || !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'(' || bytes[i] == b'_');
    if !next_ok {
        return None;
    }
    let clean: String = body[col_start..row_end]
        .chars()
        .filter(|c| *c != '$')
        .collect::<String>()
        .to_ascii_uppercase();
    Some((clean, row_end))
}

fn extract_refs(
    default_sheet: &str,
    body: &str,
    sheet_names: &BTreeMap<String, String>,
    formula_coords: &BTreeMap<String, Vec<(u32, u32, String)>>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    let mut active_range_start: Option<(String, String)> = None;

    while i < bytes.len() {
        if bytes[i] == b'"' {
            active_range_start = None;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'"' {
                    i += 1;
                    if bytes.get(i) == Some(&b'"') {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            continue;
        }

        if bytes[i] == b'\'' {
            let mut j = i + 1;
            let mut raw = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\'' {
                    if bytes.get(j + 1) == Some(&b'\'') {
                        raw.push('\'');
                        j += 2;
                        continue;
                    }
                    j += 1;
                    closed = true;
                    break;
                }
                if let Some(ch) = body[j..].chars().next() {
                    raw.push(ch);
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            if closed && bytes.get(j) == Some(&b'!') {
                j += 1;
                if let Some((cell, next_i)) = try_parse_cell_ref(body, j) {
                    if !raw.contains('[') {
                        let sh = canonical_sheet(&raw, sheet_names);
                        if i > 0
                            && bytes[i - 1] == b':'
                            && let Some((prev_sh, prev_cell)) = active_range_start.as_ref()
                            && prev_sh == &sh
                        {
                            record_range_members(&sh, prev_cell, &cell, formula_coords, &mut out);
                        }
                        out.insert(format!("{sh}!{cell}"));
                        active_range_start = Some((sh, cell));
                    } else {
                        active_range_start = None;
                    }
                    i = next_i;
                    continue;
                }
                active_range_start = None;
                i = j;
                continue;
            }
            active_range_start = None;
            i = j;
            continue;
        }

        if let Some(ch) = body[i..].chars().next() {
            if ch.is_alphanumeric() || ch == '$' || ch == '_' {
                let start = i;
                let mut j = i;
                while let Some(c) = body[j..].chars().next() {
                    if c.is_alphanumeric() || matches!(c, '_' | '.') {
                        j += c.len_utf8();
                    } else {
                        break;
                    }
                }
                if bytes.get(j) == Some(&b'!') && j > start {
                    let raw_sheet = &body[start..j];
                    let prev_is_bracket = start > 0 && bytes[start - 1] == b']';
                    j += 1;
                    if let Some((cell, next_i)) = try_parse_cell_ref(body, j) {
                        if !prev_is_bracket {
                            let sh = canonical_sheet(raw_sheet, sheet_names);
                            if i > 0
                                && bytes[i - 1] == b':'
                                && let Some((prev_sh, prev_cell)) = active_range_start.as_ref()
                                && prev_sh == &sh
                            {
                                record_range_members(&sh, prev_cell, &cell, formula_coords, &mut out);
                            }
                            out.insert(format!("{sh}!{cell}"));
                            active_range_start = Some((sh, cell));
                        } else {
                            active_range_start = None;
                        }
                        i = next_i;
                        continue;
                    }
                    active_range_start = None;
                    i = j;
                    continue;
                }

                if let Some((cell, next_i)) = try_parse_cell_ref(body, i) {
                    let prev_ok = i == 0
                        || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
                    if prev_ok {
                        let sh = if i > 0 && bytes[i - 1] == b':' {
                            if let Some((prev_sh, prev_cell)) = active_range_start.as_ref() {
                                record_range_members(prev_sh, prev_cell, &cell, formula_coords, &mut out);
                                prev_sh.clone()
                            } else {
                                default_sheet.to_owned()
                            }
                        } else {
                            default_sheet.to_owned()
                        };
                        out.insert(format!("{sh}!{cell}"));
                        active_range_start = Some((sh, cell));
                        i = next_i;
                        continue;
                    }
                }
                i = if j > start { j } else { i + ch.len_utf8() };
                active_range_start = None;
                continue;
            }
            if ch != ':' {
                active_range_start = None;
            }
            i += ch.len_utf8();
        } else {
            break;
        }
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

        while !stack.is_empty() {
            let next_opt = stack.last_mut().and_then(|(_, rem)| rem.pop());
            if let Some(nxt) = next_opt {
                match color.get(nxt).copied().unwrap_or(0) {
                    1 => {
                        if let Some(pos) = stack.iter().position(|(s, _)| *s == nxt) {
                            for (cycle_node, _) in &stack[pos..] {
                                cycles.insert((*cycle_node).to_owned());
                            }
                        } else {
                            cycles.insert(nxt.to_owned());
                        }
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
            } else if let Some((node, _)) = stack.pop() {
                color.insert(node, 2);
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

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            Some(b) => Err(format!(
                "expected '{}' at byte {}, got '{}'",
                expected as char, self.pos, b as char
            )),
            None => Err(format!("unexpected EOF expecting '{}'", expected as char)),
        }
    }

    fn parse_u32(&mut self) -> Result<u32, String> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("expected integer at byte {}", self.pos));
        }
        self.src[start..self.pos]
            .parse::<u32>()
            .map_err(|_| format!("invalid integer at byte {start}"))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unterminated escape sequence".to_owned())?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'u' => {
                        let hex = self
                            .src
                            .get(self.pos + 1..self.pos + 5)
                            .ok_or_else(|| "short \\u escape".to_owned())?;
                        let code = u16::from_str_radix(hex, 16)
                            .map_err(|_| "invalid \\u escape".to_owned())?;
                        self.pos += 4;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes.get(self.pos + 1) == Some(&b'\\')
                            && self.bytes.get(self.pos + 2) == Some(&b'u')
                        {
                            let lo_hex = self
                                .src
                                .get(self.pos + 3..self.pos + 7)
                                .ok_or_else(|| "short surrogate \\u escape".to_owned())?;
                            let lo = u16::from_str_radix(lo_hex, 16)
                                .map_err(|_| "invalid surrogate \\u escape".to_owned())?;
                            let cp = 0x10000
                                + (((u32::from(code) - 0xD800) << 10) | (u32::from(lo) - 0xDC00));
                            let ch = char::from_u32(cp)
                                .ok_or_else(|| "invalid unicode scalar value".to_owned())?;
                            out.push(ch);
                            self.pos += 6;
                        } else {
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| "invalid unicode scalar value".to_owned())?;
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("invalid escape '\\{}'", other as char)),
                }
                self.pos += 1;
            } else if b == b'"' {
                self.pos += 1;
                return Ok(out);
            } else {
                let ch = self.src[self.pos..]
                    .chars()
                    .next()
                    .ok_or_else(|| "invalid utf-8 in JSON string".to_owned())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string".to_owned())
    }
}

fn parse_baseline_entry(p: &mut JsonParser<'_>) -> Result<RiskBaselineEntry, String> {
    p.expect_byte(b'{')?;
    let mut sheet = None;
    let mut location = None;
    let mut kind = None;
    let mut severity = None;
    loop {
        p.skip_ws();
        if p.peek() == Some(b'}') {
            p.pos += 1;
            break;
        }
        let key = p.parse_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        p.skip_ws();
        let val = p.parse_string()?;
        match key.as_str() {
            "sheet" => sheet = Some(val),
            "location" => location = Some(val),
            "kind" => kind = Some(val),
            "severity" => severity = Some(val),
            other => return Err(format!("unexpected baseline entry field: {other}")),
        }
        p.skip_ws();
        match p.peek() {
            Some(b',') => p.pos += 1,
            Some(b'}') => {
                p.pos += 1;
                break;
            }
            _ => return Err("expected ',' or '}' in baseline entry".to_owned()),
        }
    }
    Ok(RiskBaselineEntry {
        sheet: sheet.ok_or_else(|| "baseline entry missing 'sheet'".to_owned())?,
        location: location.ok_or_else(|| "baseline entry missing 'location'".to_owned())?,
        kind: kind.ok_or_else(|| "baseline entry missing 'kind'".to_owned())?,
        severity: severity.unwrap_or_else(|| "warning".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::RiskBaseline;

    #[test]
    fn risk_baseline_from_json_strips_leading_utf8_bom() {
        let raw = "\u{feff}{\"version\":1,\"entries\":[{\"sheet\":\"S1\",\"location\":\"A1\",\"kind\":\"volatile\",\"severity\":\"warning\"}]}";
        let baseline = RiskBaseline::from_json(raw).expect("BOM-prefixed baseline JSON");
        assert_eq!(baseline.version, 1);
        assert_eq!(baseline.entries.len(), 1);
        let entry = baseline.entries.iter().next().unwrap();
        assert_eq!(entry.sheet, "S1");
        assert_eq!(entry.location, "A1");
        assert_eq!(entry.kind, "volatile");
        assert_eq!(entry.severity, "warning");
    }
}
