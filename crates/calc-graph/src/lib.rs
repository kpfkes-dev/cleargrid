#![forbid(unsafe_code)]

//! ClearGrid `calc-graph`: dependency DAG, iterative wave eval, cycles, volatility, spill.

pub mod eval;
pub mod graph;

pub use eval::{
    broadcast_get, broadcast_shape, eval_arg_expr, eval_expr, eval_standalone_formula,
    parse_whole_col_ref, parse_whole_row_ref, EvalContext, FunctionHandler, MAX_ARRAY_CELLS,
};
pub use graph::{
    heatmap_to_json, CalcConfig, CalcEngine, CalcReport, CellKey, CellMetrics, VOLATILE_FUNCTIONS,
};
