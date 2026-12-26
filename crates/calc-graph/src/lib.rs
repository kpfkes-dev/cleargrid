#![forbid(unsafe_code)]

//! ClearGrid `calc-graph`: dependency DAG, iterative wave eval, cycles, volatility, spill.

pub mod eval;
pub mod graph;

pub use eval::{
    broadcast_get, broadcast_shape, eval_expr, eval_standalone_formula, EvalContext,
    FunctionHandler, MAX_ARRAY_CELLS,
};
pub use graph::{
    heatmap_to_json, CalcConfig, CalcEngine, CalcReport, CellKey, CellMetrics, VOLATILE_FUNCTIONS,
};
