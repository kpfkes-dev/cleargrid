#![forbid(unsafe_code)]

use std::cmp::Ordering;

use engine_core::{
    col_label_to_index, normalize_number, parse_a1_ref, resolve_r1c1_ref, round_to_15_sig_digits,
    CellCoord, CellError, CellRange1, CellValue, Col1, Row1,
};
use formula_parser::{parse_formula, BinaryOp, Expr, SheetPrefix, UnaryOp};

/// Maximum number of cells allowed in any computed array result.
/// Prevents unbounded allocation / OOM from dynamic array operations.
pub const MAX_ARRAY_CELLS: usize = 250_000;

/// Computes the broadcast result shape for a set of operands.
///
/// Returns `Ok(None)` when every operand is scalar. Returns `Err(CellError::Na)`
/// for incompatible array dimensions and `Err(CellError::Num)` when the result
/// would exceed [`MAX_ARRAY_CELLS`].
pub fn broadcast_shape(values: &[&CellValue]) -> Result<Option<(usize, usize)>, CellError> {
    let mut rows = 1usize;
    let mut cols = 1usize;
    let mut any = false;
    for v in values {
        if let CellValue::Array {
            rows: r,
            cols: c,
            values: vs,
        } = v
        {
            if *r == 0 || *c == 0 || vs.len() != r.saturating_mul(*c) {
                return Err(CellError::Calc);
            }
            any = true;
            rows = rows.max(*r);
            cols = cols.max(*c);
        }
    }
    if !any {
        return Ok(None);
    }
    for v in values {
        if let CellValue::Array {
            rows: r, cols: c, ..
        } = v
        {
            if (*r != 1 && *r != rows) || (*c != 1 && *c != cols) {
                return Err(CellError::Na);
            }
        }
    }
    if rows.checked_mul(cols).map_or(true, |n| n > MAX_ARRAY_CELLS) {
        return Err(CellError::Num);
    }
    Ok(Some((rows, cols)))
}

/// Returns the scalar element at `(r, c)` after broadcasting `v` to the target shape.
pub fn broadcast_get(v: &CellValue, r: usize, c: usize) -> CellValue {
    match v {
        CellValue::Array {
            rows, cols, values,
        } => {
            let rr = if *rows == 1 { 0 } else { r };
            let cc = if *cols == 1 { 0 } else { c };
            values
                .get(rr.saturating_mul(*cols).saturating_add(cc))
                .cloned()
                .unwrap_or(CellValue::Error(CellError::Num))
        }
        other => other.clone(),
    }
}

/// Callback trait for resolving worksheet functions (implemented by `functions-core`).
pub trait FunctionHandler {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue>;

    /// Like [`FunctionHandler::call`], passing whether the active workbook uses
    /// the 1904 date system (`date1904="1"`).
    fn call_with_date_system(
        &self,
        name: &str,
        args: &[CellValue],
        _date_1904: bool,
    ) -> Option<CellValue> {
        self.call(name, args)
    }

    /// Optional hook allowing handlers to evaluate special-form / higher-order
    /// formulas (`LET`, `LAMBDA`, `MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`,
    /// `MAKEARRAY`, `GROUPBY`, `PIVOTBY`) against a live sheet-aware evaluator.
    fn eval_special_formula(
        &self,
        _formula: &str,
        _eval_sub: &dyn Fn(&str) -> CellValue,
    ) -> Option<CellValue> {
        None
    }
}

/// Evaluation context passed into `eval_expr`.
pub trait EvalContext {
    fn active_sheet(&self) -> usize;
    fn find_sheet(&self, name: &str) -> Option<usize>;
    fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue;
    fn current_cell(&self) -> Option<CellCoord> {
        None
    }
    fn get_cell_formula(&self, _sheet: usize, _coord: CellCoord) -> Option<String> {
        None
    }
    fn resolve_name(&self, _name: &str, _sheet: usize) -> Option<CellValue> {
        None
    }
    fn call_function(&self, _name: &str, _args: &[CellValue]) -> Option<CellValue> {
        None
    }
    /// Resolves a structured table reference (`Table[Column]`, `[@Column]`, etc.)
    /// to `(sheet_idx, range)`.
    fn resolve_structured_ref(
        &self,
        _table: Option<&str>,
        _specifier: &str,
    ) -> Option<(usize, CellRange1)> {
        None
    }
    /// Returns `true` if 1-based `row1` on `sheet` is hidden (manual OR AutoFilter).
    /// Used by `SUBTOTAL(101..111)` and `AGGREGATE` options `1, 3, 5, 7`.
    fn is_row_hidden(&self, _sheet: usize, _row1: u32) -> bool {
        false
    }
    /// Returns `true` if 1-based `row1` on `sheet` is hidden specifically by an AutoFilter.
    /// Used by `SUBTOTAL(1..11)`.
    fn is_row_filter_hidden(&self, _sheet: usize, _row1: u32) -> bool {
        false
    }
    /// Resolves an inclusive 3D sheet span `start:end` to sheet indices in workbook order.
    fn sheet_span(&self, start: &str, end: &str) -> Result<Vec<usize>, CellError> {
        if parse_a1_ref(start).is_ok() || parse_a1_ref(end).is_ok() {
            return Err(CellError::Value);
        }
        let Some(s_idx) = self.find_sheet(start) else {
            return Err(CellError::Ref);
        };
        let Some(e_idx) = self.find_sheet(end) else {
            return Err(CellError::Ref);
        };
        let (lo, hi) = if s_idx <= e_idx {
            (s_idx, e_idx)
        } else {
            (e_idx, s_idx)
        };
        Ok((lo..=hi).collect())
    }
    /// Whether the currently evaluated formula originated from an `.xlsx` file.
    /// In that context unprefixed post-2007 ("future") functions resolve to `#NAME?`
    /// unless they carry the `_xlfn.` / `_xlws.` prefix, matching Excel's behavior.
    fn is_xlsx_formula(&self) -> bool {
        false
    }
    /// Whether the active workbook uses the 1904 date system (`date1904="1"`).
    fn is_date_1904(&self) -> bool {
        false
    }
    /// Returns all non-empty cells within `range` on `sheet` (used for sparse/whole-column ranges).
    fn populated_cells_in_range(
        &self,
        _sheet: usize,
        _range: CellRange1,
    ) -> Option<Vec<(CellCoord, CellValue)>> {
        None
    }
    /// Returns the spilled output range anchored at `(sheet, coord)` when present.
    fn get_spill_range(&self, _sheet: usize, _coord: CellCoord) -> Option<CellRange1> {
        None
    }
}

