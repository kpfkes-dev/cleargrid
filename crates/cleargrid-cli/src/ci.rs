use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use auditing_views::{
    audit_workbook_risk_with_errors, RiskBaseline, RiskFinding, RiskReport, RiskSheetInput,
};
use calc_graph::{CalcConfig, CalcEngine, CellKey};
use engine_core::{CellCoord, CellValue};
use functions_core::CoreFunctions;
use legacy_formats::{execute_sql_with_base_dir, execute_sql_workbook, SqlTable};
use xlsx_io::{import_cgrid, read_package, WorkbookPackage, ZipLimits};

use crate::json_escape;

const EXIT_OK: i32 = 0;
const EXIT_ERR: i32 = 1;
const EXIT_NEW_RISK: i32 = 2;
const EXIT_ERROR_CELL: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Markdown,
    Json,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RowChange {
    sheet: String,
    kind: &'static str,
    before_row: Option<u32>,
    after_row: Option<u32>,
    count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CellChange {
    sheet: String,
    cell: String,
    kind: &'static str,
    before_formula: Option<String>,
    after_formula: Option<String>,
    before_value: String,
    after_value: String,
    before_type: &'static str,
    after_type: &'static str,
    formula_changed: bool,
    new_error: bool,
}

#[derive(Debug, Clone)]
struct DiffSummary {
    before_path: String,
    after_path: String,
    sheets_added: usize,
    sheets_removed: usize,
    sheets_modified: usize,
    rows_inserted: usize,
    rows_deleted: usize,
    cells_added: usize,
    cells_removed: usize,
    cells_modified: usize,
    formulas_changed: usize,
    new_errors: usize,
    row_changes: Vec<RowChange>,
    changes: Vec<CellChange>,
    before_report: RiskReport,
    after_report: RiskReport,
    new_risks: Vec<RiskFinding>,
    acked_risks: Vec<RiskFinding>,
    baseline_used: bool,
}

pub fn run_cli_args(args: &[String]) -> i32 {
    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print_usage();
            EXIT_OK
        }
        "diff" => run_diff(&args[1..]),
        "xray" => run_xray(&args[1..]),
        "sql" => run_sql(&args[1..]),
        "mcp" => crate::mcp::run_mcp(&args[1..]),
        other => {
            eprintln!("error: unknown subcommand '{other}'\n");
            print_usage();
            EXIT_ERR
        }
    }
}

fn print_usage() {
    println!(
        "\
cleargrid-cli - ClearGrid headless workbook diff & Risk X-Ray CI tool

Usage:
  cleargrid-cli                        Run JSON-RPC stdin mode (oracle harness)
  cleargrid-cli diff <before> <after> [options]
  cleargrid-cli xray <file> [options]
  cleargrid-cli sql <file> \"<query>\" [--format tsv|json|markdown]
  cleargrid-cli mcp [file.xlsx|file.cgrid] [--read-write]
  cleargrid-cli help

Options for `diff`:
  --format <markdown|json|text>   Output format (default: text)
  --baseline <path>               JSON baseline file of acknowledged risks
  --fail-on-new-risk              Exit 2 if unacked new Risk X-Ray findings exist
  --fail-on-error                 Exit 3 if unacked error cells/formulas exist in <after>
  --max-rows <n>                  Max cell rows shown in Markdown/text (default: 50)

Options for `xray`:
  --format <json|markdown>        Output format (default: json)
  --baseline <path>               JSON baseline file of acknowledged risks
  --write-baseline <path>         Write deterministic JSON baseline from <file>
  --fail-on-new-risk              Exit 2 if unacked Risk X-Ray findings exist
  --fail-on-error                 Exit 3 if unacked error cells/formulas exist

Options for `sql`:
  --format <tsv|json|markdown>    Output format (default: tsv)"
    );
}

fn run_sql(args: &[String]) -> i32 {
    let mut positionals: Vec<&str> = Vec::new();
    let mut format = "tsv";
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --format requires a value");
                    return EXIT_ERR;
                };
                format = match val.to_ascii_lowercase().as_str() {
                    "tsv" => "tsv",
                    "json" => "json",
                    "markdown" | "md" => "markdown",
                    other => {
                        eprintln!("error: invalid --format '{other}' (expected tsv, json, or markdown)");
                        return EXIT_ERR;
                    }
                };
            }
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown option '{flag}'");
                return EXIT_ERR;
            }
            pos => positionals.push(pos),
        }
        i += 1;
    }

    if positionals.len() != 2 {
        eprintln!("error: sql expects <file> and \"<query>\"");
        return EXIT_ERR;
    }
    let path = Path::new(positionals[0]);
    let query = positionals[1];
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let result = match ext.as_str() {
        "parquet" => {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("data")
                .to_owned();
            match SqlTable::from_parquet_file(&stem, path) {
                Ok(tbl) => {
                    let mut tables = vec![tbl.clone()];
                    if !stem.eq_ignore_ascii_case("data") {
                        let mut alias_tbl = tbl;
                        alias_tbl.name = "data".to_owned();
                        tables.push(alias_tbl);
                    }
                    execute_sql_with_base_dir(&tables, query, path.parent())
                }
                Err(e) => Err(e),
            }
        }
        "csv" | "tsv" => {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("data")
                .to_owned();
            match SqlTable::from_csv_file(&stem, path) {
                Ok(tbl) => {
                    let mut tables = vec![tbl.clone()];
                    if !stem.eq_ignore_ascii_case("data") {
                        let mut alias_tbl = tbl;
                        alias_tbl.name = "data".to_owned();
                        tables.push(alias_tbl);
                    }
                    execute_sql_with_base_dir(&tables, query, path.parent())
                }
                Err(e) => Err(e),
            }
        }
        "xlsx" | "xltx" | "cgrid" => match load_workbook(path) {
            Ok(mut pkg) => {
                // Ensure formula cells have evaluated cached values before querying.
                let computed = eval_missing_values(&pkg);
                for ((si, coord), val) in computed {
                    if let Some(sheet) = pkg.sheets.get_mut(si) {
                        if let Some(entry) = sheet.cells.get_mut(&coord) {
                            if entry.value.is_empty() {
                                entry.value = val;
                            }
                        }
                    }
                }
                execute_sql_workbook(&pkg, query, path.parent())
            }
            Err(msg) => {
                eprintln!("error: {msg}");
                return EXIT_ERR;
            }
        },
        other => {
            eprintln!("error: unsupported file extension '.{other}' (expected .xlsx, .xltx, .cgrid, .csv, .tsv, or .parquet)");
            return EXIT_ERR;
        }
    };

    let res = match result {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return EXIT_ERR;
        }
    };

    let out = match format {
        "json" => res.to_json(),
        "markdown" => res.to_markdown(),
        _ => res.to_tsv(),
    };
    println!("{out}");
    EXIT_OK
}

