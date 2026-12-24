#![forbid(unsafe_code)]

//! Line-oriented recursive-descent parser for a clean-room `[MS-VBAL]` subset.

use crate::ast::{BinOp, Expr, Module, Procedure, Stmt, UnaryOp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    UnexpectedToken { line: usize, msg: String },
    UnexpectedEof { msg: String },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedToken { line, msg } => write!(f, "line {line}: {msg}"),
            Self::UnexpectedEof { msg } => write!(f, "unexpected EOF: {msg}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Number(f64),
    Text(String),
    Ident(String),
    LParen,
    RParen,
    Comma,
    Dot,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    Plus,
    Minus,
    Star,
    Slash,
    Backslash,
    Caret,
    Amp,
}

fn tokenize_line(line: &str, line_no: usize) -> Result<Vec<Tok>, ParseError> {
    let mut out = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // Single-quote comment runs to end of line
        if ch == '\'' {
            break;
        }
        if ch == '"' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        s.push('"');
                        i += 2;
                    } else {
                        i += 1;
                        closed = true;
                        break;
                    }
                } else {
                    s.push(chars[i]);
                    i += 1;
                }
            }
            if !closed {
                return Err(ParseError::UnexpectedToken {
                    line: line_no,
                    msg: "unterminated string literal".into(),
                });
            }
            out.push(Tok::Text(s));
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))
        {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_s: String = chars[start..i].iter().collect();
            let n = num_s.parse::<f64>().map_err(|_| ParseError::UnexpectedToken {
                line: line_no,
                msg: format!("invalid number literal '{num_s}'"),
            })?;
            out.push(Tok::Number(n));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let id: String = chars[start..i].iter().collect();
            if id.eq_ignore_ascii_case("REM") && out.is_empty() {
                break;
            }
            out.push(Tok::Ident(id));
            continue;
        }
        match ch {
            '(' => { out.push(Tok::LParen); i += 1; }
            ')' => { out.push(Tok::RParen); i += 1; }
            ',' => { out.push(Tok::Comma); i += 1; }
            '.' => { out.push(Tok::Dot); i += 1; }
            '=' => { out.push(Tok::Eq); i += 1; }
            '+' => { out.push(Tok::Plus); i += 1; }
            '-' => { out.push(Tok::Minus); i += 1; }
            '*' => { out.push(Tok::Star); i += 1; }
            '/' => { out.push(Tok::Slash); i += 1; }
            '\\' => { out.push(Tok::Backslash); i += 1; }
            '^' => { out.push(Tok::Caret); i += 1; }
            '&' => { out.push(Tok::Amp); i += 1; }
            '<' => {
                if chars.get(i + 1) == Some(&'=') {
                    out.push(Tok::Lte);
                    i += 2;
                } else if chars.get(i + 1) == Some(&'>') {
                    out.push(Tok::Neq);
                    i += 2;
                } else {
                    out.push(Tok::Lt);
                    i += 1;
                }
            }
            '>' => {
                if chars.get(i + 1) == Some(&'=') {
                    out.push(Tok::Gte);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            other => {
                return Err(ParseError::UnexpectedToken {
                    line: line_no,
                    msg: format!("unexpected character '{other}'"),
                });
            }
        }
    }
    Ok(out)
}