/// Strips any leading repeated `_xlfn.` / `_xlws.` prefixes (ASCII case-insensitive).
/// Returns the base name and whether at least one prefix was present.
pub fn strip_xlfn_prefixes(name: &str) -> (&str, bool) {
    let mut s = name;
    let mut stripped = false;
    loop {
        if s.len() >= 6 && s[..6].eq_ignore_ascii_case("_xlfn.") {
            s = &s[6..];
            stripped = true;
        } else if s.len() >= 6 && s[..6].eq_ignore_ascii_case("_xlws.") {
            s = &s[6..];
            stripped = true;
        } else {
            break;
        }
    }
    (s, stripped)
}

/// Worksheet functions introduced after the OOXML Excel 2007 baseline that must
/// be stored with an `_xlfn.` (or `_xlws.`) prefix in `.xlsx` formulas.
pub fn is_future_function(upper_name: &str) -> bool {
    matches!(
        upper_name,
        "AGGREGATE"
            | "BETA.DIST"
            | "BETA.INV"
            | "BINOM.DIST"
            | "BINOM.INV"
            | "BYCOL"
            | "BYROW"
            | "CHISQ.DIST"
            | "CHISQ.DIST.RT"
            | "CHISQ.INV"
            | "CHISQ.INV.RT"
            | "CHISQ.TEST"
            | "CONCAT"
            | "CONFIDENCE.NORM"
            | "CONFIDENCE.T"
            | "COVARIANCE.P"
            | "COVARIANCE.S"
            | "DAYS"
            | "EXPON.DIST"
            | "F.DIST"
            | "F.DIST.RT"
            | "F.INV"
            | "F.INV.RT"
            | "F.TEST"
            | "FILTER"
            | "FLOOR.PRECISE"
            | "CEILING.PRECISE"
            | "FORECAST.ETS"
            | "GAMMA.DIST"
            | "GAMMA.INV"
            | "GAUSS"
            | "GROUPBY"
            | "HYPGEOM.DIST"
            | "IFNA"
            | "IFS"
            | "ISOWEEKNUM"
            | "LAMBDA"
            | "LET"
            | "LOGNORM.DIST"
            | "LOGNORM.INV"
            | "MAKEARRAY"
            | "MAP"
            | "MAXIFS"
            | "MINIFS"
            | "MODE.MULT"
            | "MODE.SNGL"
            | "NEGBINOM.DIST"
            | "NETWORKDAYS.INTL"
            | "NORM.DIST"
            | "NORM.INV"
            | "NORM.S.DIST"
            | "NORM.S.INV"
            | "PERCENTILE.EXC"
            | "PERCENTILE.INC"
            | "PERCENTRANK.EXC"
            | "PERCENTRANK.INC"
            | "PERMUTATIONA"
            | "PHI"
            | "PIVOTBY"
            | "POISSON.DIST"
            | "QUARTILE.EXC"
            | "QUARTILE.INC"
            | "RANDARRAY"
            | "RANK.AVG"
            | "RANK.EQ"
            | "REDUCE"
            | "SCAN"
            | "SEQUENCE"
            | "SORT"
            | "SORTBY"
            | "STDEV.P"
            | "STDEV.S"
            | "SWITCH"
            | "T.DIST"
            | "T.DIST.2T"
            | "T.DIST.RT"
            | "T.INV"
            | "T.INV.2T"
            | "T.TEST"
            | "TAKE"
            | "DROP"
            | "TEXTBEFORE"
            | "TEXTAFTER"
            | "TEXTJOIN"
            | "TEXTSPLIT"
            | "TOCOL"
            | "TOROW"
            | "UNICHAR"
            | "UNICODE"
            | "UNIQUE"
            | "VAR.P"
            | "VAR.S"
            | "VSTACK"
            | "HSTACK"
            | "WEIBULL.DIST"
            | "WORKDAY.INTL"
            | "XLOOKUP"
            | "XMATCH"
            | "XOR"
            | "Z.TEST"
    )
}

struct StandaloneCtx;

impl EvalContext for StandaloneCtx {
    fn active_sheet(&self) -> usize {
        0
    }
    fn find_sheet(&self, _name: &str) -> Option<usize> {
        None
    }
    fn get_cell(&self, _sheet: usize, _coord: CellCoord) -> CellValue {
        CellValue::Empty
    }
}

/// Parses and evaluates a standalone constant/expression formula without a workbook.
pub fn eval_standalone_formula(formula: &str) -> CellValue {
    match parse_formula(formula) {
        Ok(expr) => eval_expr(&expr, &StandaloneCtx),
        Err(_) => CellValue::Error(CellError::Value),
    }
}