fn run_diff(args: &[String]) -> i32 {
    let mut positionals: Vec<&str> = Vec::new();
    let mut format = OutputFormat::Text;
    let mut baseline_path: Option<&str> = None;
    let mut fail_on_new_risk = false;
    let mut fail_on_error = false;
    let mut max_rows: usize = 50;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --format requires a value");
                    return EXIT_ERR;
                };
                format = match val.as_str() {
                    "markdown" | "md" => OutputFormat::Markdown,
                    "json" => OutputFormat::Json,
                    "text" => OutputFormat::Text,
                    other => {
                        eprintln!("error: unsupported format '{other}' (expected markdown|json|text)");
                        return EXIT_ERR;
                    }
                };
            }
            "--baseline" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --baseline requires a path");
                    return EXIT_ERR;
                };
                baseline_path = Some(val.as_str());
            }
            "--fail-on-new-risk" => fail_on_new_risk = true,
            "--fail-on-error" => fail_on_error = true,
            "--max-rows" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --max-rows requires a number");
                    return EXIT_ERR;
                };
                match val.parse::<usize>() {
                    Ok(n) if n > 0 => max_rows = n,
                    _ => {
                        eprintln!("error: invalid --max-rows value '{val}'");
                        return EXIT_ERR;
                    }
                }
            }
            "-h" | "--help" => {
                print_usage();
                return EXIT_OK;
            }
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown flag '{flag}'");
                return EXIT_ERR;
            }
            pos => positionals.push(pos),
        }
        i += 1;
    }

    if positionals.len() != 2 {
        eprintln!("error: `diff` requires exactly two paths: <before> <after>");
        return EXIT_ERR;
    }
    let before_path = positionals[0];
    let after_path = positionals[1];

    let before_pkg = match load_workbook(Path::new(before_path)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: failed to load '{before_path}': {e}");
            return EXIT_ERR;
        }
    };
    let after_pkg = match load_workbook(Path::new(after_path)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: failed to load '{after_path}': {e}");
            return EXIT_ERR;
        }
    };

    let baseline = match baseline_path {
        Some(p) => match load_baseline(Path::new(p)) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("error: failed to load baseline '{p}': {e}");
                return EXIT_ERR;
            }
        },
        None => None,
    };

    let summary = compute_diff(before_path, &before_pkg, after_path, &after_pkg, baseline.as_ref());

    let output = match format {
        OutputFormat::Markdown => render_diff_markdown(&summary, max_rows),
        OutputFormat::Json => render_diff_json(&summary),
        OutputFormat::Text => render_diff_text(&summary, max_rows),
    };
    print!("{output}");

    if fail_on_new_risk && !summary.new_risks.is_empty() {
        return EXIT_NEW_RISK;
    }
    if fail_on_error && has_active_error(&summary.after_report, baseline.as_ref()) {
        return EXIT_ERROR_CELL;
    }
    EXIT_OK
}

fn run_xray(args: &[String]) -> i32 {
    let mut positionals: Vec<&str> = Vec::new();
    let mut format = OutputFormat::Json;
    let mut baseline_path: Option<&str> = None;
    let mut write_baseline_path: Option<&str> = None;
    let mut fail_on_new_risk = false;
    let mut fail_on_error = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --format requires a value");
                    return EXIT_ERR;
                };
                format = match val.as_str() {
                    "json" => OutputFormat::Json,
                    "markdown" | "md" => OutputFormat::Markdown,
                    other => {
                        eprintln!("error: unsupported format '{other}' (expected json|markdown)");
                        return EXIT_ERR;
                    }
                };
            }
            "--baseline" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --baseline requires a path");
                    return EXIT_ERR;
                };
                baseline_path = Some(val.as_str());
            }
            "--write-baseline" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("error: --write-baseline requires a path");
                    return EXIT_ERR;
                };
                write_baseline_path = Some(val.as_str());
            }
            "--fail-on-new-risk" => fail_on_new_risk = true,
            "--fail-on-error" => fail_on_error = true,
            "-h" | "--help" => {
                print_usage();
                return EXIT_OK;
            }
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown flag '{flag}'");
                return EXIT_ERR;
            }
            pos => positionals.push(pos),
        }
        i += 1;
    }

    if positionals.len() != 1 {
        eprintln!("error: `xray` requires exactly one path: <file>");
        return EXIT_ERR;
    }
    let file_path = positionals[0];

    let pkg = match load_workbook(Path::new(file_path)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: failed to load '{file_path}': {e}");
            return EXIT_ERR;
        }
    };

    let (report, _) = analyze_package(&pkg);

    if let Some(out_path) = write_baseline_path {
        let baseline = RiskBaseline::from_report(&report);
        let p = Path::new(out_path);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = fs::create_dir_all(parent) {
                    eprintln!("error: failed to create directory '{}': {e}", parent.display());
                    return EXIT_ERR;
                }
            }
        }
        if let Err(e) = xlsx_io::write_file_atomic(p, baseline.to_json().as_bytes()) {
            eprintln!("error: failed to write baseline '{out_path}': {e}");
            return EXIT_ERR;
        }
    }

    let baseline = match baseline_path {
        Some(p) => match load_baseline(Path::new(p)) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("error: failed to load baseline '{p}': {e}");
                return EXIT_ERR;
            }
        },
        None => None,
    };

    let (new_findings, acked_findings) = match baseline.as_ref() {
        Some(b) => {
            let (n, a) = b.partition(&report);
            (
                n.into_iter().cloned().collect::<Vec<_>>(),
                a.into_iter().cloned().collect::<Vec<_>>(),
            )
        }
        None => (report.findings.clone(), Vec::new()),
    };

    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                render_xray_json(file_path, &report, &new_findings, &acked_findings, baseline.is_some())
            );
        }
        OutputFormat::Markdown | OutputFormat::Text => {
            print!(
                "{}",
                render_xray_markdown(file_path, &report, &new_findings, &acked_findings, baseline.is_some())
            );
        }
    }

    if fail_on_new_risk && !new_findings.is_empty() {
        return EXIT_NEW_RISK;
    }
    if fail_on_error && has_active_error(&report, baseline.as_ref()) {
        return EXIT_ERROR_CELL;
    }
    EXIT_OK
}

pub(crate) fn load_workbook(path: &Path) -> Result<WorkbookPackage, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "cgrid" => {
            let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
            import_cgrid(&text).map_err(|e| format!("{e:?}"))
        }
        "xlsx" | "xltx" => {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            read_package(&bytes, &ZipLimits::default()).map_err(|e| format!("{e:?}"))
        }
        other => Err(format!("unsupported workbook extension '.{other}' (expected .xlsx, .xltx, or .cgrid)")),
    }
}

