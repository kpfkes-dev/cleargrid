#![forbid(unsafe_code)]

use engine_core::{parse_a1_ref, CellError};

use crate::ast::{BinaryOp, Expr, SheetPrefix, UnaryOp};
use crate::lexer::{tokenize, Token, TokenKind};

/// Maximum allowed nesting depth for parenthesized expressions, function calls,
/// and unary operator chains.
/// Kept at 128 (2× Excel's 64-level function nesting limit) so even unoptimized
/// debug builds on Windows' 2 MB thread stack reject deeply nested input cleanly.
pub const MAX_PARSE_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Syntax(String),
    InvalidRef(CellError),
}

pub fn parse_formula(input: &str) -> Result<Expr, ParseError> {
    let trimmed = input.trim();
    let body = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if body.is_empty() {
        return Err(ParseError::Empty);
    }
    let tokens = tokenize(body).map_err(ParseError::Syntax)?;
    let mut p = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    let expr = p.parse_comparison()?;
    if !matches!(p.peek().kind, TokenKind::Eof) {
        return Err(ParseError::Syntax(format!(
            "unexpected trailing token: {:?}",
            p.peek().kind
        )));
    }
    Ok(expr)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn enter_depth(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            return Err(ParseError::Syntax(format!(
                "formula nesting exceeds maximum depth of {MAX_PARSE_DEPTH}"
            )));
        }
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn bump(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_prec(1)
    }

    fn parse_binary_prec(&mut self, min_prec: u8) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary_or_postfix()?;
        loop {
            let (op, prec) = match self.peek().kind {
                TokenKind::Eq => (BinaryOp::Eq, 1),
                TokenKind::Ne => (BinaryOp::Ne, 1),
                TokenKind::Lt => (BinaryOp::Lt, 1),
                TokenKind::Gt => (BinaryOp::Gt, 1),
                TokenKind::Le => (BinaryOp::Le, 1),
                TokenKind::Ge => (BinaryOp::Ge, 1),
                TokenKind::Amp => (BinaryOp::Concat, 2),
                TokenKind::Plus => (BinaryOp::Add, 3),
                TokenKind::Minus => (BinaryOp::Sub, 3),
                TokenKind::Star => (BinaryOp::Mul, 4),
                TokenKind::Slash => (BinaryOp::Div, 4),
                TokenKind::Caret => (BinaryOp::Pow, 5),
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.bump();
            let right = self.parse_binary_prec(prec + 1)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary_or_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_unary()?;
        let mut count = 0usize;
        while matches!(self.peek().kind, TokenKind::Percent) {
            self.bump();
            if let Err(err) = self.enter_depth() {
                for _ in 0..count {
                    self.leave_depth();
                }
                return Err(err);
            }
            count += 1;
            expr = Expr::Unary {
                op: UnaryOp::Percent,
                expr: Box::new(expr),
            };
        }
        for _ in 0..count {
            self.leave_depth();
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let mut ops = Vec::new();
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => UnaryOp::Plus,
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::At => UnaryOp::ImplicitIntersect,
                _ => break,
            };
            self.bump();
            self.enter_depth()?;
            ops.push(op);
        }
        let mut expr = match self.parse_intersect() {
            Ok(e) => e,
            Err(err) => {
                for _ in ops {
                    self.leave_depth();
                }
                return Err(err);
            }
        };
        for op in ops.into_iter().rev() {
            self.leave_depth();
            expr = Expr::Unary {
                op,
                expr: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_intersect(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_range()?;
        while self.peek().preceded_by_space
            && can_start_ref_operand(&self.peek().kind, &self.peek_at(1).kind)
        {
            let right = self.parse_range()?;
            left = Expr::Binary {
                op: BinaryOp::Intersect,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_range(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_postfix_spill()?;
        while matches!(self.peek().kind, TokenKind::Colon) {
            self.bump();
            let right = self.parse_postfix_spill()?;
            left = Expr::Binary {
                op: BinaryOp::Range,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_postfix_spill(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek().kind, TokenKind::Hash) {
            self.bump();
            expr = Expr::Unary {
                op: UnaryOp::Spill,
                expr: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_paren_expr(&mut self) -> Result<Expr, ParseError> {
        self.bump(); // '('
        self.enter_depth()?;
        let mut expr = match self.parse_comparison() {
            Ok(e) => e,
            Err(err) => {
                self.leave_depth();
                return Err(err);
            }
        };
        while matches!(self.peek().kind, TokenKind::Comma) {
            self.bump();
            let right = match self.parse_comparison() {
                Ok(r) => r,
                Err(err) => {
                    self.leave_depth();
                    return Err(err);
                }
            };
            expr = Expr::Binary {
                op: BinaryOp::Union,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        if !matches!(self.peek().kind, TokenKind::RParen) {
            self.leave_depth();
            return Err(ParseError::Syntax("expected ')'".to_owned()));
        }
        self.bump();
        self.leave_depth();
        Ok(expr)
    }

    fn parse_func_call(&mut self, name: String) -> Result<Expr, ParseError> {
        self.bump(); // '('
        self.enter_depth()?;
        let mut args = Vec::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                if matches!(self.peek().kind, TokenKind::Comma | TokenKind::RParen) {
                    args.push(Expr::Missing);
                } else {
                    match self.parse_comparison() {
                        Ok(arg) => args.push(arg),
                        Err(err) => {
                            self.leave_depth();
                            return Err(err);
                        }
                    }
                }
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.bump();
                    continue;
                }
                break;
            }
        }
        if !matches!(self.peek().kind, TokenKind::RParen) {
            self.leave_depth();
            return Err(ParseError::Syntax("expected ')' in function call".to_owned()));
        }
        self.bump();
        self.leave_depth();
        Ok(Expr::FuncCall {
            name: name.to_ascii_uppercase(),
            args,
        })
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match &self.peek().kind {
            TokenKind::Number(n) => {
                let n = *n;
                self.bump();
                Ok(Expr::Number(n))
            }
            TokenKind::Text(_) => match self.bump().kind {
                TokenKind::Text(s) => Ok(Expr::Text(s)),
                _ => unreachable!(),
            },
            TokenKind::Error(e) => {
                let e = *e;
                self.bump();
                Ok(Expr::Error(e))
            }
            TokenKind::StructuredSpec(_) => {
                // External workbook reference prefix: `[1]Sheet1!A1` or `[book.xlsx]Sheet1!A1`.
                let is_ext_sheet = matches!(self.peek_at(1).kind, TokenKind::Ident(_))
                    && (matches!(self.peek_at(2).kind, TokenKind::Bang)
                        || (matches!(self.peek_at(2).kind, TokenKind::Colon)
                            && matches!(self.peek_at(4).kind, TokenKind::Bang)));
                let spec = match self.bump().kind {
                    TokenKind::StructuredSpec(s) => s,
                    _ => unreachable!(),
                };
                if is_ext_sheet {
                    let sheet_ident = match self.bump().kind {
                        TokenKind::Ident(s) => s,
                        _ => unreachable!(),
                    };
                    let prefix = self.parse_sheet_prefix_tail(format!("{spec}{sheet_ident}"))?;
                    return self.parse_sheet_target(prefix);
                }
                Ok(Expr::StructuredRef {
                    table: None,
                    specifier: spec,
                })
            }
            TokenKind::LBrace => self.parse_array_literal(),
            TokenKind::LParen => self.parse_paren_expr(),
            TokenKind::QuotedSheet(_) => {
                let sheet_name = match self.bump().kind {
                    TokenKind::QuotedSheet(s) => s,
                    _ => unreachable!(),
                };
                let prefix = self.parse_sheet_prefix_tail(sheet_name)?;
                self.parse_sheet_target(prefix)
            }
            TokenKind::Ident(_) => {
                let is_sheet = matches!(self.peek_at(1).kind, TokenKind::Bang)
                    || (matches!(self.peek_at(1).kind, TokenKind::Colon)
                        && matches!(self.peek_at(3).kind, TokenKind::Bang));
                let is_call = matches!(self.peek_at(1).kind, TokenKind::LParen);
                let is_structured = matches!(self.peek_at(1).kind, TokenKind::StructuredSpec(_));
                let ident = match self.bump().kind {
                    TokenKind::Ident(s) => s,
                    _ => unreachable!(),
                };
                if is_sheet {
                    let prefix = self.parse_sheet_prefix_tail(ident)?;
                    return self.parse_sheet_target(prefix);
                }
                if is_call {
                    return self.parse_func_call(ident);
                }
                if is_structured
                    && let TokenKind::StructuredSpec(specifier) = self.bump().kind {
                        return Ok(Expr::StructuredRef {
                            table: Some(ident),
                            specifier,
                        });
                    }
                if ident.eq_ignore_ascii_case("TRUE") {
                    Ok(Expr::Bool(true))
                } else if ident.eq_ignore_ascii_case("FALSE") {
                    Ok(Expr::Bool(false))
                } else if let Ok(cell) = parse_a1_ref(&ident) {
                    Ok(Expr::CellRef { sheet: None, cell })
                } else {
                    Ok(Expr::Name {
                        sheet: None,
                        name: ident,
                    })
                }
            }
            other => Err(ParseError::Syntax(format!(
                "expected expression, found {other:?}"
            ))),
        }
    }

    fn parse_sheet_prefix_tail(&mut self, first: String) -> Result<SheetPrefix, ParseError> {
        if matches!(self.peek().kind, TokenKind::Colon) {
            self.bump();
            let second = match self.bump().kind {
                TokenKind::Ident(s) | TokenKind::QuotedSheet(s) => s,
                other => {
                    return Err(ParseError::Syntax(format!(
                        "expected sheet name after ':', found {other:?}"
                    )))
                }
            };
            if !matches!(self.peek().kind, TokenKind::Bang) {
                return Err(ParseError::Syntax("expected '!' after 3D sheet range".to_owned()));
            }
            self.bump();
            Ok(SheetPrefix::Range3D {
                start: first,
                end: second,
            })
        } else if matches!(self.peek().kind, TokenKind::Bang) {
            self.bump();
            Ok(SheetPrefix::Single(first))
        } else {
            Err(ParseError::Syntax("expected '!' after sheet name".to_owned()))
        }
    }

    fn parse_sheet_target(&mut self, sheet: SheetPrefix) -> Result<Expr, ParseError> {
        match self.bump().kind {
            TokenKind::Ident(ident) => {
                if let Ok(cell) = parse_a1_ref(&ident) {
                    Ok(Expr::CellRef {
                        sheet: Some(sheet),
                        cell,
                    })
                } else {
                    Ok(Expr::Name {
                        sheet: Some(sheet),
                        name: ident,
                    })
                }
            }
            TokenKind::Number(n)
                if is_valid_row_number(n) && matches!(self.peek().kind, TokenKind::Colon) =>
            {
                Ok(Expr::Name {
                    sheet: Some(sheet),
                    name: format!("{}", n as u32),
                })
            }
            TokenKind::Error(e) => Ok(Expr::Error(e)),
            other => Err(ParseError::Syntax(format!(
                "expected cell ref or name after '!', found {other:?}"
            ))),
        }
    }

    fn parse_array_literal(&mut self) -> Result<Expr, ParseError> {
        self.bump(); // '{'
        if matches!(self.peek().kind, TokenKind::RBrace) {
            return Err(ParseError::Syntax("empty array literal".to_owned()));
        }
        let mut rows: Vec<Vec<Expr>> = Vec::new();
        let mut expected_cols: Option<usize> = None;

        loop {
            let mut row = Vec::new();
            loop {
                let elem = self.parse_array_element()?;
                row.push(elem);
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.bump();
                    continue;
                }
                break;
            }
            match expected_cols {
                None => expected_cols = Some(row.len()),
                Some(cols) if cols != row.len() => {
                    return Err(ParseError::Syntax("ragged array literal".to_owned()));
                }
                Some(_) => {}
            }
            rows.push(row);

            if matches!(self.peek().kind, TokenKind::Semi) {
                self.bump();
                continue;
            }
            break;
        }

        if !matches!(self.peek().kind, TokenKind::RBrace) {
            return Err(ParseError::Syntax("expected '}' in array literal".to_owned()));
        }
        self.bump();
        Ok(Expr::Array(rows))
    }

    fn parse_array_element(&mut self) -> Result<Expr, ParseError> {
        match self.peek().kind.clone() {
            TokenKind::Minus => {
                self.bump();
                match self.bump().kind {
                    TokenKind::Number(n) => Ok(Expr::Number(-n)),
                    other => Err(ParseError::Syntax(format!(
                        "expected number after '-' in array literal, found {other:?}"
                    ))),
                }
            }
            TokenKind::Plus => {
                self.bump();
                match self.bump().kind {
                    TokenKind::Number(n) => Ok(Expr::Number(n)),
                    other => Err(ParseError::Syntax(format!(
                        "expected number after '+' in array literal, found {other:?}"
                    ))),
                }
            }
            TokenKind::Number(n) => {
                self.bump();
                Ok(Expr::Number(n))
            }
            TokenKind::Text(s) => {
                self.bump();
                Ok(Expr::Text(s))
            }
            TokenKind::Error(e) => {
                self.bump();
                Ok(Expr::Error(e))
            }
            TokenKind::Ident(ident) => {
                self.bump();
                if ident.eq_ignore_ascii_case("TRUE") {
                    Ok(Expr::Bool(true))
                } else if ident.eq_ignore_ascii_case("FALSE") {
                    Ok(Expr::Bool(false))
                } else {
                    Err(ParseError::Syntax(format!(
                        "invalid identifier in array literal: {ident}"
                    )))
                }
            }
            other => Err(ParseError::Syntax(format!(
                "invalid array literal element: {other:?}"
            ))),
        }
    }
}

fn is_valid_row_number(n: f64) -> bool {
    n.is_finite() && n.fract() == 0.0 && n >= 1.0 && n <= f64::from(engine_core::MAX_ROWS)
}

fn can_start_ref_operand(kind: &TokenKind, next: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::QuotedSheet(_)
            | TokenKind::LParen
            | TokenKind::StructuredSpec(_)
    ) || matches!((kind, next), (TokenKind::Number(n), TokenKind::Colon) if is_valid_row_number(*n))
}