/// Evaluates a parsed AST expression with strict spreadsheet error precedence and coercion.
pub fn eval_expr(expr: &Expr, ctx: &dyn EvalContext) -> CellValue {
    match expr {
        Expr::Number(n) => CellValue::number(*n),
        Expr::Text(s) => CellValue::Text(s.clone()),
        Expr::Bool(b) => CellValue::Bool(*b),
        Expr::Error(e) => CellValue::Error(*e),
        Expr::Missing => CellValue::Empty,
        Expr::CellRef { sheet, cell } => match sheet {
            Some(SheetPrefix::Range3D { start, end }) => match ctx.sheet_span(start, end) {
                Ok(sheets) => {
                    let mut values = Vec::with_capacity(sheets.len());
                    for sh in sheets {
                        values.push(ctx.get_cell(sh, cell.coord));
                    }
                    if values.is_empty() {
                        CellValue::Error(CellError::Value)
                    } else {
                        CellValue::array(1, values.len(), values)
                            .unwrap_or(CellValue::Error(CellError::Value))
                    }
                }
                Err(e) => CellValue::Error(e),
            },
            other => {
                let target_sheet = match other {
                    None => ctx.active_sheet(),
                    Some(SheetPrefix::Single(name)) => match ctx.find_sheet(name) {
                        Some(idx) => idx,
                        None => return CellValue::Error(CellError::Ref),
                    },
                    Some(SheetPrefix::Range3D { .. }) => unreachable!(),
                };
                ctx.get_cell(target_sheet, cell.coord)
            }
        },
        Expr::Name { sheet, name } => {
            let target_sheet = match sheet {
                None => ctx.active_sheet(),
                Some(SheetPrefix::Single(s)) => match ctx.find_sheet(s) {
                    Some(idx) => idx,
                    None => return CellValue::Error(CellError::Ref),
                },
                Some(SheetPrefix::Range3D { .. }) => {
                    return CellValue::Error(CellError::Ref);
                }
            };
            ctx.resolve_name(name, target_sheet)
                .unwrap_or(CellValue::Error(CellError::Name))
        }
        Expr::StructuredRef { table, specifier } => {
            match ctx.resolve_structured_ref(table.as_deref(), specifier) {
                Some((sh, range)) => eval_range_values(sh, range, ctx),
                None => CellValue::Error(CellError::Ref),
            }
        }
        Expr::Array(rows) => {
            let r_count = rows.len();
            let c_count = rows.first().map_or(0, Vec::len);
            if r_count == 0
                || c_count == 0
                || r_count
                    .checked_mul(c_count)
                    .map_or(true, |n| n > MAX_ARRAY_CELLS)
            {
                return CellValue::Error(CellError::Num);
            }
            let mut flat = Vec::with_capacity(r_count * c_count);
            for row in rows {
                if row.len() != c_count {
                    return CellValue::Error(CellError::Value);
                }
                for item in row {
                    flat.push(eval_expr(item, ctx));
                }
            }
            CellValue::array(r_count, c_count, flat).unwrap_or(CellValue::Error(CellError::Value))
        }
        Expr::Unary { op, expr } => {
            if *op == UnaryOp::Spill {
                if let Expr::CellRef { sheet, cell } = expr.as_ref() {
                    let sh = match resolve_sheet_prefix(sheet, ctx) {
                        Ok(s) => s,
                        Err(e) => return CellValue::Error(e),
                    };
                    if let Some(range) = ctx.get_spill_range(sh, cell.coord) {
                        return eval_range_values(sh, range, ctx);
                    }
                    return ctx.get_cell(sh, cell.coord);
                }
            }
            let v = eval_expr(expr, ctx);
            if let CellValue::Error(e) = v {
                return CellValue::Error(e);
            }
            match op {
                UnaryOp::ImplicitIntersect => match v {
                    CellValue::Array { values, .. } => {
                        values.into_iter().next().unwrap_or(CellValue::Empty)
                    }
                    other => other,
                },
                UnaryOp::Spill => v,
                UnaryOp::Plus | UnaryOp::Neg | UnaryOp::Percent => apply_unary_array(*op, v),
            }
        }
        Expr::Binary { op, left, right } => {
            if *op == BinaryOp::Intersect {
                return eval_intersect_expr(left, right, ctx);
            }
            if matches!(op, BinaryOp::Range | BinaryOp::Union) {
                return CellValue::Error(CellError::Value);
            }
            let lv = eval_arg_expr(left, ctx);
            let rv = eval_arg_expr(right, ctx);
            eval_binary(*op, &lv, &rv)
        }
        Expr::FuncCall { name, args } => {
            let (base, had_prefix) = strip_xlfn_prefixes(name);
            let upper = base.to_ascii_uppercase();
            if !had_prefix && ctx.is_xlsx_formula() && is_future_function(&upper) {
                return CellValue::Error(CellError::Name);
            }
            if let Some(v) = eval_ref_context_fn(&upper, args, ctx) {
                return v;
            }
            // Excel coerces numeric text/booleans passed directly to aggregation
            // functions and rejects non-numeric text literals with #VALUE!.
            let sum_like = matches!(upper.as_str(), "SUM" | "PRODUCT");
            let mut evaluated = Vec::with_capacity(args.len());
            for a in args {
                let mut v = if matches!(
                    a,
                    Expr::Binary {
                        op: BinaryOp::Union,
                        ..
                    }
                ) {
                    eval_union_arg(a, ctx)
                } else {
                    eval_arg_expr(a, ctx)
                };
                if sum_like {
                    if let Expr::Text(s) = a {
                        match s.trim().parse::<f64>() {
                            Ok(n) if n.is_finite() => v = CellValue::Number(n),
                            _ => return CellValue::Error(CellError::Value),
                        }
                    }
                }
                evaluated.push(v);
            }
            ctx.call_function(&upper, &evaluated)
                .unwrap_or(CellValue::Error(CellError::Name))
        }
    }
}

pub fn eval_arg_expr(expr: &Expr, ctx: &dyn EvalContext) -> CellValue {
    if let Expr::Binary {
        op: BinaryOp::Intersect,
        left,
        right,
    } = expr
    {
        return eval_intersect_expr(left, right, ctx);
    }
    if let Expr::Binary {
        op: BinaryOp::Range,
        left,
        right,
    } = expr
    {
        if let Some(res) = resolve_range_endpoints(left, right, ctx) {
            return match res {
                Ok((sh, range)) => eval_range_values(sh, range, ctx),
                Err(e) => CellValue::Error(e),
            };
        }
    }
    eval_expr(expr, ctx)
}

/// Parses an optional `$`-prefixed Excel column reference (`A`, `$A`, `XFD`, ...).
pub fn parse_whole_col_ref(raw: &str) -> Option<Col1> {
    let label = raw.strip_prefix('$').unwrap_or(raw);
    let idx = col_label_to_index(label).ok()?;
    Col1::new(idx).ok()
}

fn resolve_range_endpoints(
    left: &Expr,
    right: &Expr,
    ctx: &dyn EvalContext,
) -> Option<Result<(usize, CellRange1), CellError>> {
    match (left, right) {
        (
            Expr::CellRef {
                sheet: l_sheet,
                cell: l_cell,
            },
            Expr::CellRef {
                sheet: r_sheet,
                cell: r_cell,
            },
        ) => {
            let sh = match resolve_sheet_prefix(l_sheet, ctx) {
                Ok(s) => s,
                Err(e) => return Some(Err(e)),
            };
            if let Some(rs) = r_sheet {
                if let Err(e) = resolve_sheet_prefix(&Some(rs.clone()), ctx) {
                    return Some(Err(e));
                }
            }
            Some(Ok((
                sh,
                CellRange1::new(
                    l_cell.coord.row,
                    l_cell.coord.col,
                    r_cell.coord.row,
                    r_cell.coord.col,
                ),
            )))
        }
        (
            Expr::Name {
                sheet: l_sheet,
                name: l_name,
            },
            Expr::Name {
                sheet: r_sheet,
                name: r_name,
            },
        ) => {
            let l_col = parse_whole_col_ref(l_name)?;
            let r_col = parse_whole_col_ref(r_name)?;
            let sh = match resolve_sheet_prefix(l_sheet, ctx) {
                Ok(s) => s,
                Err(e) => return Some(Err(e)),
            };
            if let Some(rs) = r_sheet {
                if let Err(e) = resolve_sheet_prefix(&Some(rs.clone()), ctx) {
                    return Some(Err(e));
                }
            }
            Some(Ok((sh, CellRange1::new(Row1::MIN, l_col, Row1::MAX, r_col))))
        }
        _ => None,
    }
}

