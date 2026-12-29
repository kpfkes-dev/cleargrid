#![forbid(unsafe_code)]

//! Sandboxed `[MS-VBAL]` AST interpreter with strict step/depth/write/security budgets.

use std::collections::HashMap;

use engine_core::{parse_a1_ref, CellCoord, CellValue, Workbook};

use crate::ast::{BinOp, Expr, Module, Procedure, Stmt, UnaryOp};

/// Dangerous VBA symbols unconditionally blocked by the sandbox.
const BLOCKED_SYMBOLS: &[&str] = &[
    "SHELL",
    "CREATEOBJECT",
    "GETOBJECT",
    "KILL",
    "OPEN",
    "FILESYSTEMOBJECT",
    "WSCRIPT",
    "ENVIRON",
    "SENDKEYS",
    "DECLARE",
    "URLDOWNLOADTOFILE",
];

#[derive(Debug, Clone, PartialEq)]
pub enum VbaValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    RangeRef { sheet: usize, coord: CellCoord },
}

impl VbaValue {
    pub fn as_number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Bool(b) => if *b { -1.0 } else { 0.0 }, // VBA True = -1
            Self::Text(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            Self::Empty | Self::RangeRef { .. } => 0.0,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0,
            Self::Text(s) => s.eq_ignore_ascii_case("true") || (!s.is_empty() && s != "0"),
            Self::Empty | Self::RangeRef { .. } => false,
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Self::Text(s) => s.clone(),
            Self::Bool(b) => if *b { "True".into() } else { "False".into() },
            Self::RangeRef { coord, .. } => coord.format_a1(),
        }
    }

    pub fn to_cell_value(&self) -> CellValue {
        match self {
            Self::Empty | Self::RangeRef { .. } => CellValue::Empty,
            Self::Number(n) => CellValue::number(*n),
            Self::Text(s) => CellValue::Text(s.clone()),
            Self::Bool(b) => CellValue::Bool(*b),
        }
    }

    pub fn from_cell_value(v: CellValue) -> Self {
        match v {
            CellValue::Empty => Self::Empty,
            CellValue::Number(n) => Self::Number(n),
            CellValue::Text(s) => Self::Text(s),
            CellValue::Bool(b) => Self::Bool(b),
            CellValue::Error(e) => Self::Text(e.as_str().to_owned()),
            CellValue::Array { values, .. } => {
                values.into_iter().next().map(Self::from_cell_value).unwrap_or(Self::Empty)
            }
            CellValue::Image(img) => Self::Text(img.alt_text),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VbaError {
    SecurityBlocked(String),
    StepLimitExceeded(usize),
    CallDepthExceeded(usize),
    WriteLimitExceeded(usize),
    ProcedureNotFound(String),
    UndeclaredVariable(String),
    InvalidRange(String),
    DivisionByZero,
    Runtime(String),
}

impl std::fmt::Display for VbaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SecurityBlocked(sym) => write!(f, "blocked by VBA sandbox: '{sym}'"),
            Self::StepLimitExceeded(n) => write!(f, "VBA step limit exceeded ({n})"),
            Self::CallDepthExceeded(n) => write!(f, "VBA call depth exceeded ({n})"),
            Self::WriteLimitExceeded(n) => write!(f, "VBA cell write limit exceeded ({n})"),
            Self::ProcedureNotFound(p) => write!(f, "procedure not found: '{p}'"),
            Self::UndeclaredVariable(v) => write!(f, "Option Explicit: undeclared variable '{v}'"),
            Self::InvalidRange(r) => write!(f, "invalid range reference: '{r}'"),
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::Runtime(m) => write!(f, "runtime error: {m}"),
        }
    }
}

impl std::error::Error for VbaError {}

