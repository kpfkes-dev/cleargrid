//! Minimal zero-dependency WebAssembly module for in-browser ClearGrid PR-Diff & Risk X-Ray.
//!
//! Exports a tiny C-ABI surface (`cg_alloc`, `cg_dealloc`, `cg_diff_json`, `cg_xray_json`,
//! `cg_result_ptr`, `cg_result_len`). All workbook parsing, recalculation, `.cgrid` diffing,
//! and Risk X-Ray logic run inside safe Rust workspace crates.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use auditing_views::{
    audit_workbook_risk_with_errors, RiskFinding, RiskReport, RiskSheetInput,
};
use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellValue};
use functions_core::CoreFunctions;
use xlsx_io::{
    diff_cgrid, export_cgrid, import_cgrid, read_package, CgridDiffLine, WorkbookPackage,
    ZipLimits,
};

thread_local! {
    static LAST_RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set_result(json: String) {
    LAST_RESULT.with(|buf| {
        *buf.borrow_mut() = json.into_bytes();
    });
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn format_value_plain(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            if *n == 0.0 {
                "0".to_owned()
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { values, .. } => values
            .first()
            .map_or_else(String::new, format_value_plain),
        CellValue::Image(img) => format!("[image: {}]", img.alt_text),
    }
}

fn load_workbook_bytes(bytes: &[u8]) -> Result<WorkbookPackage, String> {
    if bytes.starts_with(b"PK") {
        read_package(bytes, &ZipLimits::default()).map_err(|e| format!("xlsx read error: {e:?}"))
    } else {
        let text = std::str::from_utf8(bytes).map_err(|e| format!("invalid utf-8: {e}"))?;
        import_cgrid(text).map_err(|e| format!("cgrid read error: {e:?}"))
    }
}

fn eval_missing_values(pkg: &WorkbookPackage) -> BTreeMap<(usize, CellCoord), CellValue> {
    let mut engine = CalcEngine::new(CalcConfig::default());
    for sh in &pkg.sheets {
        let _ = engine.add_sheet(sh.name.clone());
    }
    for def in &pkg.defined_names {
        let _ = engine.define_name(def.clone());
    }
    for (si, sh) in pkg.sheets.iter().enumerate() {
        let cse_ranges = sh.cse_array_ranges();
        for (&coord, entry) in &sh.cells {
            let key = CellKey::new(si, coord);
            if let Some(formula) = &entry.formula {
                let body = formula.strip_prefix('=').unwrap_or(formula);
                let res = if let Some(&target) = cse_ranges.get(&coord) {
                    engine.set_array_formula(key, body, target)
                } else {
                    engine.set_formula(key, body)
                };
                if res.is_err() && !entry.value.is_empty() {
                    engine.set_value(key, entry.value.clone());
                }
            } else if !entry.value.is_empty() {
                engine.set_value(key, entry.value.clone());
            }
        }
    }
    engine.set_date_system(pkg.date_system);
    let _ = engine.recalculate_with_handler(&CoreFunctions);

    let mut out = BTreeMap::new();
    for (si, sh) in pkg.sheets.iter().enumerate() {
        for (&coord, entry) in &sh.cells {
            if entry.formula.is_some() && entry.value.is_empty() {
                out.insert((si, coord), engine.get_value(CellKey::new(si, coord)));
            }
        }
    }
    out
}

type SheetCells = BTreeMap<String, BTreeMap<CellCoord, (Option<String>, CellValue)>>;

fn analyze_package(pkg: &WorkbookPackage) -> (RiskReport, SheetCells) {
    let computed = eval_missing_values(pkg);
    let mut sheets_map: SheetCells = BTreeMap::new();
    let mut risk_inputs = Vec::with_capacity(pkg.sheets.len());
    let mut eval_errors = Vec::new();

    for (si, sh) in pkg.sheets.iter().enumerate() {
        let mut cell_map = BTreeMap::new();
        let mut risk_cells = Vec::with_capacity(sh.cells.len());
        for (&coord, entry) in &sh.cells {
            let formula = entry
                .formula
                .as_ref()
                .map(|f| format!("={}", f.strip_prefix('=').unwrap_or(f)));
            let resolved_val = if entry.formula.is_some() && entry.value.is_empty() {
                computed
                    .get(&(si, coord))
                    .cloned()
                    .unwrap_or(CellValue::Empty)
            } else {
                entry.value.clone()
            };
            let cell_ref = coord.format_a1();
            if let Some(ref f) = formula {
                risk_cells.push((cell_ref.clone(), f.clone()));
                if let CellValue::Error(e) = resolved_val {
                    eval_errors.push((sh.name.clone(), cell_ref, e.as_str().to_owned()));
                }
            } else {
                risk_cells.push((cell_ref, format_value_plain(&resolved_val)));
            }
            cell_map.insert(coord, (formula, resolved_val));
        }
        risk_inputs.push(RiskSheetInput {
            name: sh.name.clone(),
            hidden: sh.visibility != "visible",
            cells: risk_cells,
        });
        sheets_map.insert(sh.name.clone(), cell_map);
    }

    let report = audit_workbook_risk_with_errors(&risk_inputs, &eval_errors);
    (report, sheets_map)
}

fn finding_key(f: &RiskFinding) -> (String, String, String) {
    (
        f.severity.as_str().to_owned(),
        f.category.clone(),
        f.location.clone(),
    )
}

fn findings_to_json(findings: &[&RiskFinding]) -> String {
    let items: Vec<String> = findings
        .iter()
        .map(|f| {
            format!(
                "{{\"severity\":\"{}\",\"category\":\"{}\",\"location\":\"{}\",\"message\":\"{}\"}}",
                json_escape(f.severity.as_str()),
                json_escape(&f.category),
                json_escape(&f.location),
                json_escape(&f.message),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn run_diff_json(before_bytes: &[u8], after_bytes: &[u8]) -> Result<String, String> {
    let before_pkg = load_workbook_bytes(before_bytes)?;
    let after_pkg = load_workbook_bytes(after_bytes)?;
    let (before_risk, before_map) = analyze_package(&before_pkg);
    let (after_risk, after_map) = analyze_package(&after_pkg);

    let all_sheets: BTreeSet<&str> = before_map
        .keys()
        .chain(after_map.keys())
        .map(String::as_str)
        .collect();

    let mut changes = Vec::new();
    let mut formula_changes = 0usize;
    let mut value_changes = 0usize;

    for sheet in all_sheets {
        let b_cells = before_map.get(sheet);
        let a_cells = after_map.get(sheet);
        let mut coords: BTreeSet<CellCoord> = BTreeSet::new();
        if let Some(m) = b_cells {
            coords.extend(m.keys().copied());
        }
        if let Some(m) = a_cells {
            coords.extend(m.keys().copied());
        }
        for coord in coords {
            let b = b_cells.and_then(|m| m.get(&coord));
            let a = a_cells.and_then(|m| m.get(&coord));
            match (b, a) {
                (None, Some((af, av))) => {
                    if af.is_some() {
                        formula_changes += 1;
                    } else {
                        value_changes += 1;
                    }
                    changes.push(format!(
                        "{{\"sheet\":\"{}\",\"cell\":\"{}\",\"kind\":\"added\",\"before_formula\":null,\"after_formula\":{},\"before_value\":\"\",\"after_value\":\"{}\"}}",
                        json_escape(sheet),
                        json_escape(&coord.format_a1()),
                        af.as_deref()
                            .map_or_else(|| "null".to_owned(), |s| format!("\"{}\"", json_escape(s))),
                        json_escape(&format_value_plain(av)),
                    ));
                }
                (Some((bf, bv)), None) => {
                    if bf.is_some() {
                        formula_changes += 1;
                    } else {
                        value_changes += 1;
                    }
                    changes.push(format!(
                        "{{\"sheet\":\"{}\",\"cell\":\"{}\",\"kind\":\"removed\",\"before_formula\":{},\"after_formula\":null,\"before_value\":\"{}\",\"after_value\":\"\"}}",
                        json_escape(sheet),
                        json_escape(&coord.format_a1()),
                        bf.as_deref()
                            .map_or_else(|| "null".to_owned(), |s| format!("\"{}\"", json_escape(s))),
                        json_escape(&format_value_plain(bv)),
                    ));
                }
                (Some((bf, bv)), Some((af, av))) => {
                    let b_val = format_value_plain(bv);
                    let a_val = format_value_plain(av);
                    if bf != af || b_val != a_val {
                        if bf != af {
                            formula_changes += 1;
                        } else {
                            value_changes += 1;
                        }
                        changes.push(format!(
                            "{{\"sheet\":\"{}\",\"cell\":\"{}\",\"kind\":\"modified\",\"before_formula\":{},\"after_formula\":{},\"before_value\":\"{}\",\"after_value\":\"{}\"}}",
                            json_escape(sheet),
                            json_escape(&coord.format_a1()),
                            bf.as_deref()
                                .map_or_else(|| "null".to_owned(), |s| format!("\"{}\"", json_escape(s))),
                            af.as_deref()
                                .map_or_else(|| "null".to_owned(), |s| format!("\"{}\"", json_escape(s))),
                            json_escape(&b_val),
                            json_escape(&a_val),
                        ));
                    }
                }
                (None, None) => {}
            }
        }
    }

    let before_keys: BTreeSet<_> = before_risk.findings.iter().map(finding_key).collect();
    let new_findings: Vec<&RiskFinding> = after_risk
        .findings
        .iter()
        .filter(|f| !before_keys.contains(&finding_key(f)))
        .collect();
    let cgrid_diff_lines: Vec<String> = diff_cgrid(&export_cgrid(&before_pkg), &export_cgrid(&after_pkg))
        .into_iter()
        .take(200)
        .map(|l| {
            let formatted = match l {
                CgridDiffLine::Added(s) => format!("+{s}"),
                CgridDiffLine::Removed(s) => format!("-{s}"),
            };
            format!("\"{}\"", json_escape(&formatted))
        })
        .collect();

    Ok(format!(
        "{{\"ok\":true,\"formula_changes\":{},\"value_changes\":{},\"total_changes\":{},\"before_risk_score\":{},\"after_risk_score\":{},\"new_risks\":{},\"all_after_risks\":{},\"changes\":[{}],\"cgrid_diff\":[{}]}}",
        formula_changes,
        value_changes,
        changes.len(),
        before_risk.risk_score,
        after_risk.risk_score,
        findings_to_json(&new_findings),
        findings_to_json(&after_risk.findings.iter().collect::<Vec<_>>()),
        changes.join(","),
        cgrid_diff_lines.join(","),
    ))
}

fn run_xray_json(bytes: &[u8]) -> Result<String, String> {
    let pkg = load_workbook_bytes(bytes)?;
    let (report, _) = analyze_package(&pkg);
    Ok(format!("{{\"ok\":true,\"report\":{}}}", report.to_json()))
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_result_ptr() -> *const u8 {
    LAST_RESULT.with(|buf| buf.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_result_len() -> usize {
    LAST_RESULT.with(|buf| buf.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_diff_json(
    before_ptr: *const u8,
    before_len: usize,
    after_ptr: *const u8,
    after_len: usize,
) -> i32 {
    let before = if before_ptr.is_null() || before_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(before_ptr, before_len) }
    };
    let after = if after_ptr.is_null() || after_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(after_ptr, after_len) }
    };
    match run_diff_json(before, after) {
        Ok(json) => {
            set_result(json);
            0
        }
        Err(e) => {
            set_result(format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&e)));
            1
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn cg_xray_json(ptr: *const u8, len: usize) -> i32 {
    let bytes = if ptr.is_null() || len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };
    match run_xray_json(bytes) {
        Ok(json) => {
            set_result(json);
            0
        }
        Err(e) => {
            set_result(format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(&e)));
            1
        }
    }
}