fn eval_range_values(sh: usize, range: CellRange1, ctx: &dyn EvalContext) -> CellValue {
    let norm = range.normalized();
    let rows = norm.row_count() as usize;
    let cols = norm.col_count() as usize;
    if rows.checked_mul(cols).map_or(true, |n| n > MAX_ARRAY_CELLS) {
        if let Some(cells) = ctx.populated_cells_in_range(sh, norm) {
            if cells.is_empty() {
                return CellValue::Empty;
            }
            if cells.len() > MAX_ARRAY_CELLS {
                return CellValue::Error(CellError::Num);
            }
            let values: Vec<CellValue> = cells.into_iter().map(|(_, v)| v).collect();
            return CellValue::array(1, values.len(), values)
                .unwrap_or(CellValue::Error(CellError::Value));
        }
        return CellValue::Error(CellError::Num);
    }
    let mut values = Vec::with_capacity(rows * cols);
    for r in norm.start_row.get()..=norm.end_row.get() {
        for c in norm.start_col.get()..=norm.end_col.get() {
            let Ok(coord) = CellCoord::new(r, c) else {
                return CellValue::Error(CellError::Ref);
            };
            values.push(ctx.get_cell(sh, coord));
        }
    }
    CellValue::array(rows, cols, values).unwrap_or(CellValue::Error(CellError::Value))
}

fn resolve_sheet_prefix(sheet: &Option<SheetPrefix>, ctx: &dyn EvalContext) -> Result<usize, CellError> {
    match sheet {
        None => Ok(ctx.active_sheet()),
        Some(SheetPrefix::Single(name)) => ctx.find_sheet(name).ok_or(CellError::Ref),
        Some(SheetPrefix::Range3D { start, end }) => {
            let span = ctx.sheet_span(start, end)?;
            span.first().copied().ok_or(CellError::Ref)
        }
    }
}

fn extract_ref_rect(expr: &Expr, ctx: &dyn EvalContext) -> Result<(usize, CellRange1), CellError> {
    match expr {
        Expr::CellRef { sheet, cell } => {
            let sh = resolve_sheet_prefix(sheet, ctx)?;
            Ok((
                sh,
                CellRange1::new(cell.coord.row, cell.coord.col, cell.coord.row, cell.coord.col),
            ))
        }
        Expr::Binary {
            op: BinaryOp::Range,
            left,
            right,
        } => {
            if let Some(res) = resolve_range_endpoints(left, right, ctx) {
                return res.map(|(sh, range)| (sh, range.normalized()));
            }
            let (sh_l, r_l) = extract_ref_rect(left, ctx)?;
            let (_, r_r) = extract_ref_rect(right, ctx)?;
            let r1 = r_l.start_row.min(r_r.start_row);
            let c1 = r_l.start_col.min(r_r.start_col);
            let r2 = r_l.end_row.max(r_r.end_row);
            let c2 = r_l.end_col.max(r_r.end_col);
            Ok((sh_l, CellRange1::new(r1, c1, r2, c2).normalized()))
        }
        Expr::Binary {
            op: BinaryOp::Intersect,
            left,
            right,
        } => {
            let (sh_l, r_l) = extract_ref_rect(left, ctx)?;
            let (sh_r, r_r) = extract_ref_rect(right, ctx)?;
            if sh_l != sh_r {
                return Err(CellError::Null);
            }
            let r1 = r_l.start_row.max(r_r.start_row);
            let c1 = r_l.start_col.max(r_r.start_col);
            let r2 = r_l.end_row.min(r_r.end_row);
            let c2 = r_l.end_col.min(r_r.end_col);
            if r1 > r2 || c1 > c2 {
                return Err(CellError::Null);
            }
            Ok((sh_l, CellRange1::new(r1, c1, r2, c2)))
        }
        Expr::StructuredRef { table, specifier } => ctx
            .resolve_structured_ref(table.as_deref(), specifier)
            .ok_or(CellError::Ref),
        Expr::Unary {
            op: UnaryOp::Spill,
            expr,
        } => match expr.as_ref() {
            Expr::CellRef { sheet, cell } => {
                let sh = resolve_sheet_prefix(sheet, ctx)?;
                if let Some(range) = ctx.get_spill_range(sh, cell.coord) {
                    Ok((sh, range.normalized()))
                } else {
                    Ok((
                        sh,
                        CellRange1::new(
                            cell.coord.row,
                            cell.coord.col,
                            cell.coord.row,
                            cell.coord.col,
                        ),
                    ))
                }
            }
            _ => Err(CellError::Value),
        },
        _ => Err(CellError::Value),
    }
}

fn eval_intersect_expr(left: &Expr, right: &Expr, ctx: &dyn EvalContext) -> CellValue {
    let (sh_l, r_l) = match extract_ref_rect(left, ctx) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    let (sh_r, r_r) = match extract_ref_rect(right, ctx) {
        Ok(v) => v,
        Err(e) => return CellValue::Error(e),
    };
    if sh_l != sh_r {
        return CellValue::Error(CellError::Null);
    }
    let norm_l = r_l.normalized();
    let norm_r = r_r.normalized();
    let r1 = norm_l.start_row.max(norm_r.start_row);
    let c1 = norm_l.start_col.max(norm_r.start_col);
    let r2 = norm_l.end_row.min(norm_r.end_row);
    let c2 = norm_l.end_col.min(norm_r.end_col);
    if r1 > r2 || c1 > c2 {
        return CellValue::Error(CellError::Null);
    }
    if r1 == r2 && c1 == c2 {
        match CellCoord::new(r1.get(), c1.get()) {
            Ok(coord) => ctx.get_cell(sh_l, coord),
            Err(_) => CellValue::Error(CellError::Ref),
        }
    } else {
        eval_range_values(sh_l, CellRange1::new(r1, c1, r2, c2), ctx)
    }
}

fn is_nested_subtotal_formula(formula: &str, include_aggregate: bool) -> bool {
    let upper = formula.to_ascii_uppercase();
    upper.contains("SUBTOTAL(") || (include_aggregate && upper.contains("AGGREGATE("))
}

