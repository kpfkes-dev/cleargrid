#![forbid(unsafe_code)]

//! ClearGrid `formula-parser`: lexer, AST, precedence, `@`, array literals, structured refs.

pub mod ast;
pub mod lexer;
pub mod parser;

pub use ast::{BinaryOp, Expr, SheetPrefix, UnaryOp};
pub use parser::{parse_formula, ParseError, MAX_PARSE_DEPTH};
