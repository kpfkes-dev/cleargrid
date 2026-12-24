#![forbid(unsafe_code)]

//! ClearGrid `cleargrid-vba`: clean-room `[MS-VBAL]` / `[MS-OVBA]` sandboxed macro VM
//! and Office Scripts host API.
//!
//! Security model: fail-closed by default. External process execution (`Shell`),
//! COM/ActiveX (`CreateObject`, `GetObject`), and raw filesystem access (`Open`, `Kill`)
//! are unconditionally blocked by the VM with [`VbaError::SecurityBlocked`].

pub mod ast;
pub mod ovba;
pub mod parser;
pub mod scripts;
pub mod vm;

pub use ast::{BinOp, Expr, Module, Procedure, Stmt, UnaryOp};
pub use ovba::{decompress_ovba, OvbaError};
pub use parser::{parse_module, ParseError};
pub use scripts::{execute_script_actions, ScriptAction, ScriptError};
pub use vm::{
    ExecutionReport, MacroHost, SandboxPolicy, VbaError, VbaValue, VbaVm, WorkbookHost,
};