fn eval_filtered_range(
    sheet: usize,
    range: CellRange1,
    skip_hidden_all: bool,
    skip_hidden_filter: bool,
    skip_nested_subtotal: bool,
    skip_nested_aggregate: bool,
    ignore_errors: bool,
    ctx: &dyn EvalContext,
) -> CellValue {
    let norm = range.normalized();
    let rows = norm.end_row.get().saturating_sub(norm.start_row.get()) + 1;
    let cols = norm.end_col.get().saturating_sub(norm.start_col.get()) + 1;
    let mut vals = Vec::new();
    if u64::from(rows) * u64::from(cols) > MAX_ARRAY_CELLS as u64 {
        let Some(cells) = ctx.populated_cells_in_range(sheet, norm) else {
            return CellValue::Error(CellError::Num);
        };
        if cells.len() > MAX_ARRAY_CELLS {
            return CellValue::Error(CellError::Num);
        }
        for (coord, v) in cells {
            let r = coord.row.get();
            if skip_hidden_all && ctx.is_row_hidden(sheet, r) {
                continue;
            }
            if skip_hidden_filter && ctx.is_row_filter_hidden(sheet, r) {
                continue;
            }
            if skip_nested_subtotal {
                if let Some(f) = ctx.get_cell_formula(sheet, coord) {
                    if is_nested_subtotal_formula(&f, skip_nested_aggregate) {
                        continue;
                    }
                }
            }
            if ignore_errors && matches!(v, CellValue::Error(_)) {
                continue;
            }
            vals.push(v);
        }
    } else {
        for r in norm.start_row.get()..=norm.end_row.get() {
            if skip_hidden_all && ctx.is_row_hidden(sheet, r) {
                continue;
            }
            if skip_hidden_filter && ctx.is_row_filter_hidden(sheet, r) {
                continue;
            }
            for c in norm.start_col.get()..=norm.end_col.get() {
                if let Ok(coord) = CellCoord::new(r, c) {
                    if skip_nested_subtotal {
                        if let Some(f) = ctx.get_cell_formula(sheet, coord) {
                            if is_nested_subtotal_formula(&f, skip_nested_aggregate) {
                                continue;
                            }
                        }
                    }
                    let v = ctx.get_cell(sheet, coord);
                    if ignore_errors && matches!(v, CellValue::Error(_)) {
                        continue;
                    }
                    vals.push(v);
                }
            }
        }
    }
    if vals.is_empty() {
        CellValue::Empty
    } else {
        CellValue::array(1, vals.len(), vals).unwrap_or(CellValue::Error(CellError::Value))
    }
}

fn eval_filtered_arg(
    expr: &Expr,
    skip_hidden_all: bool,
    skip_hidden_filter: bool,
    skip_nested_subtotal: bool,
    skip_nested_aggregate: bool,
    ignore_errors: bool,
    ctx: &dyn EvalContext,
) -> CellValue {
    match expr {
        Expr::CellRef { sheet, cell } => {
            let sh = match resolve_sheet_prefix(sheet, ctx) {
                Ok(s) => s,
                Err(e) => return CellValue::Error(e),
            };
            if (skip_hidden_all && ctx.is_row_hidden(sh, cell.coord.row.get()))
                || (skip_hidden_filter && ctx.is_row_filter_hidden(sh, cell.coord.row.get()))
            {
                return CellValue::Empty;
            }
            if skip_nested_subtotal {
                if let Some(f) = ctx.get_cell_formula(sh, cell.coord) {
                    if is_nested_subtotal_formula(&f, skip_nested_aggregate) {
                        return CellValue::Empty;
                    }
                }
            }
            let v = ctx.get_cell(sh, cell.coord);
            if ignore_errors && matches!(v, CellValue::Error(_)) {
                CellValue::Empty
            } else {
                v
            }
        }
        Expr::Binary {
            op: BinaryOp::Range,
            left,
            right,
        } => {
            if let Some(res) = resolve_range_endpoints(left, right, ctx) {
                return match res {
                    Ok((sh, range)) => eval_filtered_range(
                        sh,
                        range,
                        skip_hidden_all,
                        skip_hidden_filter,
                        skip_nested_subtotal,
                        skip_nested_aggregate,
                        ignore_errors,
                        ctx,
                    ),
                    Err(e) => CellValue::Error(e),
                };
            }
            eval_arg_expr(expr, ctx)
        }
        Expr::StructuredRef { table, specifier } => {
            match ctx.resolve_structured_ref(table.as_deref(), specifier) {
                Some((sh, range)) => eval_filtered_range(
                    sh,
                    range,
                    skip_hidden_all,
                    skip_hidden_filter,
                    skip_nested_subtotal,
                    skip_nested_aggregate,
                    ignore_errors,
                    ctx,
                ),
                None => CellValue::Error(CellError::Ref),
            }
        }
        Expr::Unary {
            op: UnaryOp::Spill,
            expr: inner,
        } => {
            if let Expr::CellRef { sheet, cell } = inner.as_ref() {
                let sh = match resolve_sheet_prefix(sheet, ctx) {
                    Ok(s) => s,
                    Err(e) => return CellValue::Error(e),
                };
                if let Some(range) = ctx.get_spill_range(sh, cell.coord) {
                    return eval_filtered_range(
                        sh,
                        range,
                        skip_hidden_all,
                        skip_hidden_filter,
                        skip_nested_subtotal,
                        skip_nested_aggregate,
                        ignore_errors,
                        ctx,
                    );
                }
            }
            eval_arg_expr(expr, ctx)
        }
        Expr::Binary {
            op: BinaryOp::Union,
            left,
            right,
        } => {
            let mut out = Vec::new();
            let lv = eval_filtered_arg(
                left,
                skip_hidden_all,
                skip_hidden_filter,
                skip_nested_subtotal,
                skip_nested_aggregate,
                ignore_errors,
                ctx,
            );
            let rv = eval_filtered_arg(
                right,
                skip_hidden_all,
                skip_hidden_filter,
                skip_nested_subtotal,
                skip_nested_aggregate,
                ignore_errors,
                ctx,
            );
            for item in [lv, rv] {
                match item {
                    CellValue::Array { values, .. } => {
                        if out.len().saturating_add(values.len()) > MAX_ARRAY_CELLS {
                            return CellValue::Error(CellError::Num);
                        }
                        out.extend(values);
                    }
                    scalar => {
                        if out.len().saturating_add(1) > MAX_ARRAY_CELLS {
                            return CellValue::Error(CellError::Num);
                        }
                        out.push(scalar);
                    }
                }
            }
            CellValue::array(1, out.len(), out).unwrap_or(CellValue::Error(CellError::Value))
        }
        other => {
            let v = eval_arg_expr(other, ctx);
            if ignore_errors {
                match v {
                    CellValue::Error(_) => CellValue::Empty,
                    CellValue::Array { rows, cols, values } => {
                        let filtered: Vec<CellValue> = values
                            .into_iter()
                            .filter(|x| !matches!(x, CellValue::Error(_)))
                            .collect();
                        if filtered.is_empty() {
                            CellValue::Empty
                        } else {
                            let _ = (rows, cols);
                            CellValue::array(1, filtered.len(), filtered)
                                .unwrap_or(CellValue::Error(CellError::Value))
                        }
                    }
                    x => x,
                }
            } else {
                v
            }
        }
    }
}