/// Parses a VBA module source string into a [`Module`] AST.
pub fn parse_module(source: &str) -> Result<Module, ParseError> {
    let mut lines: Vec<(usize, Vec<Tok>)> = Vec::new();
    for (idx, raw) in source.lines().enumerate() {
        let toks = tokenize_line(raw, idx + 1)?;
        if !toks.is_empty() {
            lines.push((idx + 1, toks));
        }
    }
    let mut option_explicit = false;
    let mut procedures = Vec::new();
    let mut cur = 0usize;

    while cur < lines.len() {
        let (line_no, ref toks) = lines[cur];
        if is_kw(toks.first(), "OPTION") && is_kw(toks.get(1), "EXPLICIT") {
            option_explicit = true;
            cur += 1;
            continue;
        }
        let is_func = is_kw(toks.first(), "FUNCTION");
        let is_sub = is_kw(toks.first(), "SUB");
        if is_sub || is_func {
            let (name, params) = parse_proc_header(toks, line_no)?;
            cur += 1;
            let end_kw = if is_func { "FUNCTION" } else { "SUB" };
            let mut body = Vec::new();
            let mut closed = false;
            while cur < lines.len() {
                let (_, ref t) = lines[cur];
                if is_kw(t.first(), "END") && is_kw(t.get(1), end_kw) {
                    cur += 1;
                    closed = true;
                    break;
                }
                body.push(parse_stmt(&lines, &mut cur)?);
            }
            if !closed {
                return Err(ParseError::UnexpectedEof {
                    msg: format!("missing End {end_kw} for '{name}'"),
                });
            }
            procedures.push(Procedure {
                name,
                is_function: is_func,
                params,
                body,
            });
            continue;
        }
        return Err(ParseError::UnexpectedToken {
            line: line_no,
            msg: "expected Option Explicit, Sub, or Function".into(),
        });
    }

    Ok(Module {
        option_explicit,
        procedures,
    })
}

fn is_kw(tok: Option<&Tok>, kw: &str) -> bool {
    matches!(tok, Some(Tok::Ident(s)) if s.eq_ignore_ascii_case(kw))
}

fn parse_proc_header(toks: &[Tok], line_no: usize) -> Result<(String, Vec<String>), ParseError> {
    let Some(Tok::Ident(name)) = toks.get(1) else {
        return Err(ParseError::UnexpectedToken {
            line: line_no,
            msg: "expected procedure name".into(),
        });
    };
    let mut params = Vec::new();
    if let Some(Tok::LParen) = toks.get(2) {
        let mut p = 3;
        while p < toks.len() && toks[p] != Tok::RParen {
            if is_kw(toks.get(p), "BYVAL") || is_kw(toks.get(p), "BYREF") {
                p += 1;
            }
            let Some(Tok::Ident(pname)) = toks.get(p) else {
                return Err(ParseError::UnexpectedToken {
                    line: line_no,
                    msg: "expected parameter name".into(),
                });
            };
            params.push(pname.clone());
            p += 1;
            if is_kw(toks.get(p), "AS") {
                p += 2; // skip type name
            }
            if toks.get(p) == Some(&Tok::Comma) {
                p += 1;
            }
        }
    }
    Ok((name.clone(), params))
}

