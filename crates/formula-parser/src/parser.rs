#![forbid(unsafe_code)]

use engine_core::{parse_a1_ref, CellError};

use crate::ast::{BinaryOp, Expr, SheetPrefix, UnaryOp};
use crate::lexer::{tokenize, Token, TokenKind};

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
    let mut p = Parser { tokens, pos: 0 };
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
}

impl Parser {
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
        let mut left = self.parse_concat()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Eq => BinaryOp::Eq,
                TokenKind::Ne => BinaryOp::Ne,
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Le => BinaryOp::Le,
                TokenKind::Ge => BinaryOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_concat()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_concat(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_add()?;
        while matches!(self.peek().kind, TokenKind::Amp) {
            self.bump();
            let right = self.parse_add()?;
            left = Expr::Binary {
                op: BinaryOp::Concat,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_pow()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                _ => break,
            };
            self.bump();
            let right = self.parse_pow()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_pow(&mut self) -> Result<Expr, ParseError> {
        // Unary and percent bind tighter than `^` for spreadsheet parity (`-2^2 == (-2)^2`).
        let mut left = self.parse_percent()?;
        while matches!(self.peek().kind, TokenKind::Caret) {
            self.bump();
            let right = self.parse_percent()?;
            left = Expr::Binary {
                op: BinaryOp::Pow,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_percent(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_unary()?;
        while matches!(self.peek().kind, TokenKind::Percent) {
            self.bump();
            expr = Expr::Unary {
                op: UnaryOp::Percent,
                expr: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek().kind {
            TokenKind::Plus => {
                self.bump();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Plus,
                    expr: Box::new(expr),
                })
            }
            TokenKind::Minus => {
                self.bump();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                })
            }
            TokenKind::At => {
                self.bump();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::ImplicitIntersect,
                    expr: Box::new(expr),
                })
            }
            _ => self.parse_intersect(),
        }
    }

    fn parse_intersect(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_range()?;
        while self.peek().preceded_by_space && can_start_ref_operand(&self.peek().kind) {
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

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.peek().kind.clone() {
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
            TokenKind::StructuredSpec(spec) => {
                // External workbook reference prefix: `[1]Sheet1!A1` or `[book.xlsx]Sheet1!A1`.
                if matches!(self.peek_at(1).kind, TokenKind::Ident(_))
                    && (matches!(self.peek_at(2).kind, TokenKind::Bang)
                        || (matches!(self.peek_at(2).kind, TokenKind::Colon)
                            && matches!(self.peek_at(4).kind, TokenKind::Bang)))
                {
                    self.bump();
                    let sheet_ident = match self.bump().kind {
                        TokenKind::Ident(s) => s,
                        _ => unreachable!(),
                    };
                    let prefix = self.parse_sheet_prefix_tail(format!("{spec}{sheet_ident}"))?;
                    return self.parse_sheet_target(prefix);
                }
                self.bump();
                Ok(Expr::StructuredRef {
                    table: None,
                    specifier: spec,
                })
            }
            TokenKind::LBrace => self.parse_array_literal(),
            TokenKind::LParen => {
                self.bump();
                let mut expr = self.parse_comparison()?;
                while matches!(self.peek().kind, TokenKind::Comma) {
                    self.bump();
                    let right = self.parse_comparison()?;
                    expr = Expr::Binary {
                        op: BinaryOp::Union,
                        left: Box::new(expr),
                        right: Box::new(right),
                    };
                }
                if !matches!(self.peek().kind, TokenKind::RParen) {
                    return Err(ParseError::Syntax("expected ')'".to_owned()));
                }
                self.bump();
                Ok(expr)
            }
            TokenKind::QuotedSheet(sheet_name) => {
                self.bump();
                let prefix = self.parse_sheet_prefix_tail(sheet_name)?;
                self.parse_sheet_target(prefix)
            }
            TokenKind::Ident(ident) => {
                // Sheet prefix (`Sheet1!A1`) or 3D sheet span (`Sheet1:Sheet3!A1:B2`).
                if matches!(self.peek_at(1).kind, TokenKind::Bang)
                    || (matches!(self.peek_at(1).kind, TokenKind::Colon)
                        && matches!(self.peek_at(3).kind, TokenKind::Bang))
                {
                    self.bump();
                    let prefix = self.parse_sheet_prefix_tail(ident)?;
                    return self.parse_sheet_target(prefix);
                }

                // Function call (`SUM(...)`).
                if matches!(self.peek_at(1).kind, TokenKind::LParen) {
                    self.bump();
                    self.bump(); // '('
                    let mut args = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        loop {
                            if matches!(self.peek().kind, TokenKind::Comma | TokenKind::RParen) {
                                args.push(Expr::Missing);
                            } else {
                                args.push(self.parse_comparison()?);
                            }
                            if matches!(self.peek().kind, TokenKind::Comma) {
                                self.bump();
                                continue;
                            }
                            break;
                        }
                    }
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        return Err(ParseError::Syntax("expected ')' in function call".to_owned()));
                    }
                    self.bump();
                    return Ok(Expr::FuncCall {
                        name: ident.to_ascii_uppercase(),
                        args,
                    });
                }

                // Structured reference (`Sales[Amount]`).
                if matches!(self.peek_at(1).kind, TokenKind::StructuredSpec(_)) {
                    self.bump();
                    if let TokenKind::StructuredSpec(specifier) = self.bump().kind {
                        return Ok(Expr::StructuredRef {
                            table: Some(ident),
                            specifier,
                        });
                    }
                }

                self.bump();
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

fn can_start_ref_operand(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_) | TokenKind::QuotedSheet(_) | TokenKind::LParen | TokenKind::StructuredSpec(_)
    )
}