fn load_baseline(path: &Path) -> Result<RiskBaseline, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    RiskBaseline::from_json(&text)
}

fn has_active_error(report: &RiskReport, baseline: Option<&RiskBaseline>) -> bool {
    let is_err = |f: &RiskFinding| f.category == "error_cell" || f.category == "formula_error";
    match baseline {
        Some(b) => b.partition(report).0.into_iter().any(is_err),
        None => report.findings.iter().any(is_err),
    }
}

/// Evaluates a workbook package with `CalcEngine`, respecting `date1904` and structured table refs.
pub(crate) fn eval_missing_values(pkg: &WorkbookPackage) -> BTreeMap<(usize, CellCoord), CellValue> {
    let mut engine = CalcEngine::new(CalcConfig::default());
    for sh in &pkg.sheets {
        let Ok(si) = engine.add_sheet(sh.name.clone()) else {
            continue;
        };
        for tbl in &sh.tables {
            let mut owned = tbl.clone();
            owned.sheet = si;
            engine.register_table(owned);
        }
    }
    for (si, sh) in pkg.sheets.iter().enumerate() {
        let af_hidden: std::collections::BTreeSet<u32> =
            sh.auto_filter_hidden_rows.iter().copied().collect();
        for &r1 in &sh.hidden_rows {
            if af_hidden.contains(&r1) {
                engine.set_row_filter_hidden(si, r1, true);
            } else {
                engine.set_row_hidden(si, r1, true);
            }
        }
    }
    for nr in &pkg.defined_names {
        let _ = engine.define_name(nr.clone());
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
    engine.recalculate_with_handler(&CoreFunctions);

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

fn analyze_package(
    pkg: &WorkbookPackage,
) -> (RiskReport, BTreeMap<String, BTreeMap<CellCoord, (Option<String>, CellValue)>>) {
    let computed = eval_missing_values(pkg);
    let mut sheets_map: BTreeMap<String, BTreeMap<CellCoord, (Option<String>, CellValue)>> =
        BTreeMap::new();
    let mut risk_inputs: Vec<RiskSheetInput> = Vec::with_capacity(pkg.sheets.len());
    let mut eval_errors: Vec<(String, String, String)> = Vec::new();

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

fn compute_diff(
    before_path: &str,
    before_pkg: &WorkbookPackage,
    after_path: &str,
    after_pkg: &WorkbookPackage,
    baseline: Option<&RiskBaseline>,
) -> DiffSummary {
    let (before_report, before_map) = analyze_package(before_pkg);
    let (after_report, after_map) = analyze_package(after_pkg);

    let all_sheets: BTreeSet<&str> = before_map
        .keys()
        .chain(after_map.keys())
        .map(String::as_str)
        .collect();

    let mut sheets_added = 0usize;
    let mut sheets_removed = 0usize;
    let mut sheets_modified = 0usize;
    let mut rows_inserted = 0usize;
    let mut rows_deleted = 0usize;
    let mut cells_added = 0usize;
    let mut cells_removed = 0usize;
    let mut cells_modified = 0usize;
    let mut formulas_changed = 0usize;
    let mut new_errors = 0usize;
    let mut row_changes = Vec::new();
    let mut changes = Vec::new();

    for sheet_name in all_sheets {
        let b_sheet = before_map.get(sheet_name);
        let a_sheet = after_map.get(sheet_name);
        let mut sheet_changed = false;

        match (b_sheet, a_sheet) {
            (None, Some(_)) => sheets_added += 1,
            (Some(_), None) => sheets_removed += 1,
            _ => {}
        }

        if let (Some(bm), Some(am)) = (b_sheet, a_sheet) {
            if let Some((rc, cc)) = try_diff_sheet_with_row_alignment(sheet_name, bm, am) {
                if !rc.is_empty() || !cc.is_empty() {
                    sheet_changed = true;
                }
                for r in rc {
                    match r.kind {
                        "inserted" => rows_inserted += r.count,
                        "deleted" => rows_deleted += r.count,
                        _ => {}
                    }
                    row_changes.push(r);
                }
                for ch in cc {
                    match ch.kind {
                        "added" => cells_added += 1,
                        "removed" => cells_removed += 1,
                        _ => cells_modified += 1,
                    }
                    if ch.formula_changed {
                        formulas_changed += 1;
                    }
                    if ch.new_error {
                        new_errors += 1;
                    }
                    changes.push(ch);
                }
                if sheet_changed {
                    sheets_modified += 1;
                }
                continue;
            }
        }

        let mut coords: BTreeSet<CellCoord> = BTreeSet::new();
        if let Some(m) = b_sheet {
            coords.extend(m.keys().copied());
        }
        if let Some(m) = a_sheet {
            coords.extend(m.keys().copied());
        }

        for coord in coords {
            let b_cell = b_sheet.and_then(|m| m.get(&coord));
            let a_cell = a_sheet.and_then(|m| m.get(&coord));
            if let Some(ch) = make_cell_change(sheet_name, coord, b_cell, a_cell) {
                match ch.kind {
                    "added" => cells_added += 1,
                    "removed" => cells_removed += 1,
                    _ => cells_modified += 1,
                }
                if ch.formula_changed {
                    formulas_changed += 1;
                }
                if ch.new_error {
                    new_errors += 1;
                }
                sheet_changed = true;
                changes.push(ch);
            }
        }

        if sheet_changed && b_sheet.is_some() && a_sheet.is_some() {
            sheets_modified += 1;
        }
    }

    let effective_baseline = match baseline {
        Some(b) => b.clone(),
        None => RiskBaseline::from_report(&before_report),
    };
    let (new_refs, acked_refs) = effective_baseline.partition(&after_report);
    let new_risks: Vec<RiskFinding> = new_refs.into_iter().cloned().collect();
    let acked_risks: Vec<RiskFinding> = acked_refs.into_iter().cloned().collect();

    DiffSummary {
        before_path: before_path.to_owned(),
        after_path: after_path.to_owned(),
        sheets_added,
        sheets_removed,
        sheets_modified,
        rows_inserted,
        rows_deleted,
        cells_added,
        cells_removed,
        cells_modified,
        formulas_changed,
        new_errors,
        row_changes,
        changes,
        before_report,
        after_report,
        new_risks,
        acked_risks,
        baseline_used: baseline.is_some(),
    }
}

type SheetCells = BTreeMap<CellCoord, (Option<String>, CellValue)>;

fn make_cell_change(
    sheet_name: &str,
    coord: CellCoord,
    b_cell: Option<&(Option<String>, CellValue)>,
    a_cell: Option<&(Option<String>, CellValue)>,
) -> Option<CellChange> {
    let (bf, bv) = match b_cell {
        Some((f, v)) => (f.clone(), v.clone()),
        None => (None, CellValue::Empty),
    };
    let (af, av) = match a_cell {
        Some((f, v)) => (f.clone(), v.clone()),
        None => (None, CellValue::Empty),
    };

    if bf == af && values_equal(&bv, &av) {
        return None;
    }

    let formula_changed = bf != af;
    let value_changed = !values_equal(&bv, &av);
    let b_is_err = matches!(bv, CellValue::Error(_));
    let a_is_err = matches!(av, CellValue::Error(_));
    let new_error = a_is_err && !b_is_err;

    let kind = match (b_cell, a_cell) {
        (None, Some(_)) => "added",
        (Some(_), None) => "removed",
        (Some(_), Some(_)) => {
            if formula_changed && value_changed {
                "formula+value"
            } else if formula_changed {
                "formula"
            } else {
                "value"
            }
        }
        (None, None) => return None,
    };

    Some(CellChange {
        sheet: sheet_name.to_owned(),
        cell: coord.format_a1(),
        kind,
        before_formula: bf,
        after_formula: af,
        before_value: format_value_plain(&bv),
        after_value: format_value_plain(&av),
        before_type: value_type_name(&bv),
        after_type: value_type_name(&av),
        formula_changed,
        new_error,
    })
}

struct RowBucket<'a> {
    row: u32,
    sig: String,
    cells: BTreeMap<u32, &'a (Option<String>, CellValue)>,
}

fn bucket_rows(sheet: &SheetCells) -> Vec<RowBucket<'_>> {
    let mut by_row: BTreeMap<u32, BTreeMap<u32, &(Option<String>, CellValue)>> = BTreeMap::new();
    for (coord, val) in sheet {
        by_row
            .entry(coord.row.get())
            .or_default()
            .insert(coord.col.get(), val);
    }
    by_row
        .into_iter()
        .map(|(row, cells)| {
            let mut sig = String::new();
            for (&col, (f, v)) in &cells {
                let fs = f.as_deref().unwrap_or("");
                let vt = value_type_name(v);
                let vp = format_value_plain(v);
                sig.push_str(&format!(
                    "{col}:{}:{fs}:{vt}:{}:{vp};",
                    fs.len(),
                    vp.len()
                ));
            }
            RowBucket { row, sig, cells }
        })
        .collect()
}

fn push_row_change(
    out: &mut Vec<RowChange>,
    sheet: &str,
    kind: &'static str,
    before_row: Option<u32>,
    after_row: Option<u32>,
    count: usize,
) {
    if count == 0 {
        return;
    }
    if let Some(last) = out.last_mut() {
        let contiguous = last.sheet == sheet
            && last.kind == kind
            && match (kind, last.before_row, before_row, last.after_row, after_row) {
                ("inserted", _, _, Some(prev), Some(cur)) => cur == prev + last.count as u32,
                ("deleted", Some(prev), Some(cur), _, _) => cur == prev + last.count as u32,
                _ => false,
            };
        if contiguous {
            last.count += count;
            return;
        }
    }
    out.push(RowChange {
        sheet: sheet.to_owned(),
        kind,
        before_row,
        after_row,
        count,
    });
}

fn try_diff_sheet_with_row_alignment(
    sheet_name: &str,
    b_sheet: &SheetCells,
    a_sheet: &SheetCells,
) -> Option<(Vec<RowChange>, Vec<CellChange>)> {
    let b_rows = bucket_rows(b_sheet);
    let a_rows = bucket_rows(a_sheet);
    if b_rows.is_empty() || a_rows.is_empty() {
        return None;
    }

    // Two-pointer prefix trim for identical leading rows at the same row index.
    let mut prefix = 0usize;
    while prefix < b_rows.len()
        && prefix < a_rows.len()
        && b_rows[prefix].row == a_rows[prefix].row
        && b_rows[prefix].sig == a_rows[prefix].sig
    {
        prefix += 1;
    }

    // Two-pointer suffix trim by signature (captures constant row shifts in O(N)).
    let mut suffix = 0usize;
    while suffix < b_rows.len() - prefix
        && suffix < a_rows.len() - prefix
        && b_rows[b_rows.len() - 1 - suffix].sig == a_rows[a_rows.len() - 1 - suffix].sig
    {
        suffix += 1;
    }

    let b_mid = &b_rows[prefix..b_rows.len() - suffix];
    let a_mid = &a_rows[prefix..a_rows.len() - suffix];

    let mut anchors: Vec<(usize, usize)> = Vec::with_capacity(prefix + suffix + b_mid.len());
    for i in 0..prefix {
        anchors.push((i, i));
    }

    let n = b_mid.len();
    let m = a_mid.len();
    if n > 0 && m > 0 {
        if n.saturating_mul(m) > 250_000 {
            return None;
        }
        let stride = m + 1;
        let mut dp = vec![0u32; (n + 1) * stride];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * stride + j] = if b_mid[i].sig == a_mid[j].sig {
                    dp[(i + 1) * stride + (j + 1)] + 1
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < n && j < m {
            if b_mid[i].sig == a_mid[j].sig {
                anchors.push((prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }

    for k in 0..suffix {
        anchors.push((b_rows.len() - suffix + k, a_rows.len() - suffix + k));
    }

    // Require at least one shifted matching row so plain in-place edits stay exact.
    let has_shift = anchors.iter().any(|&(bi, ai)| b_rows[bi].row != a_rows[ai].row);
    if !has_shift {
        return None;
    }

    let mut row_changes = Vec::new();
    let mut cell_changes = Vec::new();

    let emit_row_cells = |bucket: &RowBucket<'_>,
                          is_added: bool,
                          out: &mut Vec<CellChange>| {
        for (&col, val) in &bucket.cells {
            if let Ok(coord) = CellCoord::new(bucket.row, col) {
                let ch = if is_added {
                    make_cell_change(sheet_name, coord, None, Some(val))
                } else {
                    make_cell_change(sheet_name, coord, Some(val), None)
                };
                if let Some(c) = ch {
                    out.push(c);
                }
            }
        }
    };

    let diff_row_pair = |b_bucket: &RowBucket<'_>,
                         a_bucket: &RowBucket<'_>,
                         out: &mut Vec<CellChange>| {
        let mut cols: BTreeSet<u32> = BTreeSet::new();
        cols.extend(b_bucket.cells.keys().copied());
        cols.extend(a_bucket.cells.keys().copied());
        for col in cols {
            if let Ok(coord) = CellCoord::new(a_bucket.row, col) {
                if let Some(ch) = make_cell_change(
                    sheet_name,
                    coord,
                    b_bucket.cells.get(&col).copied(),
                    a_bucket.cells.get(&col).copied(),
                ) {
                    out.push(ch);
                }
            }
        }
    };

    let mut prev_bi = 0usize;
    let mut prev_ai = 0usize;
    let mut prev_delta: i64 = 0;

    for &(bi, ai) in &anchors {
        let b_gap = bi - prev_bi;
        let a_gap = ai - prev_ai;
        let common = b_gap.min(a_gap);

        for k in 0..common {
            diff_row_pair(&b_rows[prev_bi + k], &a_rows[prev_ai + k], &mut cell_changes);
        }
        for k in common..b_gap {
            let row = b_rows[prev_bi + k].row;
            push_row_change(&mut row_changes, sheet_name, "deleted", Some(row), None, 1);
            emit_row_cells(&b_rows[prev_bi + k], false, &mut cell_changes);
        }
        for k in common..a_gap {
            let row = a_rows[prev_ai + k].row;
            push_row_change(&mut row_changes, sheet_name, "inserted", None, Some(row), 1);
            emit_row_cells(&a_rows[prev_ai + k], true, &mut cell_changes);
        }

        // Detect blank inserted/deleted rows revealed by row-number shift on identical anchors.
        let cur_delta = i64::from(a_rows[ai].row) - i64::from(b_rows[bi].row);
        let accounted_delta = (a_gap as i64) - (b_gap as i64);
        let blank_delta = (cur_delta - prev_delta) - accounted_delta;
        if blank_delta > 0 {
            let start_row = a_rows[ai].row.saturating_sub(blank_delta as u32);
            push_row_change(
                &mut row_changes,
                sheet_name,
                "inserted",
                None,
                Some(start_row),
                blank_delta as usize,
            );
        } else if blank_delta < 0 {
            let count = (-blank_delta) as usize;
            let start_row = b_rows[bi].row.saturating_sub(count as u32);
            push_row_change(
                &mut row_changes,
                sheet_name,
                "deleted",
                Some(start_row),
                None,
                count,
            );
        }

        prev_bi = bi + 1;
        prev_ai = ai + 1;
        prev_delta = cur_delta;
    }

    let b_tail = b_rows.len() - prev_bi;
    let a_tail = a_rows.len() - prev_ai;
    let common = b_tail.min(a_tail);
    for k in 0..common {
        diff_row_pair(&b_rows[prev_bi + k], &a_rows[prev_ai + k], &mut cell_changes);
    }
    for k in common..b_tail {
        let row = b_rows[prev_bi + k].row;
        push_row_change(&mut row_changes, sheet_name, "deleted", Some(row), None, 1);
        emit_row_cells(&b_rows[prev_bi + k], false, &mut cell_changes);
    }
    for k in common..a_tail {
        let row = a_rows[prev_ai + k].row;
        push_row_change(&mut row_changes, sheet_name, "inserted", None, Some(row), 1);
        emit_row_cells(&a_rows[prev_ai + k], true, &mut cell_changes);
    }

    Some((row_changes, cell_changes))
}

fn value_type_name(v: &CellValue) -> &'static str {
    match v {
        CellValue::Empty => "empty",
        CellValue::Number(_) => "number",
        CellValue::Text(_) => "text",
        CellValue::Bool(_) => "bool",
        CellValue::Error(_) => "error",
        CellValue::Array { .. } => "array",
        CellValue::Image(_) => "image",
    }
}

fn format_diff_value(val: &str, typ: &str, other_typ: &str) -> String {
    if typ != other_typ && typ != "empty" && other_typ != "empty" {
        if typ == "text" {
            format!("\"{val}\" (text)")
        } else {
            format!("{val} ({typ})")
        }
    } else if val.is_empty() && typ == "text" && other_typ == "empty" {
        "\"\" (text)".to_owned()
    } else {
        val.to_owned()
    }
}

fn values_equal(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => {
            if *x == *y {
                true
            } else {
                x.to_bits() == y.to_bits()
            }
        }
        _ => a == b,
    }
}

fn format_value_plain(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { rows, cols, .. } => format!("[array {rows}x{cols}]"),
        CellValue::Image(img) => format!("[image {}]", img.alt_text),
    }
}

fn format_cell_md(formula: Option<&str>, value: &str) -> String {
    match (formula, value.is_empty()) {
        (None, true) => "-".to_owned(),
        (None, false) => md_code(value),
        (Some(f), true) => md_code(f),
        (Some(f), false) => format!("{} ({})", md_code(f), md_code(value)),
    }
}

fn md_code(s: &str) -> String {
    let sanitized = s.replace('\r', "").replace('\n', " ").replace('|', "\\|");
    let tick = if sanitized.contains('`') { "``" } else { "`" };
    if tick.len() == 2 {
        format!("{tick} {sanitized} {tick}")
    } else {
        format!("{tick}{sanitized}{tick}")
    }
}

fn md_escape_cell(s: &str) -> String {
    s.replace('\r', "").replace('\n', " ").replace('|', "\\|")
}

fn render_diff_markdown(s: &DiffSummary, max_rows: usize) -> String {
    let mut out = String::new();
    let total_sheets = s.sheets_added + s.sheets_removed + s.sheets_modified;
    let total_cells = s.cells_added + s.cells_removed + s.cells_modified;

    out.push_str("## ClearGrid Diff Report\n\n");
    out.push_str(&format!("- **Before:** {}\n", md_code(&s.before_path)));
    out.push_str(&format!("- **After:** {}\n", md_code(&s.after_path)));
    out.push_str(&format!(
        "- **Sheets changed:** {total_sheets} (added: {}, removed: {}, modified: {})\n",
        s.sheets_added, s.sheets_removed, s.sheets_modified
    ));
    out.push_str(&format!(
        "- **Cells changed:** {total_cells} (added: {}, removed: {}, modified: {})\n",
        s.cells_added, s.cells_removed, s.cells_modified
    ));
    if s.rows_inserted > 0 || s.rows_deleted > 0 {
        out.push_str(&format!(
            "- **Row shifts:** inserted: {}, deleted: {}\n",
            s.rows_inserted, s.rows_deleted
        ));
    }
    out.push_str(&format!("- **Formulas changed:** {}\n", s.formulas_changed));
    out.push_str(&format!("- **New errors:** {}\n", s.new_errors));
    out.push_str(&format!(
        "- **Risk X-Ray:** score {} -> {} | new: {} | acked: {}\n",
        s.before_report.risk_score,
        s.after_report.risk_score,
        s.new_risks.len(),
        s.acked_risks.len()
    ));

    if !s.row_changes.is_empty() {
        out.push_str("\n### Structural Row Changes\n\n");
        for rc in &s.row_changes {
            let at = rc.after_row.or(rc.before_row).unwrap_or(1);
            out.push_str(&format!(
                "- {} **{}** {} row(s) at row {}\n",
                md_code(&rc.sheet),
                rc.kind,
                rc.count,
                at
            ));
        }
    }

    out.push_str("\n### Cell Changes\n\n");
    if s.changes.is_empty() {
        out.push_str("No cell changes detected.\n");
    } else {
        out.push_str("| Location | Change | Before | After |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for ch in s.changes.iter().take(max_rows) {
            let loc = format!("{}!{}", ch.sheet, ch.cell);
            let bv = format_diff_value(&ch.before_value, ch.before_type, ch.after_type);
            let av = format_diff_value(&ch.after_value, ch.after_type, ch.before_type);
            let before = format_cell_md(ch.before_formula.as_deref(), &bv);
            let after = format_cell_md(ch.after_formula.as_deref(), &av);
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                md_code(&loc),
                ch.kind,
                before,
                after
            ));
        }
        if s.changes.len() > max_rows {
            out.push_str(&format!(
                "\n_... and {} more cell changes (truncated at --max-rows {max_rows})._\n",
                s.changes.len() - max_rows
            ));
        }
    }

    out.push_str("\n### Risk X-Ray (New Findings)\n\n");
    if s.new_risks.is_empty() {
        out.push_str("No new Risk X-Ray findings.\n");
    } else {
        out.push_str("| Severity | Kind | Location | Message |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for f in &s.new_risks {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                f.severity.as_str(),
                md_code(&f.category),
                md_code(&f.location),
                md_escape_cell(&f.message)
            ));
        }
    }

    if !s.acked_risks.is_empty() {
        let label = if s.baseline_used {
            "Acknowledged baseline findings suppressed"
        } else {
            "Pre-existing findings unchanged from before"
        };
        out.push_str(&format!("\n_{label}: {}_\n", s.acked_risks.len()));
    }

    out
}