fn eval_ref_context_fn(name: &str, args: &[Expr], ctx: &dyn EvalContext) -> Option<CellValue> {
    match name {
        "SUBTOTAL" if args.len() >= 2 => {
            let code_val = eval_arg_expr(&args[0], ctx);
            let CellValue::Number(code_f) = code_val else {
                return None;
            };
            let code = code_f.trunc() as i32;
            let skip_hidden_all = (101..=111).contains(&code);
            let skip_hidden_filter = (1..=11).contains(&code);
            if !skip_hidden_all && !skip_hidden_filter {
                return None;
            }
            let mut evaluated = Vec::with_capacity(args.len());
            evaluated.push(CellValue::number(f64::from(code)));
            for a in &args[1..] {
                evaluated.push(eval_filtered_arg(
                    a,
                    skip_hidden_all,
                    skip_hidden_filter,
                    true,
                    false,
                    false,
                    ctx,
                ));
            }
            Some(
                ctx.call_function("SUBTOTAL", &evaluated)
                    .unwrap_or(CellValue::Error(CellError::Name)),
            )
        }
        "AGGREGATE" if args.len() >= 3 => {
            let fn_val = eval_arg_expr(&args[0], ctx);
            let opt_val = eval_arg_expr(&args[1], ctx);
            let fn_num = match fn_val {
                CellValue::Number(n) => n.trunc() as i32,
                _ => return None,
            };
            let options = match opt_val {
                CellValue::Empty => 0,
                CellValue::Number(n) => n.trunc() as i32,
                _ => return None,
            };
            if !(1..=19).contains(&fn_num) || !(0..=7).contains(&options) {
                return None;
            }
            let ignore_nested = matches!(options, 0 | 1 | 2 | 3);
            let ignore_hidden = matches!(options, 1 | 3 | 5 | 7);
            let ignore_errors = matches!(options, 2 | 3 | 6 | 7);
            let needs_k = (14..=19).contains(&fn_num);
            if needs_k && args.len() < 4 {
                return None;
            }
            let data_end = if needs_k { args.len() - 1 } else { args.len() };
            let mut evaluated = Vec::with_capacity(args.len());
            evaluated.push(CellValue::number(f64::from(fn_num)));
            evaluated.push(CellValue::number(f64::from(options)));
            for a in &args[2..data_end] {
                evaluated.push(eval_filtered_arg(
                    a,
                    ignore_hidden,
                    false,
                    ignore_nested,
                    ignore_nested,
                    ignore_errors,
                    ctx,
                ));
            }
            if needs_k {
                evaluated.push(eval_arg_expr(&args[args.len() - 1], ctx));
            }
            Some(
                ctx.call_function("AGGREGATE", &evaluated)
                    .unwrap_or(CellValue::Error(CellError::Name)),
            )
        }
        "ROW" => {
            if args.is_empty() {
                return Some(
                    ctx.current_cell()
                        .map_or(CellValue::number(1.0), |c| CellValue::number(f64::from(c.row.get()))),
                );
            }
            match &args[0] {
                Expr::CellRef { cell, .. } => Some(CellValue::number(f64::from(cell.coord.row.get()))),
                Expr::Binary { op: BinaryOp::Range, left, .. } => match left.as_ref() {
                    Expr::CellRef { cell, .. } => Some(CellValue::number(f64::from(cell.coord.row.get()))),
                    _ => Some(CellValue::Error(CellError::Value)),
                },
                Expr::StructuredRef { table, specifier } => {
                    match ctx.resolve_structured_ref(table.as_deref(), specifier) {
                        Some((_, range)) => {
                            Some(CellValue::number(f64::from(range.normalized().start_row.get())))
                        }
                        None => Some(CellValue::Error(CellError::Ref)),
                    }
                }
                _ => Some(CellValue::Error(CellError::Value)),
            }
        }
        "COLUMN" => {
            if args.is_empty() {
                return Some(
                    ctx.current_cell()
                        .map_or(CellValue::number(1.0), |c| CellValue::number(f64::from(c.col.get()))),
                );
            }
            match &args[0] {
                Expr::CellRef { cell, .. } => Some(CellValue::number(f64::from(cell.coord.col.get()))),
                Expr::Binary { op: BinaryOp::Range, left, .. } => match left.as_ref() {
                    Expr::CellRef { cell, .. } => Some(CellValue::number(f64::from(cell.coord.col.get()))),
                    _ => Some(CellValue::Error(CellError::Value)),
                },
                Expr::StructuredRef { table, specifier } => {
                    match ctx.resolve_structured_ref(table.as_deref(), specifier) {
                        Some((_, range)) => {
                            Some(CellValue::number(f64::from(range.normalized().start_col.get())))
                        }
                        None => Some(CellValue::Error(CellError::Ref)),
                    }
                }
                _ => Some(CellValue::Error(CellError::Value)),
            }
        }
        "ISREF" => {
            let is_ref = matches!(
                args.first(),
                Some(Expr::CellRef { .. })
                    | Some(Expr::Binary { op: BinaryOp::Range, .. })
                    | Some(Expr::StructuredRef { .. })
            );
            Some(CellValue::Bool(is_ref))
        }
        "ISFORMULA" => {
            let Some(Expr::CellRef { sheet, cell }) = args.first() else {
                return Some(CellValue::Bool(false));
            };
            let Ok(sh) = resolve_sheet_prefix(sheet, ctx) else {
                return Some(CellValue::Error(CellError::Ref));
            };
            Some(CellValue::Bool(ctx.get_cell_formula(sh, cell.coord).is_some()))
        }
        "FORMULATEXT" => {
            let Some(Expr::CellRef { sheet, cell }) = args.first() else {
                return Some(CellValue::Error(CellError::Na));
            };
            let Ok(sh) = resolve_sheet_prefix(sheet, ctx) else {
                return Some(CellValue::Error(CellError::Ref));
            };
            match ctx.get_cell_formula(sh, cell.coord) {
                Some(f) => Some(CellValue::Text(f)),
                None => Some(CellValue::Error(CellError::Na)),
            }
        }
        "INDIRECT" => {
            let Some(first) = args.first() else {
                return Some(CellValue::Error(CellError::Value));
            };
            let txt = eval_expr(first, ctx);
            if let CellValue::Error(e) = txt {
                return Some(CellValue::Error(e));
            }
            let a1_style = if let Some(style_arg) = args.get(1) {
                let sv = eval_expr(style_arg, ctx);
                match sv {
                    CellValue::Error(e) => return Some(CellValue::Error(e)),
                    CellValue::Bool(b) => b,
                    CellValue::Number(n) => n != 0.0,
                    CellValue::Empty => false,
                    CellValue::Text(ref s) => {
                        if s.eq_ignore_ascii_case("TRUE") {
                            true
                        } else if s.eq_ignore_ascii_case("FALSE") {
                            false
                        } else {
                            return Some(CellValue::Error(CellError::Value));
                        }
                    }
                    _ => return Some(CellValue::Error(CellError::Value)),
                }
            } else {
                true
            };
            let raw = to_text(&txt);
            let target = raw.trim();
            let (sheet_idx, cell_part) = if let Some((sn, cr)) = target.split_once('!') {
                let clean = sn.trim().trim_matches('\'');
                match ctx.find_sheet(clean) {
                    Some(idx) => (idx, cr.trim()),
                    None => return Some(CellValue::Error(CellError::Ref)),
                }
            } else {
                (ctx.active_sheet(), target)
            };
            let resolve_coord = |part: &str| -> Result<CellCoord, CellError> {
                if a1_style {
                    parse_a1_ref(part.trim())
                        .map(|a1| a1.coord)
                        .map_err(|_| CellError::Ref)
                } else {
                    let origin = ctx
                        .current_cell()
                        .unwrap_or_else(|| CellCoord::new(1, 1).expect("A1"));
                    resolve_r1c1_ref(part.trim(), origin).map_err(|_| CellError::Ref)
                }
            };
            if let Some((start_s, end_s)) = cell_part.split_once(':') {
                let c1 = match resolve_coord(start_s) {
                    Ok(c) => c,
                    Err(e) => return Some(CellValue::Error(e)),
                };
                let c2 = match resolve_coord(end_s) {
                    Ok(c) => c,
                    Err(e) => return Some(CellValue::Error(e)),
                };
                Some(eval_range_values(
                    sheet_idx,
                    CellRange1::new(c1.row, c1.col, c2.row, c2.col),
                    ctx,
                ))
            } else {
                match resolve_coord(cell_part) {
                    Ok(c) => Some(ctx.get_cell(sheet_idx, c)),
                    Err(e) => Some(CellValue::Error(e)),
                }
            }
        }
        "OFFSET" => {
            if args.len() < 3 {
                return Some(CellValue::Error(CellError::Value));
            }
            let (sh, base_range) = match extract_ref_rect(&args[0], ctx) {
                Ok(v) => v,
                Err(e) => return Some(CellValue::Error(e)),
            };
            let norm = base_range.normalized();
            let dr = match to_number(&eval_expr(&args[1], ctx)) {
                Ok(n) => n.trunc() as i64,
                Err(e) => return Some(CellValue::Error(e)),
            };
            let dc = match to_number(&eval_expr(&args[2], ctx)) {
                Ok(n) => n.trunc() as i64,
                Err(e) => return Some(CellValue::Error(e)),
            };
            let h = if let Some(ha) = args.get(3) {
                match to_number(&eval_expr(ha, ctx)) {
                    Ok(n) if n.trunc() >= 1.0 => n.trunc() as u32,
                    Ok(_) => return Some(CellValue::Error(CellError::Ref)),
                    Err(e) => return Some(CellValue::Error(e)),
                }
            } else {
                norm.row_count()
            };
            let w = if let Some(wa) = args.get(4) {
                match to_number(&eval_expr(wa, ctx)) {
                    Ok(n) if n.trunc() >= 1.0 => n.trunc() as u32,
                    Ok(_) => return Some(CellValue::Error(CellError::Ref)),
                    Err(e) => return Some(CellValue::Error(e)),
                }
            } else {
                norm.col_count()
            };
            let nr = i64::from(norm.start_row.get()) + dr;
            let nc = i64::from(norm.start_col.get()) + dc;
            if nr < 1 || nc < 1 {
                return Some(CellValue::Error(CellError::Ref));
            }
            if h == 1 && w == 1 {
                return match CellCoord::new(nr as u32, nc as u32) {
                    Ok(c) => Some(ctx.get_cell(sh, c)),
                    Err(_) => Some(CellValue::Error(CellError::Ref)),
                };
            }
            let mut vals = Vec::with_capacity((h * w) as usize);
            for rr in 0..h {
                for cc in 0..w {
                    match CellCoord::new(nr as u32 + rr, nc as u32 + cc) {
                        Ok(c) => vals.push(ctx.get_cell(sh, c)),
                        Err(_) => return Some(CellValue::Error(CellError::Ref)),
                    }
                }
            }
            Some(CellValue::Array { rows: h as usize, cols: w as usize, values: vals })
        }
        _ => None,
    }
}