fn parse_stmt(lines: &[(usize, Vec<Tok>)], cur: &mut usize) -> Result<Stmt, ParseError> {
    let (line_no, toks) = &lines[*cur];
    if is_kw(toks.first(), "DIM") {
        let Some(Tok::Ident(name)) = toks.get(1) else {
            return Err(ParseError::UnexpectedToken {
                line: *line_no,
                msg: "expected variable name after Dim".into(),
            });
        };
        let type_name = if is_kw(toks.get(2), "AS") {
            match toks.get(3) {
                Some(Tok::Ident(tn)) => Some(tn.clone()),
                _ => None,
            }
        } else {
            None
        };
        *cur += 1;
        return Ok(Stmt::Dim {
            name: name.clone(),
            type_name,
        });
    }
    if is_kw(toks.first(), "EXIT") {
        let kind = toks.get(1);
        *cur += 1;
        if is_kw(kind, "SUB") || is_kw(kind, "FUNCTION") {
            return Ok(Stmt::ExitProc);
        }
        return Ok(Stmt::ExitLoop);
    }
    if is_kw(toks.first(), "IF") {
        return parse_if(lines, cur);
    }
    if is_kw(toks.first(), "FOR") {
        return parse_for(lines, cur);
    }
    if is_kw(toks.first(), "DO") && is_kw(toks.get(1), "WHILE") {
        return parse_do_while(lines, cur);
    }
    if is_kw(toks.first(), "CALL") {
        let mut ep = ExprParser::new(&toks[1..], *line_no);
        let expr = ep.parse_expr()?;
        *cur += 1;
        return Ok(Stmt::ExprStmt(expr));
    }

    let start_slice = if is_kw(toks.first(), "SET") { &toks[1..] } else { toks.as_slice() };

    // Look for top-level '=' assignment (depth 0)
    let mut depth = 0i32;
    let mut eq_idx = None;
    for (idx, t) in start_slice.iter().enumerate() {
        match t {
            Tok::LParen => depth += 1,
            Tok::RParen => depth -= 1,
            Tok::Eq if depth == 0 => {
                eq_idx = Some(idx);
                break;
            }
            _ => {}
        }
    }
    if let Some(ei) = eq_idx {
        let lhs_toks = &start_slice[..ei];
        let rhs_toks = &start_slice[ei + 1..];
        let mut lhs_p = ExprParser::new(lhs_toks, *line_no);
        let lhs = lhs_p.parse_expr()?;
        let mut rhs_p = ExprParser::new(rhs_toks, *line_no);
        let rhs = rhs_p.parse_expr()?;
        *cur += 1;
        return match lhs {
            Expr::Ident(name) => Ok(Stmt::AssignVar { name, value: rhs }),
            Expr::Member { object, member } => Ok(Stmt::AssignMember {
                target: *object,
                property: member,
                value: rhs,
            }),
            _ => Err(ParseError::UnexpectedToken {
                line: *line_no,
                msg: "invalid assignment target".into(),
            }),
        };
    }

    // Bare procedure call without parentheses: e.g., MsgBox "hi"
    if let Some(Tok::Ident(name)) = start_slice.first() {
        if start_slice.len() > 1 && start_slice.get(1) != Some(&Tok::LParen) && start_slice.get(1) != Some(&Tok::Dot) {
            let mut args = Vec::new();
            let mut p = 1;
            while p < start_slice.len() {
                let mut end = p;
                let mut d = 0i32;
                while end < start_slice.len() {
                    match start_slice[end] {
                        Tok::LParen => d += 1,
                        Tok::RParen => d -= 1,
                        Tok::Comma if d == 0 => break,
                        _ => {}
                    }
                    end += 1;
                }
                let mut ap = ExprParser::new(&start_slice[p..end], *line_no);
                args.push(ap.parse_expr()?);
                p = end + 1;
            }
            *cur += 1;
            return Ok(Stmt::ExprStmt(Expr::Call {
                name: name.clone(),
                args,
            }));
        }
    }

    let mut ep = ExprParser::new(start_slice, *line_no);
    let expr = ep.parse_expr()?;
    *cur += 1;
    Ok(Stmt::ExprStmt(expr))
}

fn parse_if(lines: &[(usize, Vec<Tok>)], cur: &mut usize) -> Result<Stmt, ParseError> {
    let (line_no, toks) = &lines[*cur];
    let then_pos = toks
        .iter()
        .position(|t| is_kw(Some(t), "THEN"))
        .ok_or_else(|| ParseError::UnexpectedToken {
            line: *line_no,
            msg: "expected Then after If condition".into(),
        })?;
    let mut cp = ExprParser::new(&toks[1..then_pos], *line_no);
    let cond = cp.parse_expr()?;
    let mut branches = Vec::new();
    let mut cur_cond = cond;
    let mut cur_body = Vec::new();
    let mut else_body = Vec::new();
    let mut in_else = false;
    *cur += 1;

    // Single-line `If cond Then stmt`
    if then_pos + 1 < toks.len() {
        let mut ep = ExprParser::new(&toks[then_pos + 1..], *line_no);
        let expr_line = vec![(*line_no, toks[then_pos + 1..].to_vec())];
        let mut c0 = 0;
        let _ = &mut ep;
        cur_body.push(parse_stmt(&expr_line, &mut c0)?);
        branches.push((cur_cond, cur_body));
        return Ok(Stmt::If {
            branches,
            else_body,
        });
    }

    let mut closed = false;
    while *cur < lines.len() {
        let (ln, ref t) = lines[*cur];
        if is_kw(t.first(), "END") && is_kw(t.get(1), "IF") {
            *cur += 1;
            closed = true;
            break;
        }
        if is_kw(t.first(), "ELSEIF") {
            branches.push((cur_cond, std::mem::take(&mut cur_body)));
            let tp = t
                .iter()
                .position(|tk| is_kw(Some(tk), "THEN"))
                .ok_or_else(|| ParseError::UnexpectedToken {
                    line: ln,
                    msg: "expected Then after ElseIf condition".into(),
                })?;
            let mut ep = ExprParser::new(&t[1..tp], ln);
            cur_cond = ep.parse_expr()?;
            *cur += 1;
            continue;
        }
        if is_kw(t.first(), "ELSE") {
            branches.push((cur_cond, std::mem::take(&mut cur_body)));
            cur_cond = Expr::Bool(false);
            in_else = true;
            *cur += 1;
            continue;
        }
        let stmt = parse_stmt(lines, cur)?;
        if in_else {
            else_body.push(stmt);
        } else {
            cur_body.push(stmt);
        }
    }
    if !in_else {
        branches.push((cur_cond, cur_body));
    }
    if !closed {
        return Err(ParseError::UnexpectedEof {
            msg: "missing End If".into(),
        });
    }
    Ok(Stmt::If {
        branches,
        else_body,
    })
}

