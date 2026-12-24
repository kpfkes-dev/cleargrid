#![forbid(unsafe_code)]

use std::cmp::Ordering;

use engine_core::{normalize_number, CellCoord, CellError, CellValue};
use formula_parser::{parse_formula, BinaryOp, Expr, SheetPrefix, UnaryOp};

/// Callback trait for resolving worksheet functions (implemented by `functions-core`).
pub trait FunctionHandler {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue>;
}

/// Evaluation context passed into `eval_expr`.
pub trait EvalContext {
    fn active_sheet(&self) -> usize;
    fn find_sheet(&self, name: &str) -> Option<usize>;
    fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue;
    fn resolve_name(&self, _name: &str, _sheet: usize) -> Option<CellValue> {
        None
    }
    fn call_function(&self, _name: &str, _args: &[CellValue]) -> Option<CellValue> {
        None
    }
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
        Expr::CellRef { sheet, cell } => {
            let target_sheet = match sheet {
                None => ctx.active_sheet(),
                Some(SheetPrefix::Single(name)) => match ctx.find_sheet(name) {
                    Some(idx) => idx,
                    None => return CellValue::Error(CellError::Ref),
                },
                Some(SheetPrefix::Range3D { .. }) => {
                    return CellValue::Error(CellError::Value);
                }
            };
            ctx.get_cell(target_sheet, cell.coord)
        }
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
        Expr::StructuredRef { .. } => CellValue::Error(CellError::Ref),
        Expr::Array(rows) => {
            let r_count = rows.len();
            let c_count = rows.first().map_or(0, Vec::len);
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
            let v = eval_expr(expr, ctx);
            if let CellValue::Error(e) = v {
                return CellValue::Error(e);
            }
            match op {
                UnaryOp::Plus => to_number(&v).map_or_else(CellValue::Error, CellValue::number),
                UnaryOp::Neg => to_number(&v)
                    .map_or_else(CellValue::Error, |n| CellValue::number(-n)),
                UnaryOp::Percent => to_number(&v)
                    .map_or_else(CellValue::Error, |n| CellValue::number(n / 100.0)),
                UnaryOp::ImplicitIntersect => match v {
                    CellValue::Array { values, .. } => {
                        values.into_iter().next().unwrap_or(CellValue::Empty)
                    }
                    other => other,
                },
                UnaryOp::Spill => v,
            }
        }
        Expr::Binary { op, left, right } => {
            if matches!(op, BinaryOp::Range | BinaryOp::Intersect | BinaryOp::Union) {
                return CellValue::Error(CellError::Value);
            }
            let lv = eval_expr(left, ctx);
            if let CellValue::Error(e) = lv {
                return CellValue::Error(e);
            }
            let rv = eval_expr(right, ctx);
            if let CellValue::Error(e) = rv {
                return CellValue::Error(e);
            }
            eval_binary(*op, &lv, &rv)
        }
        Expr::FuncCall { name, args } => {
            let mut evaluated = Vec::with_capacity(args.len());
            for a in args {
                evaluated.push(eval_expr(a, ctx));
            }
            ctx.call_function(name, &evaluated)
                .unwrap_or(CellValue::Error(CellError::Name))
        }
    }
}

fn eval_binary(op: BinaryOp, left: &CellValue, right: &CellValue) -> CellValue {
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

fn compare_values(a: &CellValue, b: &CellValue) -> Ordering {
    match (a, b) {
        (CellValue::Empty, CellValue::Empty) => Ordering::Equal,
        (CellValue::Empty, other) => match other {
            CellValue::Number(n) => 0.0_f64.total_cmp(n),
            CellValue::Text(s) => cmp_ascii_ci("", s),
            CellValue::Bool(bv) => false.cmp(bv),
            _ => Ordering::Less,
        },
        (other, CellValue::Empty) => compare_values(b, other).reverse(),
        (CellValue::Number(x), CellValue::Number(y)) => {
            let nx = if *x == 0.0 { 0.0 } else { *x };
            let ny = if *y == 0.0 { 0.0 } else { *y };
            nx.total_cmp(&ny)
        }
        (CellValue::Text(x), CellValue::Text(y)) => cmp_ascii_ci(x, y),
        (CellValue::Bool(x), CellValue::Bool(y)) => x.cmp(y),
        (CellValue::Number(_), CellValue::Text(_) | CellValue::Bool(_)) => Ordering::Less,
        (CellValue::Text(_), CellValue::Bool(_)) => Ordering::Less,
        (CellValue::Text(_), CellValue::Number(_)) => Ordering::Greater,
        (CellValue::Bool(_), CellValue::Number(_) | CellValue::Text(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

fn cmp_ascii_ci(a: &str, b: &str) -> Ordering {
    let mut ia = a.bytes().map(|c| c.to_ascii_lowercase());
    let mut ib = b.bytes().map(|c| c.to_ascii_lowercase());
    loop {
        match (ia.next(), ib.next()) {
            (Some(x), Some(y)) => {
                let ord = x.cmp(&y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}