fn apply_unary_scalar(op: UnaryOp, v: &CellValue) -> CellValue {
    match op {
        UnaryOp::Plus => to_number(v).map_or_else(CellValue::Error, CellValue::number),
        UnaryOp::Neg => to_number(v).map_or_else(CellValue::Error, |n| CellValue::number(-n)),
        UnaryOp::Percent => {
            to_number(v).map_or_else(CellValue::Error, |n| CellValue::number(n / 100.0))
        }
        UnaryOp::ImplicitIntersect => match v {
            CellValue::Array { values, .. } => {
                values.first().cloned().unwrap_or(CellValue::Empty)
            }
            other => other.clone(),
        },
        UnaryOp::Spill => v.clone(),
    }
}

fn apply_unary_array(op: UnaryOp, v: CellValue) -> CellValue {
    match v {
        CellValue::Array {
            rows,
            cols,
            values,
        } => {
            if rows.checked_mul(cols).map_or(true, |n| n > MAX_ARRAY_CELLS) {
                return CellValue::Error(CellError::Num);
            }
            let out: Vec<CellValue> = values
                .iter()
                .map(|item| apply_unary_scalar(op, item))
                .collect();
            CellValue::array(rows, cols, out).unwrap_or(CellValue::Error(CellError::Value))
        }
        other => apply_unary_scalar(op, &other),
    }
}