fn parse_for(lines: &[(usize, Vec<Tok>)], cur: &mut usize) -> Result<Stmt, ParseError> {
    let (line_no, toks) = &lines[*cur];
    let Some(Tok::Ident(var)) = toks.get(1) else {
        return Err(ParseError::UnexpectedToken {
            line: *line_no,
            msg: "expected loop variable after For".into(),
        });
    };
    if toks.get(2) != Some(&Tok::Eq) {
        return Err(ParseError::UnexpectedToken {
            line: *line_no,
            msg: "expected '=' in For header".into(),
        });
    }
    let to_pos = toks
        .iter()
        .position(|t| is_kw(Some(t), "TO"))
        .ok_or_else(|| ParseError::UnexpectedToken {
            line: *line_no,
            msg: "expected To in For header".into(),
        })?;
    let step_pos = toks.iter().position(|t| is_kw(Some(t), "STEP"));
    let start = ExprParser::new(&toks[3..to_pos], *line_no).parse_expr()?;
    let end_slice = match step_pos {
        Some(sp) => &toks[to_pos + 1..sp],
        None => &toks[to_pos + 1..],
    };
    let end = ExprParser::new(end_slice, *line_no).parse_expr()?;
    let step = match step_pos {
        Some(sp) => Some(ExprParser::new(&toks[sp + 1..], *line_no).parse_expr()?),
        None => None,
    };
    *cur += 1;
    let mut body = Vec::new();
    let mut closed = false;
    while *cur < lines.len() {
        let (_, ref t) = lines[*cur];
        if is_kw(t.first(), "NEXT") {
            *cur += 1;
            closed = true;
            break;
        }
        body.push(parse_stmt(lines, cur)?);
    }
    if !closed {
        return Err(ParseError::UnexpectedEof {
            msg: "missing Next for For loop".into(),
        });
    }
    Ok(Stmt::For {
        var: var.clone(),
        start,
        end,
        step,
        body,
    })
}

fn parse_do_while(lines: &[(usize, Vec<Tok>)], cur: &mut usize) -> Result<Stmt, ParseError> {
    let (line_no, toks) = &lines[*cur];
    let cond = ExprParser::new(&toks[2..], *line_no).parse_expr()?;
    *cur += 1;
    let mut body = Vec::new();
    let mut closed = false;
    while *cur < lines.len() {
        let (_, ref t) = lines[*cur];
        if is_kw(t.first(), "LOOP") {
            *cur += 1;
            closed = true;
            break;
        }
        body.push(parse_stmt(lines, cur)?);
    }
    if !closed {
        return Err(ParseError::UnexpectedEof {
            msg: "missing Loop for Do While".into(),
        });
    }
    Ok(Stmt::DoWhile { cond, body })
}

struct ExprParser<'a> {
    toks: &'a [Tok],
    pos: usize,
    line: usize,
}