#[derive(Debug, Clone)]
pub struct SandboxPolicy {
    pub max_steps: usize,
    pub max_call_depth: usize,
    pub max_cells_written: usize,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        Self {
            max_steps: 50_000,
            max_call_depth: 32,
            max_cells_written: 10_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExecutionReport {
    pub steps: usize,
    pub cells_written: usize,
    pub return_value: VbaValue,
    pub logs: Vec<String>,
}

/// Host API bridged into both VBA macros and Office Scripts actions.
pub trait MacroHost {
    fn active_sheet(&self) -> usize;
    fn read_cell(&self, sheet: usize, coord: CellCoord) -> CellValue;
    fn write_cell_value(&mut self, sheet: usize, coord: CellCoord, value: CellValue) -> Result<(), String>;
    fn write_cell_formula(&mut self, sheet: usize, coord: CellCoord, formula: &str) -> Result<(), String>;
    fn clear_cell(&mut self, sheet: usize, coord: CellCoord) -> Result<(), String>;
    fn log(&mut self, message: String);
    fn take_logs(&mut self) -> Vec<String>;
}

/// Concrete [`MacroHost`] backed by `engine_core::Workbook`.
pub struct WorkbookHost<'a> {
    pub workbook: &'a mut Workbook,
    pub sheet_index: usize,
    pub formulas: HashMap<(usize, CellCoord), String>,
    pub logs: Vec<String>,
}

impl<'a> WorkbookHost<'a> {
    pub fn new(workbook: &'a mut Workbook, sheet_index: usize) -> Self {
        Self {
            workbook,
            sheet_index,
            formulas: HashMap::new(),
            logs: Vec::new(),
        }
    }
}

impl<'a> MacroHost for WorkbookHost<'a> {
    fn active_sheet(&self) -> usize {
        self.sheet_index
    }

    fn read_cell(&self, sheet: usize, coord: CellCoord) -> CellValue {
        self.workbook
            .sheet(sheet)
            .map(|s| s.get(coord))
            .unwrap_or(CellValue::Empty)
    }

    fn write_cell_value(&mut self, sheet: usize, coord: CellCoord, value: CellValue) -> Result<(), String> {
        let sh = self.workbook.sheet_mut(sheet).ok_or_else(|| "invalid sheet index".to_owned())?;
        sh.set(coord, value);
        self.formulas.remove(&(sheet, coord));
        Ok(())
    }

    fn write_cell_formula(&mut self, sheet: usize, coord: CellCoord, formula: &str) -> Result<(), String> {
        if self.workbook.sheet(sheet).is_none() {
            return Err("invalid sheet index".to_owned());
        }
        self.formulas.insert((sheet, coord), formula.to_owned());
        Ok(())
    }

    fn clear_cell(&mut self, sheet: usize, coord: CellCoord) -> Result<(), String> {
        let sh = self.workbook.sheet_mut(sheet).ok_or_else(|| "invalid sheet index".to_owned())?;
        sh.set(coord, CellValue::Empty);
        self.formulas.remove(&(sheet, coord));
        Ok(())
    }

    fn log(&mut self, message: String) {
        self.logs.push(message);
    }

    fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    None,
    ExitLoop,
    ExitProc,
}

pub struct VbaVm {
    policy: SandboxPolicy,
}

impl VbaVm {
    pub fn new(policy: SandboxPolicy) -> Self {
        Self { policy }
    }

    pub fn run(
        &self,
        module: &Module,
        entry: &str,
        args: &[VbaValue],
        host: &mut dyn MacroHost,
    ) -> Result<ExecutionReport, VbaError> {
        let mut state = RunState {
            module,
            policy: &self.policy,
            steps: 0,
            cells_written: 0,
            depth: 0,
        };
        let ret = state.call_proc(entry, args, host)?;
        Ok(ExecutionReport {
            steps: state.steps,
            cells_written: state.cells_written,
            return_value: ret,
            logs: host.take_logs(),
        })
    }
}

struct RunState<'a> {
    module: &'a Module,
    policy: &'a SandboxPolicy,
    steps: usize,
    cells_written: usize,
    depth: usize,
}