fn render_diff_text(s: &DiffSummary, max_rows: usize) -> String {
    let mut out = String::new();
    let total_cells = s.cells_added + s.cells_removed + s.cells_modified;
    let row_info = if s.rows_inserted > 0 || s.rows_deleted > 0 {
        format!(", +{} -{} rows", s.rows_inserted, s.rows_deleted)
    } else {
        String::new()
    };
    out.push_str(&format!(
        "diff {} -> {}: {} cells changed ({} formulas, {} new errors{row_info}), risk {} -> {} (new={}, acked={})\n",
        s.before_path,
        s.after_path,
        total_cells,
        s.formulas_changed,
        s.new_errors,
        s.before_report.risk_score,
        s.after_report.risk_score,
        s.new_risks.len(),
        s.acked_risks.len()
    ));
    for rc in &s.row_changes {
        let at = rc.after_row.or(rc.before_row).unwrap_or(1);
        out.push_str(&format!(
            "  {} [row {}]: {} row(s) at row {at}\n",
            rc.sheet, rc.kind, rc.count
        ));
    }
    for ch in s.changes.iter().take(max_rows) {
        let bv = format_diff_value(&ch.before_value, ch.before_type, ch.after_type);
        let av = format_diff_value(&ch.after_value, ch.after_type, ch.before_type);
        let detail = if ch.before_formula.is_some() && ch.before_formula == ch.after_formula {
            let f = ch.before_formula.as_deref().unwrap_or("");
            format!("{f} ({bv} -> {av})")
        } else {
            let b = match (&ch.before_formula, bv.is_empty()) {
                (Some(f), false) => format!("{f} ({bv})"),
                (Some(f), true) => f.clone(),
                (None, _) => bv,
            };
            let a = match (&ch.after_formula, av.is_empty()) {
                (Some(f), false) => format!("{f} ({av})"),
                (Some(f), true) => f.clone(),
                (None, _) => av,
            };
            format!("{b} -> {a}")
        };
        out.push_str(&format!("  {}!{} [{}]: {detail}\n", ch.sheet, ch.cell, ch.kind));
    }
    if s.changes.len() > max_rows {
        out.push_str(&format!(
            "  ... {} more cell changes\n",
            s.changes.len() - max_rows
        ));
    }
    for f in &s.new_risks {
        out.push_str(&format!(
            "  NEW RISK [{}] {} {}: {}\n",
            f.severity.as_str(),
            f.category,
            f.location,
            f.message
        ));
    }
    out
}