impl<'a> ExprParser<'a> {
    fn new(toks: &'a [Tok], line: usize) -> Self {
        Self { toks, pos: 0, line }
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_and()?;
        while is_kw(self.peek(), "OR") {
            self.pos += 1;
            let rhs = self.parse_and()?;
            lhs = Expr::Binary { op: BinOp::Or, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_not()?;
        while is_kw(self.peek(), "AND") {
            self.pos += 1;
            let rhs = self.parse_not()?;
            lhs = Expr::Binary { op: BinOp::And, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_not(&mut self) -> Result<Expr, ParseError> {
        if is_kw(self.peek(), "NOT") {
            self.pos += 1;
            let e = self.parse_not()?;
            return Ok(Expr::Unary { op: UnaryOp::Not, expr: Box::new(e) });
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_concat()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Eq) => BinOp::Eq,
                Some(Tok::Neq) => BinOp::Neq,
                Some(Tok::Lt) => BinOp::Lt,
                Some(Tok::Lte) => BinOp::Lte,
                Some(Tok::Gt) => BinOp::Gt,
                Some(Tok::Gte) => BinOp::Gte,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_concat()?;
            lhs = Expr::Binary { op, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_concat(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_add()?;
        while self.peek() == Some(&Tok::Amp) {
            self.pos += 1;
            let rhs = self.parse_add()?;
            lhs = Expr::Binary { op: BinOp::Concat, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_mod()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_mod()?;
            lhs = Expr::Binary { op, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_mod(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_intdiv()?;
        while is_kw(self.peek(), "MOD") {
            self.pos += 1;
            let rhs = self.parse_intdiv()?;
            lhs = Expr::Binary { op: BinOp::Mod, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_intdiv(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_mul()?;
        while self.peek() == Some(&Tok::Backslash) {
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary { op: BinOp::IntDiv, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => BinOp::Mul,
                Some(Tok::Slash) => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary { op, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.peek() == Some(&Tok::Minus) {
            self.pos += 1;
            let e = self.parse_unary()?;
            return Ok(Expr::Unary { op: UnaryOp::Neg, expr: Box::new(e) });
        }
        if self.peek() == Some(&Tok::Plus) {
            self.pos += 1;
            return self.parse_unary();
        }
        self.parse_pow()
    }

    fn parse_pow(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_postfix()?;
        if self.peek() == Some(&Tok::Caret) {
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary { op: BinOp::Pow, left: Box::new(lhs), right: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.peek() == Some(&Tok::Dot) {
                self.pos += 1;
                let Some(Tok::Ident(member)) = self.peek().cloned() else {
                    return Err(ParseError::UnexpectedToken {
                        line: self.line,
                        msg: "expected member name after '.'".into(),
                    });
                };
                self.pos += 1;
                if self.peek() == Some(&Tok::LParen) {
                    let args = self.parse_arg_list()?;
                    expr = Expr::Call {
                        name: format!("__member__{member}"),
                        args: std::iter::once(expr).chain(args).collect(),
                    };
                } else {
                    expr = Expr::Member {
                        object: Box::new(expr),
                        member,
                    };
                }
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, ParseError> {
        self.pos += 1; // skip '('
        let mut args = Vec::new();
        while self.peek() != Some(&Tok::RParen) {
            if self.peek().is_none() {
                return Err(ParseError::UnexpectedEof {
                    msg: "unclosed '('".into(),
                });
            }
            args.push(self.parse_expr()?);
            if self.peek() == Some(&Tok::Comma) {
                self.pos += 1;
            }
        }
        self.pos += 1; // skip ')'
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.peek().cloned() {
            Some(Tok::Number(n)) => { self.pos += 1; Ok(Expr::Number(n)) }
            Some(Tok::Text(s)) => { self.pos += 1; Ok(Expr::Text(s)) }
            Some(Tok::LParen) => {
                self.pos += 1;
                let e = self.parse_expr()?;
                if self.peek() != Some(&Tok::RParen) {
                    return Err(ParseError::UnexpectedToken {
                        line: self.line,
                        msg: "expected ')'".into(),
                    });
                }
                self.pos += 1;
                Ok(e)
            }
            Some(Tok::Ident(id)) => {
                self.pos += 1;
                if id.eq_ignore_ascii_case("TRUE") {
                    return Ok(Expr::Bool(true));
                }
                if id.eq_ignore_ascii_case("FALSE") {
                    return Ok(Expr::Bool(false));
                }
                if self.peek() == Some(&Tok::LParen) {
                    let args = self.parse_arg_list()?;
                    Ok(Expr::Call { name: id, args })
                } else {
                    Ok(Expr::Ident(id))
                }
            }
            other => Err(ParseError::UnexpectedToken {
                line: self.line,
                msg: format!("unexpected token in expression: {other:?}"),
            }),
        }
    }
}