fn eval_binary(op: BinaryOp, left: &CellValue, right: &CellValue) -> CellValue {
    if matches!(
        op,
        BinaryOp::Range | BinaryOp::Intersect | BinaryOp::Union
    ) {
        return CellValue::Error(CellError::Value);
    }
    let operands = [left, right];
    match broadcast_shape(&operands) {
        Err(e) => CellValue::Error(e),
        Ok(None) => eval_binary_scalar(op, left, right),
        Ok(Some((rows, cols))) => {
            let mut out = Vec::with_capacity(rows * cols);
            for r in 0..rows {
                for c in 0..cols {
                    let lv = broadcast_get(left, r, c);
                    let rv = broadcast_get(right, r, c);
                    out.push(eval_binary_scalar(op, &lv, &rv));
                }
            }
            CellValue::array(rows, cols, out).unwrap_or(CellValue::Error(CellError::Value))
        }
    }
}

fn eval_binary_scalar(op: BinaryOp, left: &CellValue, right: &CellValue) -> CellValue {
    if let CellValue::Error(e) = left {
        return CellValue::Error(*e);
    }
    if let CellValue::Error(e) = right {
        return CellValue::Error(*e);
    }
    match op {
        BinaryOp::Concat => CellValue::Text(format!("{}{}", to_text(left), to_text(right))),
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
            let ord = compare_values(left, right);
            let b = match op {
                BinaryOp::Eq => ord == Ordering::Equal,
                BinaryOp::Ne => ord != Ordering::Equal,
                BinaryOp::Lt => ord == Ordering::Less,
                BinaryOp::Gt => ord == Ordering::Greater,
                BinaryOp::Le => ord != Ordering::Greater,
                BinaryOp::Ge => ord != Ordering::Less,
                _ => false,
            };
            CellValue::Bool(b)
        }
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow => {
            let a = match to_number(left) {
                Ok(n) => n,
                Err(e) => return CellValue::Error(e),
            };
            let b = match to_number(right) {
                Ok(n) => n,
                Err(e) => return CellValue::Error(e),
            };
            let raw = match op {
                BinaryOp::Add => a + b,
                BinaryOp::Sub => a - b,
                BinaryOp::Mul => a * b,
                BinaryOp::Div => {
                    if b == 0.0 {
                        return CellValue::Error(CellError::Div0);
                    }
                    a / b
                }
                BinaryOp::Pow => {
                    if a == 0.0 && b == 0.0 {
                        1.0
                    } else {
                        a.powf(b)
                    }
                }
                _ => return CellValue::Error(CellError::Value),
            };
            CellValue::number(raw)
        }
        BinaryOp::Range | BinaryOp::Intersect | BinaryOp::Union => {
            CellValue::Error(CellError::Value)
        }
    }
}

fn to_number(v: &CellValue) -> Result<f64, CellError> {
    match v {
        CellValue::Empty => Ok(0.0),
        CellValue::Number(n) => normalize_number(*n),
        CellValue::Bool(true) => Ok(1.0),
        CellValue::Bool(false) => Ok(0.0),
        CellValue::Text(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| CellError::Value)
            .and_then(normalize_number),
        CellValue::Error(e) => Err(*e),
        CellValue::Array { values, .. } => values
            .first()
            .map_or(Ok(0.0), to_number),
        CellValue::Image(_) => Err(CellError::Value),
    }
}

fn to_text(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Number(n) => {
            if *n == 0.0 {
                "0".to_owned()
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Array { values, .. } => values.first().map_or_else(String::new, to_text),
        CellValue::Image(img) => img.alt_text.clone(),
    }
}

fn eval_union_arg(expr: &Expr, ctx: &dyn EvalContext) -> CellValue {
    let mut out = Vec::new();
    match collect_union_values(expr, ctx, &mut out) {
        Ok(()) => CellValue::array(1, out.len(), out).unwrap_or(CellValue::Error(CellError::Value)),
        Err(e) => CellValue::Error(e),
    }
}

fn collect_union_values(
    expr: &Expr,
    ctx: &dyn EvalContext,
    out: &mut Vec<CellValue>,
) -> Result<(), CellError> {
    if let Expr::Binary {
        op: BinaryOp::Union,
        left,
        right,
    } = expr
    {
        collect_union_values(left, ctx, out)?;
        return collect_union_values(right, ctx, out);
    }
    match eval_arg_expr(expr, ctx) {
        CellValue::Array { values, .. } => {
            if out.len().saturating_add(values.len()) > MAX_ARRAY_CELLS {
                return Err(CellError::Num);
            }
            out.extend(values);
        }
        scalar => {
            if out.len().saturating_add(1) > MAX_ARRAY_CELLS {
                return Err(CellError::Num);
            }
            out.push(scalar);
        }
    }
    Ok(())
}

fn compare_values(a: &CellValue, b: &CellValue) -> Ordering {
    match (a, b) {
        (CellValue::Empty, CellValue::Empty) => Ordering::Equal,
        (CellValue::Empty, other) => match other {
            CellValue::Number(n) => 0.0_f64.total_cmp(n),
            CellValue::Text(s) => cmp_unicode_ci("", s),
            CellValue::Bool(bv) => false.cmp(bv),
            _ => Ordering::Less,
        },
        (other, CellValue::Empty) => compare_values(b, other).reverse(),
        (CellValue::Number(x), CellValue::Number(y)) => {
            let nx = if *x == 0.0 { 0.0 } else { *x };
            let ny = if *y == 0.0 { 0.0 } else { *y };
            if nx == ny {
                return Ordering::Equal;
            }
            if nx.is_sign_negative() != ny.is_sign_negative() {
                return nx.total_cmp(&ny);
            }
            let rx = round_to_15_sig_digits(nx).unwrap_or(nx);
            let ry = round_to_15_sig_digits(ny).unwrap_or(ny);
            rx.total_cmp(&ry)
        }
        (CellValue::Text(x), CellValue::Text(y)) => cmp_unicode_ci(x, y),
        (CellValue::Bool(x), CellValue::Bool(y)) => x.cmp(y),
        (CellValue::Number(_), CellValue::Text(_) | CellValue::Bool(_)) => Ordering::Less,
        (CellValue::Text(_), CellValue::Bool(_)) => Ordering::Less,
        (CellValue::Text(_), CellValue::Number(_)) => Ordering::Greater,
        (CellValue::Bool(_), CellValue::Number(_) | CellValue::Text(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

/// Unicode-aware case-insensitive comparison (lowercase fold).
fn cmp_unicode_ci(a: &str, b: &str) -> Ordering {
    let fa = a.to_lowercase();
    let fb = b.to_lowercase();
    fa.cmp(&fb)
}
