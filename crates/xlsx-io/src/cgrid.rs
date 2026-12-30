#![forbid(unsafe_code)]

//! Git-diffable `.cgrid` v1 text format: canonical, deterministic, line-oriented
//! representation of a `WorkbookPackage` with lossless round-trip and clean `git diff`.

use std::collections::BTreeMap;

use engine_core::{parse_a1_ref, parse_error_code, CellCoord, CellValue, DateSystem, NamedRange};

use crate::ooxml::{CellEntry, PackageKind, SavedSqlQuery, SheetComment, SheetModel, WorkbookPackage};

pub const CGRID_HEADER: &str = "# ClearGrid .cgrid v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CgridError {
    BadHeader,
    InvalidLine { line: usize, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CgridDiffLine {
    Added(String),
    Removed(String),
}

/// Exports a `WorkbookPackage` to canonical, deterministic `.cgrid` text (LF endings).
/// Cells are stored in sorted `BTreeMap<CellCoord, CellEntry>` order so unchanged cells produce zero diff noise.
pub fn export_cgrid(pkg: &WorkbookPackage) -> String {
    let mut out = String::new();
    out.push_str(CGRID_HEADER);
    out.push('\n');
    let kind_s = match pkg.kind {
        PackageKind::Xlsx => "xlsx",
        PackageKind::Xltx => "xltx",
    };
    let ds_s = match pkg.date_system {
        DateSystem::Date1900 => "1900",
        DateSystem::Date1904 => "1904",
    };
    out.push_str(&format!("kind={kind_s}\n"));
    out.push_str(&format!("date_system={ds_s}\n"));

    let mut names = pkg.defined_names.clone();
    names.sort_by(|a, b| a.scope_sheet.cmp(&b.scope_sheet).then_with(|| a.name.cmp(&b.name)));
    for nr in names {
        let scope = match nr.scope_sheet {
            Some(s) => s.to_string(),
            None => "workbook".to_owned(),
        };
        out.push_str(&format!(
            "name {scope} {} {}\n",
            escape_str(&nr.name),
            escape_str(&nr.refers_to)
        ));
    }

    let mut queries = pkg.sql_queries.clone();
    queries.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.target_sheet.cmp(&b.target_sheet))
    });
    for q in queries {
        out.push_str(&format!(
            "query\t{}\t{}\t{}\n",
            escape_str(&q.name),
            escape_str(&q.target_sheet),
            escape_str(&q.query)
        ));
    }

    for sh in &pkg.sheets {
        out.push_str(&format!("[sheet:{}]\n", escape_str(&sh.name)));
        if sh.visibility != "visible" {
            out.push_str(&format!("visibility={}\n", escape_str(&sh.visibility)));
        }
        for m in &sh.merges {
            out.push_str(&format!("merge {}\n", escape_str(m)));
        }
        for r in &sh.hidden_rows {
            out.push_str(&format!("hide_row {r}\n"));
        }
        for c in &sh.hidden_cols {
            out.push_str(&format!("hide_col {c}\n"));
        }
        for c in &sh.comments {
            out.push_str(&format!(
                "comment\t{}\t{}\t{}\n",
                escape_str(&c.cell),
                escape_str(&c.author),
                escape_str(&c.text)
            ));
        }
        for (coord, cell) in &sh.cells {
            let r = coord.format_a1();
            if let Some(formula) = &cell.formula {
                out.push_str(&format!("{r} f {}\n", escape_str(formula)));
                if !cell.value.is_empty() {
                    let (t, v) = encode_value(&cell.value);
                    out.push_str(&format!("{r} v {t} {v}\n"));
                }
            } else if !cell.value.is_empty() {
                let (t, v) = encode_value(&cell.value);
                out.push_str(&format!("{r} {t} {v}\n"));
            }
        }
    }
    out
}

