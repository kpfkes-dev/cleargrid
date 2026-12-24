#![forbid(unsafe_code)]

use engine_core::{format_sheet_name, A1Ref, CellError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetPrefix {
    Single(String),
    Range3D { start: String, end: String },
}

impl SheetPrefix {
    pub fn format(&self) -> String {
        match self {
            Self::Single(s) => format!("{}!", format_sheet_name(s)),
            Self::Range3D { start, end } => {
                format!("{}:{}!", format_sheet_name(start), format_sheet_name(end))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Neg,
    Percent,
    ImplicitIntersect,
    Spill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Range,
    Intersect,
    Union,
    Pow,
    Mul,
    Div,
    Add,
    Sub,
    Concat,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl BinaryOp {
    pub const fn sexp_name(self) -> &'static str {
        match self {
            Self::Range => ":",
            Self::Intersect => "ISCT",
            Self::Union => "UNION",
            Self::Pow => "^",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Concat => "&",
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(CellError),
    Missing,
    CellRef {
        sheet: Option<SheetPrefix>,
        cell: A1Ref,
    },
    Name {
        sheet: Option<SheetPrefix>,
        name: String,
    },
    StructuredRef {
        table: Option<String>,
        specifier: String,
    },
    Array(Vec<Vec<Expr>>),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    FuncCall {
        name: String,
        args: Vec<Expr>,
    },
}

impl Expr {
    /// Canonical deterministic S-expression serializer for oracle verification.
    pub fn format_sexp(&self) -> String {
        match self {
            Self::Number(n) => format_number(*n),
            Self::Text(s) => format!("\"{}\"", escape_sexp_str(s)),
            Self::Bool(true) => "TRUE".to_owned(),
            Self::Bool(false) => "FALSE".to_owned(),
            Self::Error(e) => e.as_str().to_owned(),
            Self::Missing => "_".to_owned(),
            Self::CellRef { sheet, cell } => match sheet {
                Some(p) => format!("{}{}", p.format(), cell.format()),
                None => cell.format(),
            },
            Self::Name { sheet, name } => match sheet {
                Some(p) => format!("{}{}", p.format(), name),
                None => name.clone(),
            },
            Self::StructuredRef { table, specifier } => match table {
                Some(t) => format!("{t}{specifier}"),
                None => specifier.clone(),
            },
            Self::Array(rows) => {
                let row_strs: Vec<String> = rows
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(Self::format_sexp)
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .collect();
                format!("{{{}}}", row_strs.join(";"))
            }
            Self::Unary { op, expr } => {
                let sym = match op {
                    UnaryOp::Plus => "+",
                    UnaryOp::Neg => "-",
                    UnaryOp::Percent => "%",
                    UnaryOp::ImplicitIntersect => "@",
                    UnaryOp::Spill => "#",
                };
                format!("({sym} {})", expr.format_sexp())
            }
            Self::Binary { op, left, right } => {
                format!(
                    "({} {} {})",
                    op.sexp_name(),
                    left.format_sexp(),
                    right.format_sexp()
                )
            }
            Self::FuncCall { name, args } => {
                if args.is_empty() {
                    format!("({name})")
                } else {
                    let arg_strs: Vec<String> = args.iter().map(Self::format_sexp).collect();
                    format!("({name} {})", arg_strs.join(" "))
                }
            }
        }
    }
}

fn escape_sexp_str(s: &str) -> String {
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

fn format_number(n: f64) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n}");
        s
    }
}
