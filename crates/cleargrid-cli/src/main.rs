#![forbid(unsafe_code)]

mod ci;
mod mcp;

use std::io::{self, Read};

use agent_bridge::{BridgeSession, PermissionMode, MCP_PROTOCOL_VERSION};
use analytics_solver::{
    descriptive_stats, exponential_smoothing, goal_seek, histogram, linear_regression,
    moving_average, pearson_correlation, solve_lp_simplex, variance_ratio,
};
use auditing_views::{
    check_cell_flags, clamp_zoom, compute_status_aggregates, display_cell_content, AuditCellKind,
    DependencyAudit, FreezePane, StatusItem,
};
use calc_graph::eval_standalone_formula;
use engine_core::{
    col_index_to_label, col_label_to_index, format_sheet_name, parse_a1_ref, parse_error_code,
    resolve_r1c1_ref, CellCoord, CellValue,
};
use formatting_print_review::{
    can_edit_cell, compute_page_count, expand_header_footer, fallback_font, format_value,
    CellProtection, HeaderFooterContext, SheetProtection,
};
use formula_parser::{parse_formula, ParseError};
use functions_core::eval_with_core_functions;
use i18n_locales::{
    canonicalize_formula, format_number_locale, is_rtl, localize_formula, ui_lookup,
};
use legacy_formats::{
    decode_rk, decode_xlsb_id, decode_xlsb_len, detect_delimiter, detect_encoding,
    infer_csv_value, parse_csv_line, parse_ods_value,
};
use settings_engine::{
    clamp_autosave_secs, clamp_font_size, clamp_sheet_count, shortcut_for, CalcMode, KeyAction,
    Platform,
};
use tables_charts::{
    chart_axis_bounds, eval_cond_rules, filter_rows, pivot_aggregate, sparkline_normalize,
    validate_cell, CondPredicate, CondRule, FilterPredicate, PivotAgg, Slicer, TableDef,
    ValidationRule,
};
use ui_grid::{
    autofill_numeric, autofill_text_num, cycle_ref_abs, flash_fill_infer_apply, toggle_checkbox,
    AxisLayout, CommandRegistry, Selection,
};
use xlsx_io::{
    check_zip_bomb, content_type_for_ext, crc32, format_cell_xml, validate_xml_safety,
    validate_zip_path, xml_escape, xml_unescape, ZipLimits,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        let code = ci::run_cli_args(&args);
        std::process::exit(code);
    }

    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("failed to read stdin");
        std::process::exit(1);
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        println!(
            "{{\"status\":\"ok\",\"engine\":\"cleargrid\",\"version\":\"{}\"}}",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

    let op = extract_json_string(trimmed, "op").unwrap_or_default();
    let out = match op.as_str() {
        "col_index_to_label" => {
            let col = extract_json_u32(trimmed, "col").unwrap_or(0);
            match col_index_to_label(col) {
                Ok(label) => json_text(&label),
                Err(e) => json_error(e.as_str()),
            }
        }
        "col_label_to_index" => {
            let label = extract_json_string(trimmed, "label").unwrap_or_default();
            match col_label_to_index(&label) {
                Ok(idx) => json_number(f64::from(idx)),
                Err(e) => json_error(e.as_str()),
            }
        }
        "parse_a1" => {
            let r = extract_json_string(trimmed, "ref").unwrap_or_default();
            match parse_a1_ref(&r) {
                Ok(a1) => json_text(&a1.format()),
                Err(e) => json_error(e.as_str()),
            }
        }
        "resolve_r1c1" => {
            let r = extract_json_string(trimmed, "ref").unwrap_or_default();
            let orow = extract_json_u32(trimmed, "origin_row").unwrap_or(1);
            let ocol = extract_json_u32(trimmed, "origin_col").unwrap_or(1);
            match CellCoord::new(orow, ocol).and_then(|o| resolve_r1c1_ref(&r, o)) {
                Ok(coord) => json_text(&coord.format_a1()),
                Err(e) => json_error(e.as_str()),
            }
        }
        "format_sheet_name" => {
            let name = extract_json_string(trimmed, "name").unwrap_or_default();
            json_text(&format_sheet_name(&name))
        }
        "parse_error" => {
            let code = extract_json_string(trimmed, "code").unwrap_or_default();
            match parse_error_code(&code) {
                Some(e) => json_error(e.as_str()),
                None => json_text("INVALID"),
            }
        }
        "normalize_number" => {
            let bits = extract_json_string(trimmed, "bits").unwrap_or_default();
            let raw = match bits.as_str() {
                "neg_zero" => -0.0_f64,
                "nan" => f64::NAN,
                "pos_inf" => f64::INFINITY,
                "neg_inf" => f64::NEG_INFINITY,
                "subnormal" => f64::from_bits(1),
                _ => f64::NAN,
            };
            match CellValue::number(raw) {
                CellValue::Number(v) => json_number(v),
                CellValue::Error(e) => json_error(e.as_str()),
                _ => json_error("#NUM!"),
            }
        }
        "parse_sexp" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            match parse_formula(&f) {
                Ok(expr) => json_text(&expr.format_sexp()),
                Err(ParseError::Empty) | Err(ParseError::Syntax(_)) => json_error("SYNTAX"),
                Err(ParseError::InvalidRef(e)) => json_error(e.as_str()),
            }
        }
        "eval_expr" => cell_value_to_json(&eval_standalone_formula(
            &extract_json_string(trimmed, "formula").unwrap_or_default(),
        )),
        "eval_fn" => cell_value_to_json(&eval_with_core_functions(
            &extract_json_string(trimmed, "formula").unwrap_or_default(),
        )),
        "localize_formula" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            let loc = extract_json_string(trimmed, "locale").unwrap_or_else(|| "en".to_owned());
            json_text(&localize_formula(&f, &loc))
        }
        "canonicalize_formula" => {
            let f = extract_json_string(trimmed, "formula").unwrap_or_default();
            let loc = extract_json_string(trimmed, "locale").unwrap_or_else(|| "en".to_owned());
            json_text(&canonicalize_formula(&f, &loc))
        }
        "locale_direction" => {
            let loc = extract_json_string(trimmed, "locale").unwrap_or_else(|| "en".to_owned());
            json_text(if is_rtl(&loc) { "rtl" } else { "ltr" })
        }
        "ui_lookup" => {
            let loc = extract_json_string(trimmed, "locale").unwrap_or_else(|| "en".to_owned());
            let key = extract_json_string(trimmed, "key").unwrap_or_default();
            json_text(ui_lookup(&loc, &key).unwrap_or(""))
        }
        "format_num_locale" => {
            let val_s = extract_json_string(trimmed, "value").unwrap_or_else(|| "0".to_owned());
            let val = val_s.parse::<f64>().unwrap_or(0.0);
            let dec = extract_json_u32(trimmed, "decimals").unwrap_or(0) as usize;
            let loc = extract_json_string(trimmed, "locale").unwrap_or_else(|| "en".to_owned());
            json_text(&format_number_locale(val, dec, &loc))
        }
        "validate_zip_path" => {
            let p = extract_json_string(trimmed, "path").unwrap_or_default();
            match validate_zip_path(&p) {
                Ok(()) => json_text("OK"),
                Err(_) => json_error("PATH_TRAVERSAL"),
            }
        }
        "validate_xml_safety" => {
            let x = extract_json_string(trimmed, "xml").unwrap_or_default();
            match validate_xml_safety(&x) {
                Ok(()) => json_text("OK"),
                Err(_) => json_error("XXE_FORBIDDEN"),
            }
        }
        "check_zip_bomb" => {
            let comp = u64::from(extract_json_u32(trimmed, "compressed").unwrap_or(0));
            let uncomp = u64::from(extract_json_u32(trimmed, "uncompressed").unwrap_or(0));
            match check_zip_bomb(comp, uncomp, 0, 0, &ZipLimits::default()) {
                Ok(()) => json_text("OK"),
                Err(_) => json_error("ZIP_BOMB"),
            }
        }
        "xml_escape" => {
            let t = extract_json_string(trimmed, "text").unwrap_or_default();
            json_text(&xml_escape(&t))
        }
        "xml_unescape" => {
            let t = extract_json_string(trimmed, "text").unwrap_or_default();
            json_text(&xml_unescape(&t))
        }
        "content_type_for_ext" => {
            let e = extract_json_string(trimmed, "ext").unwrap_or_default();
            match content_type_for_ext(&e) {
                Ok(ct) => json_text(ct),
                Err(_) => json_error("UNSUPPORTED_EXT"),
            }
        }
        "crc32_hex" => {
            let t = extract_json_string(trimmed, "text").unwrap_or_default();
            json_text(&format!("{:08X}", crc32(t.as_bytes())))
        }
        "format_cell_xml" => {
            let r = extract_json_string(trimmed, "ref").unwrap_or_default();
            let kind = extract_json_string(trimmed, "kind").unwrap_or_default();
            let val_s = extract_json_string(trimmed, "value").unwrap_or_default();
            let formula = extract_json_string(trimmed, "formula");
            let cv = match kind.as_str() {
                "n" | "formula" => CellValue::number(val_s.parse::<f64>().unwrap_or(0.0)),
                "b" => CellValue::Bool(val_s == "1" || val_s.eq_ignore_ascii_case("true")),
                "e" => parse_error_code(&val_s)
                    .map(CellValue::Error)
                    .unwrap_or(CellValue::Error(engine_core::CellError::Value)),
                "inlineStr" => CellValue::Text(val_s),
                _ => CellValue::Empty,
            };
            json_text(&format_cell_xml(&r, &cv, formula.as_deref()))
        }
        "detect_encoding" => {
            let hex = extract_json_string(trimmed, "hex").unwrap_or_default();
            let bytes = decode_hex(&hex);
            json_text(detect_encoding(&bytes).as_str())
        }
        "detect_delimiter" => {
            let t = extract_json_string(trimmed, "text").unwrap_or_default();
            json_text(&detect_delimiter(&t).to_string())
        }
        "csv_field_count" => {
            let line = extract_json_string(trimmed, "line").unwrap_or_default();
            let delim = extract_json_string(trimmed, "delim")
                .and_then(|s| s.chars().next())
                .unwrap_or(',');
            json_number(parse_csv_line(&line, delim).len() as f64)
        }
        "infer_csv_type" => {
            let t = extract_json_string(trimmed, "text").unwrap_or_default();
            let out = match infer_csv_value(&t) {
                CellValue::Empty => "empty".to_owned(),
                CellValue::Bool(b) => format!("bool:{b}"),
                CellValue::Number(n) => {
                    if n.fract() == 0.0 && n.abs() < 1e15 {
                        format!("number:{}", n as i64)
                    } else {
                        format!("number:{n}")
                    }
                }
                CellValue::Text(s) => format!("text:{s}"),
                CellValue::Error(e) => format!("error:{}", e.as_str()),
                _ => "other".to_owned(),
            };
            json_text(&out)
        }
        "decode_rk" => {
            let raw = extract_json_u32(trimmed, "raw").unwrap_or(0);
            match decode_rk(raw) {
                CellValue::Number(n) => json_number(n),
                CellValue::Error(e) => json_error(e.as_str()),
                _ => json_error("#NUM!"),
            }
        }
        "decode_xlsb_id" => {
            let hex = extract_json_string(trimmed, "hex").unwrap_or_default();
            let bytes = decode_hex(&hex);
            match decode_xlsb_id(&bytes) {
                Some((id, _)) => json_number(f64::from(id)),
                None => json_error("TRUNCATED"),
            }
        }
        "decode_xlsb_len" => {
            let hex = extract_json_string(trimmed, "hex").unwrap_or_default();
            let bytes = decode_hex(&hex);
            match decode_xlsb_len(&bytes) {
                Some((len, _)) => json_number(f64::from(len)),
                None => json_error("TRUNCATED"),
            }
        }
        "ods_parse_value" => {
            let vt = extract_json_string(trimmed, "value_type").unwrap_or_default();
            let raw = extract_json_string(trimmed, "raw").unwrap_or_default();
            match parse_ods_value(&vt, &raw) {
                CellValue::Number(n) => json_number(n),
                CellValue::Bool(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
                CellValue::Text(s) => json_text(&s),
                _ => json_text(""),
            }
        }
        "format_num" => {
            let val_s = extract_json_string(trimmed, "value").unwrap_or_else(|| "0".to_owned());
            let code = extract_json_string(trimmed, "code").unwrap_or_else(|| "General".to_owned());
            let v = CellValue::number(val_s.parse::<f64>().unwrap_or(0.0));
            json_text(&format_value(&v, &code).text)
        }
        "format_num_text" => {
            let text = extract_json_string(trimmed, "text").unwrap_or_default();
            let code = extract_json_string(trimmed, "code").unwrap_or_else(|| "General".to_owned());
            json_text(&format_value(&CellValue::Text(text), &code).text)
        }
        "format_num_color" => {
            let val_s = extract_json_string(trimmed, "value").unwrap_or_else(|| "0".to_owned());
            let code = extract_json_string(trimmed, "code").unwrap_or_else(|| "General".to_owned());
            let v = CellValue::number(val_s.parse::<f64>().unwrap_or(0.0));
            let res = format_value(&v, &code);
            let col = res.color.unwrap_or_default();
            json_text(&format!("{col}|{}", res.text))
        }
        "fallback_font" => {
            let font = extract_json_string(trimmed, "font").unwrap_or_default();
            json_text(fallback_font(&font))
        }
        "expand_hf" => {
            let tpl = extract_json_string(trimmed, "template").unwrap_or_default();
            let page = extract_json_u32(trimmed, "page").unwrap_or(1) as usize;
            let total = extract_json_u32(trimmed, "total").unwrap_or(1) as usize;
            let file = extract_json_string(trimmed, "file").unwrap_or_default();
            let sheet = extract_json_string(trimmed, "sheet").unwrap_or_default();
            let date = extract_json_string(trimmed, "date").unwrap_or_default();
            let ctx = HeaderFooterContext {
                page,
                total_pages: total,
                filename: &file,
                sheet_name: &sheet,
                date_str: &date,
            };
            json_text(&expand_header_footer(&tpl, &ctx))
        }
        "can_edit_cell" => {
            let sp = extract_json_u32(trimmed, "sheet_protected").unwrap_or(0) != 0;
            let cl = extract_json_u32(trimmed, "cell_locked").unwrap_or(1) != 0;
            let allowed = can_edit_cell(
                &SheetProtection { enabled: sp, ..SheetProtection::default() },
                &CellProtection { locked: cl, hidden: false },
            );
            format!("{{\"type\":\"bool\",\"value\":{allowed}}}")
        }
        "page_count" => {
            let rows = extract_json_u32(trimmed, "rows").unwrap_or(0);
            let cols = extract_json_u32(trimmed, "cols").unwrap_or(0);
            let rpp = extract_json_u32(trimmed, "rpp").unwrap_or(1);
            let cpp = extract_json_u32(trimmed, "cpp").unwrap_or(1);
            json_number(f64::from(compute_page_count(rows, cols, rpp, cpp, &[], &[])))
        }
        "shortcut_for" => {
            let act_s = extract_json_string(trimmed, "action").unwrap_or_default();
            let os_s = extract_json_string(trimmed, "os").unwrap_or_default();
            let plat = match os_s.as_str() {
                "macos" => Platform::MacOs,
                "linux" => Platform::Linux,
                _ => Platform::Windows,
            };
            match KeyAction::parse(&act_s) {
                Some(a) => json_text(&shortcut_for(a, plat)),
                None => json_error("UNKNOWN_ACTION"),
            }
        }
        "clamp_font_size" => {
            json_number(f64::from(clamp_font_size(extract_json_u32(trimmed, "val").unwrap_or(0))))
        }
        "clamp_sheet_count" => {
            json_number(f64::from(clamp_sheet_count(extract_json_u32(trimmed, "val").unwrap_or(0))))
        }
        "clamp_autosave" => {
            json_number(f64::from(clamp_autosave_secs(extract_json_u32(trimmed, "val").unwrap_or(0))))
        }
        "calc_mode_xml" => {
            let m = extract_json_string(trimmed, "mode").unwrap_or_default();
            json_text(CalcMode::from_xml(&m).as_xml())
        }
        "goal_seek" => {
            let fn_name = extract_json_string(trimmed, "fn").unwrap_or_default();
            let target = parse_f64_field(trimmed, "target", 0.0);
            let x0 = parse_f64_field(trimmed, "x0", 0.0);
            let res = match fn_name.as_str() {
                "x2_minus_2" => goal_seek(|x| x * x - 2.0, target, x0, 1e-9, 100),
                "x3_minus_8" => goal_seek(|x| x * x * x - 8.0, target, x0, 1e-9, 100),
                "3x_plus_5" => goal_seek(|x| 3.0 * x + 5.0, target, x0, 1e-9, 100),
                "2x" => goal_seek(|x| 2.0 * x, target, x0, 1e-9, 100),
                "x2_plus_1" => goal_seek(|x| x * x + 1.0, target, x0, 1e-9, 100),
                "const_5" => goal_seek(|_| 5.0, target, x0, 1e-9, 100),
                _ => Err(analytics_solver::SolverError::InvalidInput),
            };
            match res {
                Ok(v) => json_number(v),
                Err(e) => json_error(e.as_str()),
            }
        }
        "lp_max_obj" | "lp_max_x0" | "lp_max_x1" => {
            let case = extract_json_string(trimmed, "case").unwrap_or_default();
            let sol = match case.as_str() {
                "c3_2" => solve_lp_simplex(
                    &[3.0, 2.0],
                    &[vec![1.0, 1.0], vec![1.0, 0.0], vec![0.0, 1.0]],
                    &[4.0, 2.0, 3.0],
                ),
                "c5_4" => solve_lp_simplex(
                    &[5.0, 4.0],
                    &[vec![6.0, 4.0], vec![1.0, 2.0]],
                    &[24.0, 6.0],
                ),
                "box1" => solve_lp_simplex(
                    &[1.0, 1.0],
                    &[vec![1.0, 0.0], vec![0.0, 1.0]],
                    &[1.0, 1.0],
                ),
                "min_neg" => solve_lp_simplex(&[-2.0, -3.0], &[vec![1.0, 1.0]], &[4.0]),
                "unbounded" => solve_lp_simplex(&[1.0], &[], &[]),
                "infeasible" => solve_lp_simplex(&[1.0], &[vec![0.0]], &[-1.0]),
                _ => Err(analytics_solver::SolverError::InvalidInput),
            };
            match sol {
                Ok(s) if op == "lp_max_obj" => json_number(s.objective),
                Ok(s) if op == "lp_max_x0" => json_number(s.x.first().copied().unwrap_or(0.0)),
                Ok(s) => json_number(s.x.get(1).copied().unwrap_or(0.0)),
                Err(e) => json_error(e.as_str()),
            }
        }
        "desc_stat" => {
            let metric = extract_json_string(trimmed, "metric").unwrap_or_default();
            let data = parse_f64_csv(trimmed, "data");
            match descriptive_stats(&data) {
                Ok(ds) => match metric.as_str() {
                    "count" => json_number(ds.count as f64),
                    "sum" => json_number(ds.sum),
                    "mean" => json_number(ds.mean),
                    "median" => json_number(ds.median),
                    "min" => json_number(ds.min),
                    "max" => json_number(ds.max),
                    "range" => json_number(ds.range),
                    "var" => match ds.sample_variance {
                        Some(v) => json_number(v),
                        None => json_error("#DIV/0!"),
                    },
                    "std" => match ds.sample_std_dev {
                        Some(v) => json_number(v),
                        None => json_error("#DIV/0!"),
                    },
                    _ => json_error("#VALUE!"),
                },
                Err(e) => json_error(e.as_str()),
            }
        }
        "pearson" => {
            let x = parse_f64_csv(trimmed, "x");
            let y = parse_f64_csv(trimmed, "y");
            match pearson_correlation(&x, &y) {
                Ok(v) => json_number(v),
                Err(e) => json_error(e.as_str()),
            }
        }
        "ols" => {
            let metric = extract_json_string(trimmed, "metric").unwrap_or_default();
            let x = parse_f64_csv(trimmed, "x");
            let y = parse_f64_csv(trimmed, "y");
            match linear_regression(&x, &y) {
                Ok(r) => match metric.as_str() {
                    "slope" => json_number(r.slope),
                    "intercept" => json_number(r.intercept),
                    "r2" => json_number(r.r_squared),
                    _ => json_error("#VALUE!"),
                },
                Err(e) => json_error(e.as_str()),
            }
        }
        "histogram" => {
            let data = parse_f64_csv(trimmed, "data");
            let bins = parse_f64_csv(trimmed, "bins");
            match histogram(&data, &bins) {
                Ok(counts) => {
                    let s = counts.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
                    json_text(&s)
                }
                Err(e) => json_error(e.as_str()),
            }
        }
        "moving_avg" => {
            let data = parse_f64_csv(trimmed, "data");
            let period = parse_f64_field(trimmed, "period", 1.0) as usize;
            match moving_average(&data, period) {
                Ok(vals) => json_text(&format_f64_csv(&vals)),
                Err(e) => json_error(e.as_str()),
            }
        }
        "exp_smooth" => {
            let data = parse_f64_csv(trimmed, "data");
            let alpha = parse_f64_field(trimmed, "alpha", 0.5);
            match exponential_smoothing(&data, alpha) {
                Ok(vals) => json_text(&format_f64_csv(&vals)),
                Err(e) => json_error(e.as_str()),
            }
        }
        "variance_ratio" => {
            let x = parse_f64_csv(trimmed, "x");
            let y = parse_f64_csv(trimmed, "y");
            match variance_ratio(&x, &y) {
                Ok(v) => json_number(v),
                Err(e) => json_error(e.as_str()),
            }
        }
        "audit_prec" | "audit_dep" => {
            let mode = extract_json_string(trimmed, "mode").unwrap_or_default();
            let edges_s = extract_json_string(trimmed, "edges").unwrap_or_default();
            let cell = extract_json_string(trimmed, "cell").unwrap_or_default();
            let mut audit = DependencyAudit::new();
            for pair in edges_s.split(',').filter(|s| !s.trim().is_empty()) {
                if let Some((dep, prec)) = pair.split_once(':') {
                    audit.add_edge(dep.trim(), prec.trim());
                }
            }
            let out = match (op.as_str(), mode.as_str()) {
                ("audit_prec", "direct") => audit.direct_precedents(&cell),
                ("audit_prec", _) => audit.all_precedents(&cell),
                (_, "direct") => audit.direct_dependents(&cell),
                _ => audit.all_dependents(&cell),
            };
            json_text(&out.join(","))
        }
        "display_mode" => {
            let show_f = extract_json_u32(trimmed, "show_formulas").unwrap_or(0) != 0;
            let formula = extract_json_string(trimmed, "formula").unwrap_or_default();
            let display = extract_json_string(trimmed, "display").unwrap_or_default();
            json_text(display_cell_content(show_f, &formula, &display))
        }
        "cell_flags" => {
            let kind = AuditCellKind::parse(&extract_json_string(trimmed, "kind").unwrap_or_default());
            let value = extract_json_string(trimmed, "value").unwrap_or_default();
            let has_f = extract_json_u32(trimmed, "has_formula").unwrap_or(0) != 0;
            let locked = extract_json_u32(trimmed, "locked").unwrap_or(1) != 0;
            let prot = extract_json_u32(trimmed, "protected").unwrap_or(0) != 0;
            let flags = check_cell_flags(kind, &value, has_f, locked, prot);
            let s = flags.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(",");
            json_text(&s)
        }
        "clamp_zoom" => {
            json_number(f64::from(clamp_zoom(extract_json_u32(trimmed, "val").unwrap_or(100))))
        }
        "pane_quadrant" => {
            let pane = FreezePane {
                rows: extract_json_u32(trimmed, "frows").unwrap_or(0),
                cols: extract_json_u32(trimmed, "fcols").unwrap_or(0),
            };
            let row = extract_json_u32(trimmed, "row").unwrap_or(1);
            let col = extract_json_u32(trimmed, "col").unwrap_or(1);
            json_text(pane.quadrant(row, col).as_str())
        }
        "status_agg" => {
            let metric = extract_json_string(trimmed, "metric").unwrap_or_default();
            let raw = extract_json_string(trimmed, "items").unwrap_or_default();
            let mut items = Vec::new();
            for tok in raw.split(',').filter(|s| !s.is_empty()) {
                if let Some((tag, val)) = tok.split_once(':') {
                    match tag {
                        "n" => {
                            if let Ok(v) = val.parse::<f64>() {
                                items.push(StatusItem::Number(v));
                            }
                        }
                        "t" => items.push(StatusItem::Text(val.to_owned())),
                        "b" => items.push(StatusItem::Bool(val == "1")),
                        "x" => items.push(StatusItem::Error(val.to_owned())),
                        _ => items.push(StatusItem::Empty),
                    }
                }
            }
            let agg = compute_status_aggregates(&items);
            match metric.as_str() {
                "count" => json_number(agg.count as f64),
                "num_count" => json_number(agg.numerical_count as f64),
                "sum" => match agg.sum {
                    Some(v) => json_number(v),
                    None => json_text("NONE"),
                },
                "avg" => match agg.average {
                    Some(v) => json_number(v),
                    None => json_text("NONE"),
                },
                "min" => match agg.min {
                    Some(v) => json_number(v),
                    None => json_text("NONE"),
                },
                "max" => match agg.max {
                    Some(v) => json_number(v),
                    None => json_text("NONE"),
                },
                _ => json_error("#VALUE!"),
            }
        }
        "visible_range" => {
            let count = extract_json_u32(trimmed, "count").unwrap_or(0);
            let default_sz = extract_json_u32(trimmed, "default_sz").unwrap_or(20);
            let scroll = u64::from(extract_json_u32(trimmed, "scroll").unwrap_or(0));
            let viewport = u64::from(extract_json_u32(trimmed, "viewport").unwrap_or(0));
            let layout = AxisLayout::new(count, default_sz);
            match layout.visible_range(scroll, viewport) {
                Some((a, b)) => json_text(&format!("{a}..{b}")),
                None => json_text(""),
            }
        }
        "hit_test" => {
            let count = extract_json_u32(trimmed, "count").unwrap_or(0);
            let default_sz = extract_json_u32(trimmed, "default_sz").unwrap_or(20);
            let offset = u64::from(extract_json_u32(trimmed, "offset").unwrap_or(0));
            match AxisLayout::new(count, default_sz).hit_test(offset) {
                Some(idx) => json_number(f64::from(idx)),
                None => json_error("#VALUE!"),
            }
        }
        "hit_test_hidden" => {
            let count = extract_json_u32(trimmed, "count").unwrap_or(0);
            let default_sz = extract_json_u32(trimmed, "default_sz").unwrap_or(20);
            let hidden = extract_json_u32(trimmed, "hidden").unwrap_or(0);
            let offset = u64::from(extract_json_u32(trimmed, "offset").unwrap_or(0));
            let mut layout = AxisLayout::new(count, default_sz);
            layout.set_size(hidden, 0);
            match layout.hit_test(offset) {
                Some(idx) => json_number(f64::from(idx)),
                None => json_error("#VALUE!"),
            }
        }
        "sel_bounds" => {
            let r1 = extract_json_u32(trimmed, "r1").unwrap_or(1);
            let c1 = extract_json_u32(trimmed, "c1").unwrap_or(1);
            let r2 = extract_json_u32(trimmed, "r2").unwrap_or(1);
            let c2 = extract_json_u32(trimmed, "c2").unwrap_or(1);
            let (a, b, c, d) = Selection::range(r1, c1, r2, c2).bounds();
            json_text(&format!("{a},{b},{c},{d}"))
        }
        "sel_row" => {
            let row = extract_json_u32(trimmed, "row").unwrap_or(1);
            let (a, b, c, d) = Selection::entire_row(row).bounds();
            json_text(&format!("{a},{b},{c},{d}"))
        }
        "sel_col" => {
            let col = extract_json_u32(trimmed, "col").unwrap_or(1);
            let (a, b, c, d) = Selection::entire_col(col).bounds();
            json_text(&format!("{a},{b},{c},{d}"))
        }
        "cycle_f4" => {
            let tok = extract_json_string(trimmed, "token").unwrap_or_default();
            json_text(&cycle_ref_abs(&tok))
        }
        "autofill_num" => {
            let data = parse_f64_csv(trimmed, "data");
            let count = extract_json_u32(trimmed, "count").unwrap_or(0) as usize;
            json_text(&format_f64_csv(&autofill_numeric(&data, count)))
        }
        "autofill_txt" => {
            let a = extract_json_string(trimmed, "a").unwrap_or_default();
            let b = extract_json_string(trimmed, "b").unwrap_or_default();
            let count = extract_json_u32(trimmed, "count").unwrap_or(0) as usize;
            json_text(&autofill_text_num(&a, &b, count).join(","))
        }
        "flash_fill" => {
            let ex_in = extract_json_string(trimmed, "ex_in").unwrap_or_default();
            let ex_out = extract_json_string(trimmed, "ex_out").unwrap_or_default();
            let target = extract_json_string(trimmed, "target").unwrap_or_default();
            json_text(flash_fill_infer_apply(&ex_in, &ex_out, &target).as_deref().unwrap_or(""))
        }
        "cmd_search" => {
            let q = extract_json_string(trimmed, "query").unwrap_or_default();
            let reg = CommandRegistry::default_ribbon();
            json_text(reg.search(&q).first().map(|c| c.id).unwrap_or(""))
        }
        "toggle_chk" => {
            let v = extract_json_u32(trimmed, "val").unwrap_or(0) != 0;
            let out = toggle_checkbox(v);
            format!("{{\"type\":\"bool\",\"value\":{out}}}")
        }
        "tbl_col_idx" => {
            let hdr_s = extract_json_string(trimmed, "headers").unwrap_or_default();
            let col = extract_json_string(trimmed, "col").unwrap_or_default();
            let headers: Vec<&str> = hdr_s.split(',').collect();
            let tbl = TableDef::new("T", 1, 10, headers);
            match tbl.column_index(&col) {
                Some(i) => json_number(i as f64),
                None => json_error("#REF!"),
            }
        }
        "filter_rows" => {
            let pred_s = extract_json_string(trimmed, "pred").unwrap_or_default();
            let arg = extract_json_string(trimmed, "arg").unwrap_or_default();
            let vals_s = extract_json_string(trimmed, "values").unwrap_or_default();
            let vals: Vec<&str> = vals_s.split(',').collect();
            let pred = match pred_s.as_str() {
                "gt" => FilterPredicate::NumGt(arg.parse::<f64>().unwrap_or(0.0)),
                "ge" => FilterPredicate::NumGe(arg.parse::<f64>().unwrap_or(0.0)),
                "lt" => FilterPredicate::NumLt(arg.parse::<f64>().unwrap_or(0.0)),
                "le" => FilterPredicate::NumLe(arg.parse::<f64>().unwrap_or(0.0)),
                "contains" => FilterPredicate::TextContains(arg),
                "in" => FilterPredicate::InList(arg.split('|').map(str::to_owned).collect()),
                _ => FilterPredicate::TextEquals(arg),
            };
            let s = filter_rows(&vals, &pred)
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",");
            json_text(&s)
        }
        "validate" => {
            let rule_s = extract_json_string(trimmed, "rule").unwrap_or_default();
            let val = extract_json_string(trimmed, "val").unwrap_or_default();
            let rule = match rule_s.as_str() {
                "whole" => ValidationRule::WholeNumber {
                    min: parse_f64_field(trimmed, "min", 0.0) as i64,
                    max: parse_f64_field(trimmed, "max", 0.0) as i64,
                },
                "decimal" => ValidationRule::Decimal {
                    min: parse_f64_field(trimmed, "min", 0.0),
                    max: parse_f64_field(trimmed, "max", 0.0),
                },
                "list" => ValidationRule::List(
                    extract_json_string(trimmed, "items")
                        .unwrap_or_default()
                        .split('|')
                        .map(str::to_owned)
                        .collect(),
                ),
                _ => ValidationRule::TextLength {
                    min: parse_f64_field(trimmed, "min", 0.0) as usize,
                    max: parse_f64_field(trimmed, "max", 0.0) as usize,
                },
            };
            let ok = validate_cell(&rule, &val);
            format!("{{\"type\":\"bool\",\"value\":{ok}}}")
        }
        "cond_fmt" => {
            let val = extract_json_string(trimmed, "val").unwrap_or_default();
            let scenario = extract_json_string(trimmed, "scenario").unwrap_or_default();
            let rules = match scenario.as_str() {
                "stop_at_p1" => vec![
                    CondRule { priority: 2, stop_if_true: false, dxf_id: 20, pred: CondPredicate::GreaterThan(20.0) },
                    CondRule { priority: 1, stop_if_true: true, dxf_id: 10, pred: CondPredicate::GreaterThan(50.0) },
                ],
                "fallthrough" => vec![
                    CondRule { priority: 1, stop_if_true: false, dxf_id: 10, pred: CondPredicate::GreaterThan(50.0) },
                    CondRule { priority: 2, stop_if_true: false, dxf_id: 20, pred: CondPredicate::GreaterThan(20.0) },
                ],
                _ => vec![
                    CondRule { priority: 5, stop_if_true: false, dxf_id: 50, pred: CondPredicate::GreaterThan(10.0) },
                    CondRule { priority: 1, stop_if_true: false, dxf_id: 99, pred: CondPredicate::GreaterThan(50.0) },
                ],
            };
            let s = eval_cond_rules(&rules, &val)
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            json_text(&s)
        }
        "pivot" => {
            let agg_s = extract_json_string(trimmed, "agg").unwrap_or_default();
            let raw = extract_json_string(trimmed, "rows").unwrap_or_default();
            let mut rows = Vec::new();
            for pair in raw.split(',').filter(|s| !s.is_empty()) {
                if let Some((k, v)) = pair.split_once(':') {
                    if let Ok(n) = v.parse::<f64>() {
                        rows.push((k, n));
                    }
                }
            }
            let agg = match agg_s.as_str() {
                "count" => PivotAgg::Count,
                "avg" => PivotAgg::Average,
                "min" => PivotAgg::Min,
                "max" => PivotAgg::Max,
                _ => PivotAgg::Sum,
            };
            let s = pivot_aggregate(&rows, agg)
                .into_iter()
                .map(|(k, v)| {
                    if v.fract() == 0.0 && v.abs() < 1e15 {
                        format!("{k}={}", v as i64)
                    } else {
                        format!("{k}={v}")
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            json_text(&s)
        }
        "slicer" => {
            let sel = extract_json_string(trimmed, "selected").unwrap_or_default();
            let val = extract_json_string(trimmed, "val").unwrap_or_default();
            let mut slc = Slicer::new();
            for item in sel.split('|').filter(|s| !s.is_empty()) {
                slc.select(item);
            }
            let ok = slc.matches(&val);
            format!("{{\"type\":\"bool\",\"value\":{ok}}}")
        }
        "sparkline" => {
            let data = parse_f64_csv(trimmed, "data");
            json_text(&format_f64_csv(&sparkline_normalize(&data)))
        }
        "chart_axis" => {
            let data = parse_f64_csv(trimmed, "data");
            match chart_axis_bounds(&data) {
                Some((a, b)) => json_text(&format_f64_csv(&[a, b])),
                None => json_text(""),
            }
        }
        "bridge_rpc" => {
            let mode_s = extract_json_string(trimmed, "mode").unwrap_or_default();
            let method = extract_json_string(trimmed, "method").unwrap_or_default();
            let cell_ref = extract_json_string(trimmed, "ref").unwrap_or_default();
            let value = extract_json_string(trimmed, "value").unwrap_or_default();
            let mut session = BridgeSession::new();
            if mode_s == "rw" {
                session.set_mode(PermissionMode::ReadWrite);
            }
            match method.as_str() {
                "initialize" => json_text(MCP_PROTOCOL_VERSION),
                "get_mode" => json_text(session.mode().as_str()),
                "get_cell" => json_text(session.get_cell(&cell_ref)),
                "set_cell" => match session.set_cell(&cell_ref, &value) {
                    Ok(()) => json_text("OK"),
                    Err(e) => json_error(e.as_str()),
                },
                "clear_cell" => match session.clear_cell(&cell_ref) {
                    Ok(()) => json_text("OK"),
                    Err(e) => json_error(e.as_str()),
                },
                "undo" => match session.undo() {
                    Ok(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
                    Err(e) => json_error(e.as_str()),
                },
                "redo" => match session.redo() {
                    Ok(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
                    Err(e) => json_error(e.as_str()),
                },
                _ => json_error("METHOD_NOT_FOUND"),
            }
        }
        "bridge_tools_count" => json_number(BridgeSession::new().tools_list().len() as f64),
        "bridge_tx_demo" => {
            let mut session = BridgeSession::new();
            session.set_mode(PermissionMode::ReadWrite);
            let _ = session.set_cell("A1", "10");
            let s1 = session.get_cell("A1").to_owned();
            let _ = session.set_cell("A1", "20");
            let s2 = session.get_cell("A1").to_owned();
            let _ = session.undo();
            let s3 = session.get_cell("A1").to_owned();
            let _ = session.redo();
            let s4 = session.get_cell("A1").to_owned();
            json_text(&format!("{s1}|{s2}|{s3}|{s4}"))
        }
        "xray_formula" => {
            let mut session = BridgeSession::new();
            session.set_mode(PermissionMode::ReadWrite);
            let cells_csv = extract_json_string(trimmed, "cells").unwrap_or_default();
            for pair in cells_csv.split(';').filter(|s| !s.trim().is_empty()) {
                if let Some((k, v)) = pair.split_once('=') {
                    let _ = session.set_cell(k.trim(), v.trim());
                }
            }
            let formula = extract_json_string(trimmed, "formula").unwrap_or_default();
            session.xray_formula(&formula).to_json()
        }
        "recalc_heatmap" => {
            let mut session = BridgeSession::new();
            session.set_mode(PermissionMode::ReadWrite);
            let cells_csv = extract_json_string(trimmed, "cells").unwrap_or_default();
            for pair in cells_csv.split(';').filter(|s| !s.trim().is_empty()) {
                if let Some((k, v)) = pair.split_once('=') {
                    let _ = session.set_cell(k.trim(), v.trim());
                }
            }
            let top_n = extract_json_u32(trimmed, "top_n").unwrap_or(10) as usize;
            calc_graph::heatmap_to_json(&session.recalc_heatmap(top_n))
        }
        "command_list" => agent_bridge::catalog_to_json(),
        "command_exec" => {
            let mut session = BridgeSession::new();
            session.set_mode(PermissionMode::ReadWrite);
            let cmd = extract_json_string(trimmed, "command").unwrap_or_default();
            let arg = extract_json_string(trimmed, "arg").unwrap_or_default();
            agent_bridge::dispatch_command(&mut session, &cmd, &arg).to_json()
        }
        other => json_error(&format!("UNKNOWN_OP:{other}")),
    };
    println!("{out}");
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn json_text(s: &str) -> String {
    format!("{{\"type\":\"text\",\"value\":\"{}\"}}", json_escape(s))
}

fn json_error(s: &str) -> String {
    format!("{{\"type\":\"error\",\"value\":\"{}\"}}", json_escape(s))
}

fn json_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{{\"type\":\"number\",\"value\":{:.1}}}", n)
    } else {
        format!("{{\"type\":\"number\",\"value\":{n}}}")
    }
}

fn find_key_value_start(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    while let Some(pos) = json[search_from..].find(&needle) {
        let abs = search_from + pos + needle.len();
        let rest = &json[abs..];
        let trimmed = rest.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let offset = abs + (rest.len() - trimmed.len()) + 1 + (after_colon.len() - after_colon.trim_start().len());
            return Some(offset);
        }
        search_from = abs;
    }
    None
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let start = find_key_value_start(json, key)?;
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 1;
            let esc = *bytes.get(i)?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = std::str::from_utf8(bytes.get(i + 1..i + 5)?).ok()?;
                    let code = u16::from_str_radix(hex, 16).ok()?;
                    i += 4;
                    if (0xD800..=0xDBFF).contains(&code)
                        && bytes.get(i + 1) == Some(&b'\\')
                        && bytes.get(i + 2) == Some(&b'u')
                    {
                        let lo_hex = std::str::from_utf8(bytes.get(i + 3..i + 7)?).ok()?;
                        let lo = u16::from_str_radix(lo_hex, 16).ok()?;
                        let cp = 0x10000
                            + (((u32::from(code) - 0xD800) << 10) | (u32::from(lo) - 0xDC00));
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                        i += 6;
                    } else if let Some(ch) = char::from_u32(u32::from(code)) {
                        out.push(ch);
                    }
                }
                _ => out.push(esc as char),
            }
            i += 1;
        } else if b == b'"' {
            return Some(out);
        } else {
            let ch = json[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let start = find_key_value_start(json, key)?;
    let rest = &json[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u32>().ok()
}

fn parse_f64_field(json: &str, key: &str, default: f64) -> f64 {
    extract_json_string(json, key)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(default)
}

fn parse_f64_csv(json: &str, key: &str) -> Vec<f64> {
    extract_json_string(json, key)
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .filter_map(|s| s.trim().parse::<f64>().ok())
        .collect()
}

fn format_f64_csv(vals: &[f64]) -> String {
    vals.iter()
        .map(|v| {
            if v.fract() == 0.0 && v.abs() < 1e15 {
                format!("{}", *v as i64)
            } else {
                format!("{v}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn cell_value_to_json(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => json_number(*n),
        CellValue::Text(s) => json_text(s),
        CellValue::Bool(b) => format!("{{\"type\":\"bool\",\"value\":{b}}}"),
        CellValue::Error(e) => json_error(e.as_str()),
        CellValue::Empty => json_text(""),
        CellValue::Array { rows, cols, values } => {
            let mut row_jsons = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut cell_jsons = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    let elem = values.get(r * cols + c).unwrap_or(&CellValue::Empty);
                    cell_jsons.push(cell_value_scalar_json(elem));
                }
                row_jsons.push(format!("[{}]", cell_jsons.join(",")));
            }
            format!("{{\"type\":\"array\",\"value\":[{}]}}", row_jsons.join(","))
        }
        CellValue::Image(_) => json_error("#VALUE!"),
    }
}

fn cell_value_scalar_json(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => {
            if n.is_finite() {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            } else {
                "null".to_owned()
            }
        }
        CellValue::Text(s) => {
            let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        }
        CellValue::Bool(b) => format!("{b}"),
        CellValue::Error(e) => format!("\"{}\"", e.as_str()),
        CellValue::Empty => "null".to_owned(),
        CellValue::Array { rows, cols, values } => {
            let mut row_jsons = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut cell_jsons = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    cell_jsons.push(cell_value_scalar_json(values.get(r * cols + c).unwrap_or(&CellValue::Empty)));
                }
                row_jsons.push(format!("[{}]", cell_jsons.join(",")));
            }
            format!("[{}]", row_jsons.join(","))
        }
        CellValue::Image(_) => "null".to_owned(),
    }
}

fn decode_hex(hex: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if let Ok(s) = std::str::from_utf8(&bytes[i..i + 2]) {
            if let Ok(v) = u8::from_str_radix(s, 16) {
                out.push(v);
            }
        }
        i += 2;
    }
    out
}