/// Imports a `.cgrid` v1 document back into a `WorkbookPackage`.
pub fn import_cgrid(text: &str) -> Result<WorkbookPackage, CgridError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().enumerate();
    let Some((_, first)) = lines.next() else {
        return Err(CgridError::BadHeader);
    };
    if first.trim() != CGRID_HEADER {
        return Err(CgridError::BadHeader);
    }

    let mut kind = PackageKind::Xlsx;
    let mut date_system = DateSystem::Date1900;
    let mut defined_names: Vec<NamedRange> = Vec::new();
    let mut sql_queries: Vec<SavedSqlQuery> = Vec::new();
    let mut sheets: Vec<SheetModel> = Vec::new();
    let mut cur_sheet: Option<SheetModel> = None;

    for (idx, raw) in lines {
        let line_no = idx + 1;
        let raw_no_eol = raw.trim_end_matches(['\r', '\n']);
        if let Some(rest) = raw_no_eol.strip_prefix("query\t") {
            let mut parts = rest.splitn(3, '\t');
            let (Some(name_s), Some(target_s), Some(sql_s)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err(CgridError::InvalidLine {
                    line: line_no,
                    message: "invalid query record".to_owned(),
                });
            };
            sql_queries.push(SavedSqlQuery {
                name: unescape_str(name_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
                target_sheet: unescape_str(target_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
                query: unescape_str(sql_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
            });
            continue;
        }
        if let Some(rest) = raw_no_eol.strip_prefix("comment\t") {
            let Some(sheet) = cur_sheet.as_mut() else {
                return Err(CgridError::InvalidLine {
                    line: line_no,
                    message: "comment record outside [sheet:...]".to_owned(),
                });
            };
            let mut parts = rest.splitn(3, '\t');
            let (Some(cell_s), Some(author_s), Some(text_s)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err(CgridError::InvalidLine {
                    line: line_no,
                    message: "invalid comment record".to_owned(),
                });
            };
            sheet.comments.push(SheetComment {
                cell: unescape_str(cell_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
                author: unescape_str(author_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
                text: unescape_str(text_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
            });
            continue;
        }
        let line_trim_start = raw_no_eol.trim_start();
        if line_trim_start.is_empty() || line_trim_start.starts_with('#') {
            continue;
        }
        let line = raw_no_eol.trim();
        if let Some(k) = line.strip_prefix("kind=") {
            kind = match k.trim() {
                "xlsx" => PackageKind::Xlsx,
                "xltx" => PackageKind::Xltx,
                other => {
                    return Err(CgridError::InvalidLine {
                        line: line_no,
                        message: format!("unknown kind: {other}"),
                    });
                }
            };
            continue;
        }
        if let Some(ds) = line.strip_prefix("date_system=") {
            date_system = match ds.trim() {
                "1900" => DateSystem::Date1900,
                "1904" => DateSystem::Date1904,
                other => {
                    return Err(CgridError::InvalidLine {
                        line: line_no,
                        message: format!("unknown date_system: {other}"),
                    });
                }
            };
            continue;
        }
        if let Some(rest) = line.strip_prefix("name ") {
            let mut parts = rest.splitn(3, ' ');
            let (Some(scope_s), Some(name_s), Some(ref_s)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err(CgridError::InvalidLine {
                    line: line_no,
                    message: "invalid name record".to_owned(),
                });
            };
            let scope_sheet = if scope_s == "workbook" {
                None
            } else {
                Some(scope_s.parse::<usize>().map_err(|_| CgridError::InvalidLine {
                    line: line_no,
                    message: format!("invalid name scope: {scope_s}"),
                })?)
            };
            defined_names.push(NamedRange {
                name: unescape_str(name_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
                scope_sheet,
                refers_to: unescape_str(ref_s).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?,
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("[sheet:").and_then(|s| s.strip_suffix(']')) {
            if let Some(s) = cur_sheet.take() {
                sheets.push(s);
            }
            let name = unescape_str(rest).map_err(|m| CgridError::InvalidLine {
                line: line_no,
                message: m,
            })?;
            cur_sheet = Some(SheetModel::new(name));
            continue;
        }

        let Some(sheet) = cur_sheet.as_mut() else {
            return Err(CgridError::InvalidLine {
                line: line_no,
                message: "record outside [sheet:...]".to_owned(),
            });
        };

        if let Some(v) = line.strip_prefix("visibility=") {
            sheet.visibility = unescape_str(v).map_err(|m| CgridError::InvalidLine {
                line: line_no,
                message: m,
            })?;
            continue;
        }
        if let Some(m) = line.strip_prefix("merge ") {
            sheet.merges.push(unescape_str(m).map_err(|e| CgridError::InvalidLine {
                line: line_no,
                message: e,
            })?);
            continue;
        }
        if let Some(r) = line.strip_prefix("hide_row ") {
            let n = r.parse::<u32>().map_err(|_| CgridError::InvalidLine {
                line: line_no,
                message: format!("invalid hide_row: {r}"),
            })?;
            sheet.hidden_rows.push(n);
            continue;
        }
        if let Some(c) = line.strip_prefix("hide_col ") {
            let n = c.parse::<u32>().map_err(|_| CgridError::InvalidLine {
                line: line_no,
                message: format!("invalid hide_col: {c}"),
            })?;
            sheet.hidden_cols.push(n);
            continue;
        }

        // Parse `<REF> <tag> <payload>` without trimming trailing spaces on text payloads.
        let Some((cell_ref, after_ref)) = line_trim_start.split_once(' ') else {
            return Err(CgridError::InvalidLine {
                line: line_no,
                message: "missing cell kind".to_owned(),
            });
        };
        let coord: CellCoord = parse_a1_ref(cell_ref)
            .map_err(|_| CgridError::InvalidLine {
                line: line_no,
                message: format!("invalid A1 ref: {cell_ref}"),
            })?
            .coord;
        let Some((tag, payload)) = after_ref.split_once(' ') else {
            return Err(CgridError::InvalidLine {
                line: line_no,
                message: "missing cell payload".to_owned(),
            });
        };
        match tag {
            "f" => {
                let formula = unescape_str(payload).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?;
                let entry = sheet.cells.entry(coord).or_insert_with(|| CellEntry {
                    value: CellValue::Empty,
                    formula: None,
                });
                entry.formula = Some(formula);
            }
            "v" => {
                let Some((vt, vp)) = payload.split_once(' ') else {
                    return Err(CgridError::InvalidLine {
                        line: line_no,
                        message: "missing cached value payload".to_owned(),
                    });
                };
                let val = decode_value(vt, vp).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?;
                let entry = sheet.cells.entry(coord).or_insert_with(|| CellEntry {
                    value: CellValue::Empty,
                    formula: None,
                });
                entry.value = val;
            }
            "n" | "b" | "s" | "e" => {
                let val = decode_value(tag, payload).map_err(|m| CgridError::InvalidLine {
                    line: line_no,
                    message: m,
                })?;
                sheet.cells.insert(
                    coord,
                    CellEntry {
                        value: val,
                        formula: None,
                    },
                );
            }
            other => {
                return Err(CgridError::InvalidLine {
                    line: line_no,
                    message: format!("unknown record tag: {other}"),
                });
            }
        }
    }
    if let Some(s) = cur_sheet.take() {
        sheets.push(s);
    }

    Ok(WorkbookPackage {
        kind,
        date_system,
        sheets,
        defined_names,
        sql_queries,
        passthrough_parts: BTreeMap::new(),
        extra_content_types: Vec::new(),
        extra_workbook_rels: Vec::new(),
        extra_workbook_xml: Vec::new(),
        extra_workbook_xmlns: Vec::new(),
        raw_styles_xml: None,
        passthrough_sheet_tags: Vec::new(),
    })
}

/// Computes a clean line-level multiset diff between two `.cgrid` snapshots in O(N + M) time.
pub fn diff_cgrid(before: &str, after: &str) -> Vec<CgridDiffLine> {
    use std::collections::HashMap;
    let b_lines: Vec<&str> = before.lines().collect();
    let a_lines: Vec<&str> = after.lines().collect();
    let mut after_counts: HashMap<&str, usize> = HashMap::with_capacity(a_lines.len());
    let mut before_counts: HashMap<&str, usize> = HashMap::with_capacity(b_lines.len());
    for &line in &a_lines {
        *after_counts.entry(line).or_insert(0) += 1;
    }
    for &line in &b_lines {
        *before_counts.entry(line).or_insert(0) += 1;
    }
    let mut out = Vec::new();
    for &line in &b_lines {
        if let Some(cnt) = after_counts.get_mut(line).filter(|c| **c > 0) {
            *cnt -= 1;
        } else {
            out.push(CgridDiffLine::Removed(line.to_owned()));
        }
    }
    for &line in &a_lines {
        if let Some(cnt) = before_counts.get_mut(line).filter(|c| **c > 0) {
            *cnt -= 1;
        } else {
            out.push(CgridDiffLine::Added(line.to_owned()));
        }
    }
    out
}

fn encode_value(v: &CellValue) -> (&'static str, String) {
    match v {
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                ("n", format!("{}", *n as i64))
            } else {
                ("n", format!("{n}"))
            }
        }
        CellValue::Bool(true) => ("b", "true".to_owned()),
        CellValue::Bool(false) => ("b", "false".to_owned()),
        CellValue::Text(s) => ("s", escape_str(s)),
        CellValue::Error(e) => ("e", e.as_str().to_owned()),
        _ => ("s", String::new()),
    }
}

fn decode_value(tag: &str, payload: &str) -> Result<CellValue, String> {
    match tag {
        "n" => payload
            .trim()
            .parse::<f64>()
            .map(CellValue::number)
            .map_err(|_| format!("invalid number: {payload}")),
        "b" => match payload.trim() {
            "true" => Ok(CellValue::Bool(true)),
            "false" => Ok(CellValue::Bool(false)),
            other => Err(format!("invalid bool: {other}")),
        },
        "s" => unescape_str(payload).map(CellValue::Text),
        "e" => parse_error_code(payload.trim())
            .map(CellValue::Error)
            .ok_or_else(|| format!("invalid error code: {payload}")),
        other => Err(format!("unknown value tag: {other}")),
    }
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_str(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => return Err(format!("invalid escape sequence: \\{other}")),
                None => return Err("trailing backslash".to_owned()),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}
