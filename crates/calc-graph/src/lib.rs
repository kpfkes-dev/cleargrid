#![forbid(unsafe_code)]

//! ClearGrid `calc-graph`: dependency DAG, iterative wave eval, cycles, volatility, spill.

pub mod eval;
pub mod graph;

pub use eval::{eval_expr, eval_standalone_formula, EvalContext, FunctionHandler};
pub use graph::{CalcConfig, CalcEngine, CalcReport, CellKey, VOLATILE_FUNCTIONS};