fn findings_to_json(findings: &[RiskFinding]) -> String {
    let items = findings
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
    format!("[{items}]")
}

fn render_diff_json(s: &DiffSummary) -> String {
    let row_changes = s
        .row_changes
        .iter()
        .map(|rc| {
            let br = rc.before_row.map_or_else(|| "null".to_owned(), |r| r.to_string());
            let ar = rc.after_row.map_or_else(|| "null".to_owned(), |r| r.to_string());
            format!(
                "{{\"sheet\":\"{}\",\"kind\":\"{}\",\"before_row\":{br},\"after_row\":{ar},\"count\":{}}}",
                json_escape(&rc.sheet),
                rc.kind,
                rc.count
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let changes = s
        .changes
        .iter()
        .map(|ch| {
            let bf = match &ch.before_formula {
                Some(f) => format!("\"{}\"", json_escape(f)),
                None => "null".to_owned(),
            };
            let af = match &ch.after_formula {
                Some(f) => format!("\"{}\"", json_escape(f)),
                None => "null".to_owned(),
            };
            format!(
                "{{\"sheet\":\"{}\",\"cell\":\"{}\",\"kind\":\"{}\",\"formula_changed\":{},\"new_error\":{},\"before_formula\":{bf},\"after_formula\":{af},\"before_value\":\"{}\",\"after_value\":\"{}\",\"before_type\":\"{}\",\"after_type\":\"{}\"}}",
                json_escape(&ch.sheet),
                json_escape(&ch.cell),
                ch.kind,
                ch.formula_changed,
                ch.new_error,
                json_escape(&ch.before_value),
                json_escape(&ch.after_value),
                ch.before_type,
                ch.after_type,
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"before\":\"{}\",\"after\":\"{}\",\"sheets_added\":{},\"sheets_removed\":{},\"sheets_modified\":{},\"rows_inserted\":{},\"rows_deleted\":{},\"cells_added\":{},\"cells_removed\":{},\"cells_modified\":{},\"formulas_changed\":{},\"new_errors\":{},\"risk_before\":{},\"risk_after\":{},\"row_changes\":[{row_changes}],\"changes\":[{changes}],\"new_risks\":{},\"acked_risks\":{}}}\n",
        json_escape(&s.before_path),
        json_escape(&s.after_path),
        s.sheets_added,
        s.sheets_removed,
        s.sheets_modified,
        s.rows_inserted,
        s.rows_deleted,
        s.cells_added,
        s.cells_removed,
        s.cells_modified,
        s.formulas_changed,
        s.new_errors,
        s.before_report.risk_score,
        s.after_report.risk_score,
        findings_to_json(&s.new_risks),
        findings_to_json(&s.acked_risks),
    )
}

fn render_xray_json(
    file_path: &str,
    report: &RiskReport,
    new_findings: &[RiskFinding],
    acked_findings: &[RiskFinding],
    baseline_used: bool,
) -> String {
    format!(
        "{{\"file\":\"{}\",\"risk_score\":{},\"formula_count\":{},\"error_cells\":{},\"volatile_formulas\":{},\"hardcoded_in_formulas\":{},\"circular_refs\":{},\"external_links\":{},\"hidden_sheets\":{},\"baseline_used\":{},\"new_count\":{},\"acked_count\":{},\"new_findings\":{},\"acked_findings\":{}}}",
        json_escape(file_path),
        report.risk_score,
        report.formula_count,
        report.error_cells,
        report.volatile_formulas,
        report.hardcoded_in_formulas,
        report.circular_refs,
        report.external_links,
        report.hidden_sheets,
        baseline_used,
        new_findings.len(),
        acked_findings.len(),
        findings_to_json(new_findings),
        findings_to_json(acked_findings),
    )
}

fn render_xray_markdown(
    file_path: &str,
    report: &RiskReport,
    new_findings: &[RiskFinding],
    acked_findings: &[RiskFinding],
    baseline_used: bool,
) -> String {
    let mut out = String::new();
    out.push_str("## ClearGrid Risk X-Ray\n\n");
    out.push_str(&format!("- **File:** {}\n", md_code(file_path)));
    out.push_str(&format!(
        "- **Score:** {} | formulas: {} | errors: {} | volatile: {} | circular: {} | external: {} | hidden sheets: {}\n",
        report.risk_score,
        report.formula_count,
        report.error_cells,
        report.volatile_formulas,
        report.circular_refs,
        report.external_links,
        report.hidden_sheets
    ));
    if baseline_used {
        out.push_str(&format!(
            "- **Baseline:** new: {} | acked: {}\n",
            new_findings.len(),
            acked_findings.len()
        ));
    }
    out.push_str("\n### Findings\n\n");
    if new_findings.is_empty() {
        out.push_str("No new Risk X-Ray findings.\n");
    } else {
        out.push_str("| Severity | Kind | Location | Message |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for f in new_findings {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                f.severity.as_str(),
                md_code(&f.category),
                md_code(&f.location),
                md_escape_cell(&f.message)
            ));
        }
    }
    if baseline_used && !acked_findings.is_empty() {
        out.push_str(&format!(
            "\n_Acknowledged baseline findings suppressed: {}_\n",
            acked_findings.len()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{CellRange1, DateSystem, TableDef};
    use xlsx_io::{PackageKind, SheetModel};

    #[test]
    fn eval_supports_structured_table_refs_and_date1904() {
        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1904);
        let mut sh = SheetModel::new("Sheet1");
        let a1 = CellCoord::new(1, 1).unwrap();
        let a2 = CellCoord::new(2, 1).unwrap();
        let a3 = CellCoord::new(3, 1).unwrap();
        let b1 = CellCoord::new(1, 2).unwrap();
        let b2 = CellCoord::new(2, 2).unwrap();
        sh.set_cell(a1, CellValue::Text("Amount".to_owned()), None);
        sh.set_cell(a2, CellValue::number(15.0), None);
        sh.set_cell(a3, CellValue::number(25.0), None);
        sh.set_cell(b1, CellValue::Empty, Some("SUM(Sales[Amount])".to_owned()));
        sh.set_cell(b2, CellValue::Empty, Some("DATE(1904,1,1)".to_owned()));
        sh.tables.push(TableDef {
            name: "Sales".to_owned(),
            sheet: 0,
            range: CellRange1::new(a1.row, a1.col, a3.row, a3.col),
            columns: vec!["Amount".to_owned()],
            header_row_count: 1,
            totals_row_count: 0,
        });
        pkg.sheets.push(sh);

        let computed = eval_missing_values(&pkg);
        assert_eq!(computed.get(&(0, b1)), Some(&CellValue::Number(40.0)));
        assert_eq!(computed.get(&(0, b2)), Some(&CellValue::Number(0.0)));
    }

    #[test]
    fn eval_supports_defined_names_and_subtotal_109_hidden_rows() {
        use engine_core::NamedRange;

        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        pkg.defined_names
            .push(NamedRange::workbook("TaxRate", "=0.2"));
        pkg.defined_names
            .push(NamedRange::workbook("BaseVals", "=Sheet1!$A$1:$A$3"));
        let mut sh = SheetModel::new("Sheet1");
        let a1 = CellCoord::new(1, 1).unwrap();
        let a2 = CellCoord::new(2, 1).unwrap();
        let a3 = CellCoord::new(3, 1).unwrap();
        let b1 = CellCoord::new(1, 2).unwrap();
        let b2 = CellCoord::new(2, 2).unwrap();
        let b3 = CellCoord::new(3, 2).unwrap();
        sh.hidden_rows.push(2);
        sh.set_cell(a1, CellValue::number(10.0), None);
        sh.set_cell(a2, CellValue::number(20.0), None);
        sh.set_cell(a3, CellValue::number(30.0), None);
        sh.set_cell(b1, CellValue::Empty, Some("SUM(BaseVals)*TaxRate".to_owned()));
        sh.set_cell(b2, CellValue::Empty, Some("SUBTOTAL(109,A1:A3)".to_owned()));
        sh.set_cell(b3, CellValue::Empty, Some("SUBTOTAL(9,A1:A3)".to_owned()));
        pkg.sheets.push(sh);

        let computed = eval_missing_values(&pkg);
        assert_eq!(computed.get(&(0, b1)), Some(&CellValue::Number(12.0)));
        assert_eq!(computed.get(&(0, b2)), Some(&CellValue::Number(40.0)));
        assert_eq!(computed.get(&(0, b3)), Some(&CellValue::Number(60.0)));
    }

    #[test]
    fn eval_supports_sum_whole_column_without_cache() {
        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut sh = SheetModel::new("Sheet1");
        let a1 = CellCoord::new(1, 1).unwrap();
        let a2 = CellCoord::new(2, 1).unwrap();
        let a5 = CellCoord::new(5, 1).unwrap();
        let b1 = CellCoord::new(1, 2).unwrap();
        sh.set_cell(a1, CellValue::number(10.0), None);
        sh.set_cell(a2, CellValue::number(20.0), None);
        sh.set_cell(a5, CellValue::number(30.0), None);
        sh.set_cell(b1, CellValue::Empty, Some("SUM(A:A)".to_owned()));
        pkg.sheets.push(sh);

        let computed = eval_missing_values(&pkg);
        assert_eq!(computed.get(&(0, b1)), Some(&CellValue::Number(60.0)));
    }

    #[test]
    fn diff_shows_cached_values_when_only_formula_result_changes() {
        let mut before = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut bsh = SheetModel::new("Sheet1");
        let a1 = CellCoord::new(1, 1).unwrap();
        let b1 = CellCoord::new(1, 2).unwrap();
        bsh.set_cell(a1, CellValue::number(5.0), None);
        bsh.set_cell(b1, CellValue::number(10.0), Some("=A1*2".to_owned()));
        before.sheets.push(bsh);

        let mut after = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut ash = SheetModel::new("Sheet1");
        ash.set_cell(a1, CellValue::number(5.0), None);
        ash.set_cell(b1, CellValue::number(20.0), Some("=A1*2".to_owned()));
        after.sheets.push(ash);

        let summary = compute_diff("before.xlsx", &before, "after.xlsx", &after, None);
        let text = render_diff_text(&summary, 50);
        let md = render_diff_markdown(&summary, 50);
        assert!(text.contains("=A1*2 (10 -> 20)"), "unexpected text diff:\n{text}");
        assert!(!text.contains("=A1*2 -> =A1*2"), "regression in text diff:\n{text}");
        assert!(md.contains("`=A1*2` (`10`)") && md.contains("`=A1*2` (`20`)"), "unexpected md:\n{md}");
    }

    #[test]
    fn diff_shows_explicit_types_when_number_becomes_text() {
        let mut before = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut bsh = SheetModel::new("Sheet1");
        let a1 = CellCoord::new(1, 1).unwrap();
        bsh.set_cell(a1, CellValue::number(1.0), None);
        before.sheets.push(bsh);

        let mut after = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut ash = SheetModel::new("Sheet1");
        ash.set_cell(a1, CellValue::Text("1".to_owned()), None);
        after.sheets.push(ash);

        let summary = compute_diff("before.cgrid", &before, "after.cgrid", &after, None);
        let text = render_diff_text(&summary, 50);
        let md = render_diff_markdown(&summary, 50);
        let json = render_diff_json(&summary);
        assert!(text.contains("1 (number) -> \"1\" (text)"), "unexpected text diff:\n{text}");
        assert!(md.contains("`1 (number)`") && md.contains("`\"1\" (text)`"), "unexpected md:\n{md}");
        assert!(
            json.contains("\"before_type\":\"number\"") && json.contains("\"after_type\":\"text\""),
            "unexpected json:\n{json}"
        );
    }

    #[test]
    fn diff_aligns_inserted_row_above_100_row_table() {
        let mut before = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut bsh = SheetModel::new("Sheet1");
        for r in 1..=100u32 {
            bsh.set_cell(
                CellCoord::new(r, 1).unwrap(),
                CellValue::Text(format!("item-{r}")),
                None,
            );
            bsh.set_cell(
                CellCoord::new(r, 2).unwrap(),
                CellValue::number(r as f64 * 10.0),
                None,
            );
        }
        before.sheets.push(bsh);

        // Case 1: insert populated row 1 above the 100-row table.
        let mut after_pop = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut ash = SheetModel::new("Sheet1");
        ash.set_cell(
            CellCoord::new(1, 1).unwrap(),
            CellValue::Text("NEW_HEADER".to_owned()),
            None,
        );
        ash.set_cell(
            CellCoord::new(1, 2).unwrap(),
            CellValue::Text("VAL".to_owned()),
            None,
        );
        for r in 1..=100u32 {
            ash.set_cell(
                CellCoord::new(r + 1, 1).unwrap(),
                CellValue::Text(format!("item-{r}")),
                None,
            );
            ash.set_cell(
                CellCoord::new(r + 1, 2).unwrap(),
                CellValue::number(r as f64 * 10.0),
                None,
            );
        }
        after_pop.sheets.push(ash);

        let s_pop = compute_diff("b.cgrid", &before, "a.cgrid", &after_pop, None);
        assert_eq!(s_pop.rows_inserted, 1);
        assert_eq!(s_pop.rows_deleted, 0);
        assert_eq!(s_pop.cells_modified, 0);
        assert_eq!(s_pop.cells_added, 2);
        assert_eq!(s_pop.cells_removed, 0);

        // Case 2: insert blank row 1 above the 100-row table.
        let mut after_blank = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut absh = SheetModel::new("Sheet1");
        for r in 1..=100u32 {
            absh.set_cell(
                CellCoord::new(r + 1, 1).unwrap(),
                CellValue::Text(format!("item-{r}")),
                None,
            );
            absh.set_cell(
                CellCoord::new(r + 1, 2).unwrap(),
                CellValue::number(r as f64 * 10.0),
                None,
            );
        }
        after_blank.sheets.push(absh);

        let s_blank = compute_diff("b.cgrid", &before, "a.cgrid", &after_blank, None);
        assert_eq!(s_blank.rows_inserted, 1);
        assert_eq!(s_blank.rows_deleted, 0);
        assert_eq!(s_blank.cells_modified, 0);
        assert_eq!(s_blank.cells_added, 0);
        assert_eq!(s_blank.cells_removed, 0);

        // Case 3: delete row 1 from top of the 100-row table.
        let mut after_del = WorkbookPackage::new(PackageKind::Xlsx, DateSystem::Date1900);
        let mut adsh = SheetModel::new("Sheet1");
        for r in 2..=100u32 {
            adsh.set_cell(
                CellCoord::new(r - 1, 1).unwrap(),
                CellValue::Text(format!("item-{r}")),
                None,
            );
            adsh.set_cell(
                CellCoord::new(r - 1, 2).unwrap(),
                CellValue::number(r as f64 * 10.0),
                None,
            );
        }
        after_del.sheets.push(adsh);

        let s_del = compute_diff("b.cgrid", &before, "a.cgrid", &after_del, None);
        assert_eq!(s_del.rows_inserted, 0);
        assert_eq!(s_del.rows_deleted, 1);
        assert_eq!(s_del.cells_modified, 0);
        assert_eq!(s_del.cells_removed, 2);

        // Case 4: insert row 1 AND edit shifted cell B51 (was B50).
        let mut after_both = after_pop;
        after_both.sheets[0].set_cell(
            CellCoord::new(51, 2).unwrap(),
            CellValue::number(999.0),
            None,
        );
        let s_both = compute_diff("b.cgrid", &before, "a.cgrid", &after_both, None);
        assert_eq!(s_both.rows_inserted, 1);
        assert_eq!(s_both.cells_modified, 1);
        assert_eq!(s_both.cells_added, 2);
        assert!(s_both.changes.iter().any(|c| c.cell == "B51" && c.kind == "value"));
    }
}
