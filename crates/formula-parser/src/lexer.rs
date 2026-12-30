#![forbid(unsafe_code)]

use engine_core::{parse_error_code, CellError};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Number(f64),
    Text(String),
    Error(CellError),
    Ident(String),
    QuotedSheet(String),
    StructuredSpec(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Colon,
    Bang,
    At,
    Hash,
    Percent,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Amp,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub preceded_by_space: bool,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();

    while i < bytes.len() {
        let ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let had_space = i > ws_start;
        if i >= bytes.len() {
            break;
        }

        let b = bytes[i];
        let kind = match b {
            b'(' => {
                i += 1;
                TokenKind::LParen
            }
            b')' => {
                i += 1;
                TokenKind::RParen
            }
            b'{' => {
                i += 1;
                TokenKind::LBrace
            }
            b'}' => {
                i += 1;
                TokenKind::RBrace
            }
            b',' => {
                i += 1;
                TokenKind::Comma
            }
            b';' => {
                i += 1;
                TokenKind::Semi
            }
            b':' => {
                i += 1;
                TokenKind::Colon
            }
            b'!' => {
                i += 1;
                TokenKind::Bang
            }
            b'@' => {
                i += 1;
                TokenKind::At
            }
            b'%' => {
                i += 1;
                TokenKind::Percent
            }
            b'+' => {
                i += 1;
                TokenKind::Plus
            }
            b'-' => {
                i += 1;
                TokenKind::Minus
            }
            b'*' => {
                i += 1;
                TokenKind::Star
            }
            b'/' => {
                i += 1;
                TokenKind::Slash
            }
            b'^' => {
                i += 1;
                TokenKind::Caret
            }
            b'&' => {
                i += 1;
                TokenKind::Amp
            }
            b'=' => {
                i += 1;
                TokenKind::Eq
            }
            b'<' => {
                if bytes.get(i + 1) == Some(&b'>') {
                    i += 2;
                    TokenKind::Ne
                } else if bytes.get(i + 1) == Some(&b'=') {
                    i += 2;
                    TokenKind::Le
                } else {
                    i += 1;
                    TokenKind::Lt
                }
            }
            b'>' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    i += 2;
                    TokenKind::Ge
                } else {
                    i += 1;
                    TokenKind::Gt
                }
            }
            b'"' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        if bytes.get(i + 1) == Some(&b'"') {
                            s.push('"');
                            i += 2;
                        } else {
                            i += 1;
                            closed = true;
                            break;
                        }
                    } else {
                        let ch = input[i..].chars().next().ok_or("invalid utf8")?;
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
                if !closed {
                    return Err("unterminated string literal".to_owned());
                }
                TokenKind::Text(s)
            }
            b'\'' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'\'' {
                        if bytes.get(i + 1) == Some(&b'\'') {
                            s.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            closed = true;
                            break;
                        }
                    } else {
                        let ch = input[i..].chars().next().ok_or("invalid utf8")?;
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
                if !closed {
                    return Err("unterminated quoted sheet name".to_owned());
                }
                TokenKind::QuotedSheet(s)
            }
            b'[' => {
                let start = i;
                let mut depth = 0usize;
                while i < bytes.len() {
                    if bytes[i] == b'[' {
                        depth += 1;
                    } else if bytes[i] == b']' {
                        depth -= 1;
                        i += 1;
                        if depth == 0 {
                            break;
                        }
                        continue;
                    }
                    i += 1;
                }
                if depth != 0 {
                    return Err("unterminated structured reference".to_owned());
                }
                TokenKind::StructuredSpec(input[start..i].to_owned())
            }
            b'#' => {
                // Distinguish error literals (#DIV/0!, #N/A, ...) from spill postfix `#`.
                if let Some((err, consumed)) = try_read_error_literal(&input[i..]) {
                    i += consumed;
                    TokenKind::Error(err)
                } else {
                    i += 1;
                    TokenKind::Hash
                }
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut saw_dot = b == b'.';
                i += 1;
                while i < bytes.len() {
                    let c = bytes[i];
                    if c.is_ascii_digit() {
                        i += 1;
                    } else if c == b'.' && !saw_dot {
                        saw_dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let e_pos = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let exp_digits = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == exp_digits {
                        i = e_pos;
                    }
                }
                let raw = &input[start..i];
                let val = raw
                    .parse::<f64>()
                    .map_err(|_| format!("invalid number literal: {raw}"))?;
                TokenKind::Number(val)
            }
            b'$' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'\\' => {
                let start = i;
                while i < bytes.len() {
                    let ch = match input[i..].chars().next() {
                        Some(ch) => ch,
                        None => break,
                    };
                    let is_start = i == start;
                    let allowed = if is_start {
                        ch == '$' || ch == '_' || ch == '\\' || ch.is_alphabetic()
                    } else {
                        ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == '\\' || ch == '$'
                    };
                    if allowed {
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                TokenKind::Ident(input[start..i].to_owned())
            }
            _ => {
                let ch = match input[i..].chars().next() {
                    Some(ch) => ch,
                    None => break,
                };
                if ch.is_alphabetic() {
                    let start = i;
                    while i < bytes.len() {
                        let c = match input[i..].chars().next() {
                            Some(c) => c,
                            None => break,
                        };
                        let allowed = c.is_alphanumeric()
                            || c == '_'
                            || c == '.'
                            || c == '\\'
                            || c == '$';
                        if allowed {
                            i += c.len_utf8();
                        } else {
                            break;
                        }
                    }
                    TokenKind::Ident(input[start..i].to_owned())
                } else {
                    return Err(format!(
                        "unexpected character: '{}'",
                        input[i..].chars().next().unwrap_or('?')
                    ));
                }
            }
        };

        tokens.push(Token {
            kind,
            preceded_by_space: had_space,
        });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        preceded_by_space: false,
    });
    Ok(tokens)
}

fn try_read_error_literal(s: &str) -> Option<(CellError, usize)> {
    const CANDIDATES: &[&str] = &[
        "#DIV/0!",
        "#VALUE!",
        "#SPILL!",
        "#NAME?",
        "#NULL!",
        "#CALC!",
        "#REF!",
        "#NUM!",
        "#N/A",
    ];
    for cand in CANDIDATES {
        if s.len() >= cand.len() && s[..cand.len()].eq_ignore_ascii_case(cand)
            && let Some(err) = parse_error_code(cand) {
                return Some((err, cand.len()));
            }
    }
    None
}