impl<'a> RunState<'a> {
    fn tick(&mut self) -> Result<(), VbaError> {
        self.steps += 1;
        if self.steps > self.policy.max_steps {
            return Err(VbaError::StepLimitExceeded(self.policy.max_steps));
        }
        Ok(())
    }

    fn record_write(&mut self) -> Result<(), VbaError> {
        self.cells_written += 1;
        if self.cells_written > self.policy.max_cells_written {
            return Err(VbaError::WriteLimitExceeded(self.policy.max_cells_written));
        }
        Ok(())
    }

    fn find_proc(&self, name: &str) -> Option<&'a Procedure> {
        self.module
            .procedures
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    fn call_proc(
        &mut self,
        name: &str,
        args: &[VbaValue],
        host: &mut dyn MacroHost,
    ) -> Result<VbaValue, VbaError> {
        let upper = name.to_ascii_uppercase();
        if BLOCKED_SYMBOLS.contains(&upper.as_str()) {
            return Err(VbaError::SecurityBlocked(name.to_owned()));
        }
        let Some(proc) = self.find_proc(name) else {
            return Err(VbaError::ProcedureNotFound(name.to_owned()));
        };
        self.depth += 1;
        if self.depth > self.policy.max_call_depth {
            return Err(VbaError::CallDepthExceeded(self.policy.max_call_depth));
        }
        let mut vars: HashMap<String, VbaValue> = HashMap::new();
        for (i, p) in proc.params.iter().enumerate() {
            vars.insert(p.to_ascii_uppercase(), args.get(i).cloned().unwrap_or(VbaValue::Empty));
        }
        if proc.is_function {
            vars.insert(proc.name.to_ascii_uppercase(), VbaValue::Empty);
        }
        let _ = self.exec_block(&proc.body, &mut vars, host)?;
        self.depth -= 1;
        Ok(if proc.is_function {
            vars.remove(&proc.name.to_ascii_uppercase()).unwrap_or(VbaValue::Empty)
        } else {
            VbaValue::Empty
        })
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        vars: &mut HashMap<String, VbaValue>,
        host: &mut dyn MacroHost,
    ) -> Result<Flow, VbaError> {
        for s in stmts {
            self.tick()?;
            match s {
                Stmt::Dim { name, .. } => {
                    vars.entry(name.to_ascii_uppercase()).or_insert(VbaValue::Empty);
                }
                Stmt::AssignVar { name, value } => {
                    let key = name.to_ascii_uppercase();
                    if self.module.option_explicit && !vars.contains_key(&key) {
                        return Err(VbaError::UndeclaredVariable(name.clone()));
                    }
                    let v = self.eval_expr(value, vars, host)?;
                    vars.insert(key, v);
                }
                Stmt::AssignMember { target, property, value } => {
                    let tgt = self.eval_expr(target, vars, host)?;
                    let val = self.eval_expr(value, vars, host)?;
                    let VbaValue::RangeRef { sheet, coord } = tgt else {
                        return Err(VbaError::Runtime("assignment target is not a Range/Cell".into()));
                    };
                    self.record_write()?;
                    let prop = property.to_ascii_uppercase();
                    if prop == "FORMULA" {
                        host.write_cell_formula(sheet, coord, &val.as_text())
                            .map_err(VbaError::Runtime)?;
                    } else if prop == "VALUE" || prop == "VALUE2" {
                        host.write_cell_value(sheet, coord, val.to_cell_value())
                            .map_err(VbaError::Runtime)?;
                    } else {
                        return Err(VbaError::Runtime(format!("unsupported property '.{property}'")));
                    }
                }
                Stmt::If { branches, else_body } => {
                    let mut matched = false;
                    for (cond, body) in branches {
                        if self.eval_expr(cond, vars, host)?.as_bool() {
                            matched = true;
                            let f = self.exec_block(body, vars, host)?;
                            if f != Flow::None {
                                return Ok(f);
                            }
                            break;
                        }
                    }
                    if !matched {
                        let f = self.exec_block(else_body, vars, host)?;
                        if f != Flow::None {
                            return Ok(f);
                        }
                    }
                }
                Stmt::For { var, start, end, step, body } => {
                    let key = var.to_ascii_uppercase();
                    if self.module.option_explicit && !vars.contains_key(&key) {
                        return Err(VbaError::UndeclaredVariable(var.clone()));
                    }
                    let mut cur = self.eval_expr(start, vars, host)?.as_number();
                    let limit = self.eval_expr(end, vars, host)?.as_number();
                    let st = match step {
                        Some(se) => self.eval_expr(se, vars, host)?.as_number(),
                        None => 1.0,
                    };
                    if st == 0.0 {
                        return Err(VbaError::Runtime("For Step cannot be 0".into()));
                    }
                    while (st > 0.0 && cur <= limit) || (st < 0.0 && cur >= limit) {
                        self.tick()?;
                        vars.insert(key.clone(), VbaValue::Number(cur));
                        match self.exec_block(body, vars, host)? {
                            Flow::ExitLoop => break,
                            Flow::ExitProc => return Ok(Flow::ExitProc),
                            Flow::None => {}
                        }
                        cur += st;
                    }
                }
                Stmt::DoWhile { cond, body } => {
                    while self.eval_expr(cond, vars, host)?.as_bool() {
                        self.tick()?;
                        match self.exec_block(body, vars, host)? {
                            Flow::ExitLoop => break,
                            Flow::ExitProc => return Ok(Flow::ExitProc),
                            Flow::None => {}
                        }
                    }
                }
                Stmt::ExitLoop => return Ok(Flow::ExitLoop),
                Stmt::ExitProc => return Ok(Flow::ExitProc),
                Stmt::ExprStmt(e) => {
                    let _ = self.eval_expr(e, vars, host)?;
                }
            }
        }
        Ok(Flow::None)
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        vars: &mut HashMap<String, VbaValue>,
        host: &mut dyn MacroHost,
    ) -> Result<VbaValue, VbaError> {
        self.tick()?;
        match expr {
            Expr::Number(n) => Ok(VbaValue::Number(*n)),
            Expr::Text(s) => Ok(VbaValue::Text(s.clone())),
            Expr::Bool(b) => Ok(VbaValue::Bool(*b)),
            Expr::Ident(name) => {
                let upper = name.to_ascii_uppercase();
                if BLOCKED_SYMBOLS.contains(&upper.as_str()) {
                    return Err(VbaError::SecurityBlocked(name.clone()));
                }
                if upper == "ACTIVESHEET" || upper == "DEBUG" {
                    return Ok(VbaValue::Text(upper));
                }
                match vars.get(&upper) {
                    Some(v) => Ok(v.clone()),
                    None if self.module.option_explicit => {
                        Err(VbaError::UndeclaredVariable(name.clone()))
                    }
                    None => Ok(VbaValue::Empty),
                }
            }
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr, vars, host)?;
                Ok(match op {
                    UnaryOp::Neg => VbaValue::Number(-v.as_number()),
                    UnaryOp::Not => VbaValue::Bool(!v.as_bool()),
                })
            }
            Expr::Binary { op, left, right } => {
                let l = self.eval_expr(left, vars, host)?;
                let r = self.eval_expr(right, vars, host)?;
                Ok(match op {
                    BinOp::Add => VbaValue::Number(l.as_number() + r.as_number()),
                    BinOp::Sub => VbaValue::Number(l.as_number() - r.as_number()),
                    BinOp::Mul => VbaValue::Number(l.as_number() * r.as_number()),
                    BinOp::Div => {
                        let rv = r.as_number();
                        if rv == 0.0 {
                            return Err(VbaError::DivisionByZero);
                        }
                        VbaValue::Number(l.as_number() / rv)
                    }
                    BinOp::IntDiv => {
                        let rv = r.as_number().trunc();
                        if rv == 0.0 {
                            return Err(VbaError::DivisionByZero);
                        }
                        VbaValue::Number((l.as_number().trunc() / rv).trunc())
                    }
                    BinOp::Mod => {
                        let rv = r.as_number().trunc();
                        if rv == 0.0 {
                            return Err(VbaError::DivisionByZero);
                        }
                        VbaValue::Number(l.as_number().trunc() % rv)
                    }
                    BinOp::Pow => VbaValue::Number(l.as_number().powf(r.as_number())),
                    BinOp::Concat => VbaValue::Text(format!("{}{}", l.as_text(), r.as_text())),
                    BinOp::Eq => match (&l, &r) {
                        (VbaValue::Text(a), VbaValue::Text(b)) => VbaValue::Bool(a == b),
                        _ => VbaValue::Bool(l.as_number() == r.as_number()),
                    },
                    BinOp::Neq => match (&l, &r) {
                        (VbaValue::Text(a), VbaValue::Text(b)) => VbaValue::Bool(a != b),
                        _ => VbaValue::Bool(l.as_number() != r.as_number()),
                    },
                    BinOp::Lt => VbaValue::Bool(l.as_number() < r.as_number()),
                    BinOp::Lte => VbaValue::Bool(l.as_number() <= r.as_number()),
                    BinOp::Gt => VbaValue::Bool(l.as_number() > r.as_number()),
                    BinOp::Gte => VbaValue::Bool(l.as_number() >= r.as_number()),
                    BinOp::And => VbaValue::Bool(l.as_bool() && r.as_bool()),
                    BinOp::Or => VbaValue::Bool(l.as_bool() || r.as_bool()),
                })
            }
            Expr::Member { object, member } => {
                let obj = self.eval_expr(object, vars, host)?;
                let m = member.to_ascii_uppercase();
                match obj {
                    VbaValue::RangeRef { sheet, coord } => match m.as_str() {
                        "VALUE" | "VALUE2" => Ok(VbaValue::from_cell_value(host.read_cell(sheet, coord))),
                        "ROW" => Ok(VbaValue::Number(coord.row.get() as f64)),
                        "COLUMN" => Ok(VbaValue::Number(coord.col.get() as f64)),
                        _ => Err(VbaError::Runtime(format!("unsupported member '.{member}'"))),
                    },
                    _ => Err(VbaError::Runtime(format!("member access '.{member}' on non-object"))),
                }
            }
            Expr::Call { name, args } => {
                if let Some(member) = name.strip_prefix("__member__") {
                    let m_upper = member.to_ascii_uppercase();
                    if m_upper == "CELLS" && args.len() >= 3 {
                        let r = self.eval_expr(&args[1], vars, host)?.as_number() as u32;
                        let c = self.eval_expr(&args[2], vars, host)?.as_number() as u32;
                        let coord = CellCoord::new(r, c)
                            .map_err(|_| VbaError::InvalidRange(format!("R{r}C{c}")))?;
                        return Ok(VbaValue::RangeRef { sheet: host.active_sheet(), coord });
                    }
                    if m_upper == "RANGE" && args.len() >= 2 {
                        let addr = self.eval_expr(&args[1], vars, host)?.as_text();
                        let a1 = parse_a1_ref(&addr)
                            .map_err(|_| VbaError::InvalidRange(addr.clone()))?;
                        return Ok(VbaValue::RangeRef { sheet: host.active_sheet(), coord: a1.coord });
                    }
                    if m_upper == "PRINT" {
                        let mut parts = Vec::new();
                        for a in &args[1..] {
                            parts.push(self.eval_expr(a, vars, host)?.as_text());
                        }
                        host.log(parts.join(" "));
                        return Ok(VbaValue::Empty);
                    }
                    return Err(VbaError::Runtime(format!("unsupported method '.{member}'")));
                }

                let upper = name.to_ascii_uppercase();
                if BLOCKED_SYMBOLS.contains(&upper.as_str()) {
                    return Err(VbaError::SecurityBlocked(name.clone()));
                }

                let mut evaled = Vec::with_capacity(args.len());
                for a in args {
                    evaled.push(self.eval_expr(a, vars, host)?);
                }

                match upper.as_str() {
                    "RANGE" => {
                        let addr = evaled.first().map(VbaValue::as_text).unwrap_or_default();
                        let a1 = parse_a1_ref(&addr)
                            .map_err(|_| VbaError::InvalidRange(addr.clone()))?;
                        Ok(VbaValue::RangeRef { sheet: host.active_sheet(), coord: a1.coord })
                    }
                    "CELLS" => {
                        if evaled.len() < 2 {
                            return Err(VbaError::InvalidRange("Cells requires row, col".into()));
                        }
                        let r = evaled[0].as_number() as u32;
                        let c = evaled[1].as_number() as u32;
                        let coord = CellCoord::new(r, c)
                            .map_err(|_| VbaError::InvalidRange(format!("R{r}C{c}")))?;
                        Ok(VbaValue::RangeRef { sheet: host.active_sheet(), coord })
                    }
                    "MSGBOX" => {
                        let msg = evaled.first().map(VbaValue::as_text).unwrap_or_default();
                        host.log(msg);
                        Ok(VbaValue::Number(1.0)) // vbOK
                    }
                    "LEN" => Ok(VbaValue::Number(
                        evaled.first().map(|v| v.as_text().chars().count()).unwrap_or(0) as f64,
                    )),
                    "UCASE" => Ok(VbaValue::Text(
                        evaled.first().map(|v| v.as_text().to_uppercase()).unwrap_or_default(),
                    )),
                    "LCASE" => Ok(VbaValue::Text(
                        evaled.first().map(|v| v.as_text().to_lowercase()).unwrap_or_default(),
                    )),
                    "TRIM" => Ok(VbaValue::Text(
                        evaled.first().map(|v| v.as_text().trim().to_owned()).unwrap_or_default(),
                    )),
                    "LEFT" => {
                        let s = evaled.first().map(VbaValue::as_text).unwrap_or_default();
                        let n = evaled.get(1).map(VbaValue::as_number).unwrap_or(1.0).max(0.0) as usize;
                        Ok(VbaValue::Text(s.chars().take(n).collect()))
                    }
                    "RIGHT" => {
                        let s = evaled.first().map(VbaValue::as_text).unwrap_or_default();
                        let n = evaled.get(1).map(VbaValue::as_number).unwrap_or(1.0).max(0.0) as usize;
                        let chars: Vec<char> = s.chars().collect();
                        let start = chars.len().saturating_sub(n);
                        Ok(VbaValue::Text(chars[start..].iter().collect()))
                    }
                    "MID" => {
                        let s = evaled.first().map(VbaValue::as_text).unwrap_or_default();
                        let start = evaled.get(1).map(VbaValue::as_number).unwrap_or(1.0).max(1.0) as usize - 1;
                        let n = evaled.get(2).map(VbaValue::as_number).unwrap_or(s.len() as f64).max(0.0) as usize;
                        Ok(VbaValue::Text(s.chars().skip(start).take(n).collect()))
                    }
                    "ABS" => Ok(VbaValue::Number(evaled.first().map(VbaValue::as_number).unwrap_or(0.0).abs())),
                    "INT" => Ok(VbaValue::Number(evaled.first().map(VbaValue::as_number).unwrap_or(0.0).floor())),
                    "SQR" => {
                        let x = evaled.first().map(VbaValue::as_number).unwrap_or(0.0);
                        if x < 0.0 {
                            return Err(VbaError::Runtime("Sqr of negative number".into()));
                        }
                        Ok(VbaValue::Number(x.sqrt()))
                    }
                    "CSTR" => Ok(VbaValue::Text(evaled.first().map(VbaValue::as_text).unwrap_or_default())),
                    "CDBL" => Ok(VbaValue::Number(evaled.first().map(VbaValue::as_number).unwrap_or(0.0))),
                    "CLNG" => Ok(VbaValue::Number(evaled.first().map(VbaValue::as_number).unwrap_or(0.0).round())),
                    _ => self.call_proc(name, &evaled, host),
                }
            }
        }
    }
}
