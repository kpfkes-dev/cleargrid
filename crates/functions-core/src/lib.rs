#![forbid(unsafe_code)]

//! ClearGrid `functions-core`: built-in ECMA-376 worksheet function registry.

pub mod date_fin_eng;
pub mod extended;
pub mod extended_pack2;
pub mod extended_pack3;
pub mod extended_pack4;
pub mod extended_pack5;
pub mod helpers;
pub mod logic_text_info;
pub mod lookup_array;
pub mod math_stats;

use calc_graph::{eval_expr, EvalContext, FunctionHandler};
use engine_core::{CellCoord, CellError, CellValue};
use formula_parser::parse_formula;

/// Built-in core function dispatcher implementing `calc_graph::FunctionHandler`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CoreFunctions;

impl FunctionHandler for CoreFunctions {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        let upper = name.to_ascii_uppercase();
        math_stats::dispatch(&upper, args)
            .or_else(|| logic_text_info::dispatch(&upper, args))
            .or_else(|| date_fin_eng::dispatch(&upper, args))
            .or_else(|| lookup_array::dispatch(&upper, args))
            .or_else(|| extended::dispatch(&upper, args))
            .or_else(|| extended_pack2::dispatch(&upper, args))
            .or_else(|| extended_pack3::dispatch(&upper, args))
            .or_else(|| extended_pack4::dispatch(&upper, args))
            .or_else(|| extended_pack5::dispatch(&upper, args))
    }

    fn eval_special_formula(
        &self,
        formula: &str,
        eval_sub: &dyn Fn(&str) -> CellValue,
    ) -> Option<CellValue> {
        let rewritten = extended_pack3::rewrite_let_lambda(formula, eval_sub, 0);
        if let Some(v) = extended_pack3::try_eval_let_lambda(&rewritten, eval_sub) {
            return Some(v);
        }
        if rewritten != formula {
            return Some(eval_sub(&rewritten));
        }
        None
    }
}

struct CoreEvalCtx {
    handler: CoreFunctions,
}

impl EvalContext for CoreEvalCtx {
    fn active_sheet(&self) -> usize {
        0
    }
    fn find_sheet(&self, _name: &str) -> Option<usize> {
        None
    }
    fn get_cell(&self, _sheet: usize, _coord: CellCoord) -> CellValue {
        CellValue::Empty
    }
    fn call_function(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.handler.call(name, args)
    }
}

/// Evaluates a standalone formula with all built-in `CoreFunctions` (plus nested `LET`/`LAMBDA` and eta-reduced `GROUPBY`/`PIVOTBY`) enabled.
pub fn eval_with_core_functions(formula: &str) -> CellValue {
    let rewritten = extended_pack3::rewrite_let_lambda(formula, &eval_with_core_functions_plain, 0);
    eval_with_core_functions_plain(&rewritten)
}

fn eval_with_core_functions_plain(formula: &str) -> CellValue {
    if let Some(v) = extended_pack3::try_eval_let_lambda(formula, &eval_with_core_functions_plain) {
        return v;
    }
    let ctx = CoreEvalCtx {
        handler: CoreFunctions,
    };
    match parse_formula(formula) {
        Ok(expr) => eval_expr(&expr, &ctx),
        Err(_) => CellValue::Error(CellError::Value),
    }
}
