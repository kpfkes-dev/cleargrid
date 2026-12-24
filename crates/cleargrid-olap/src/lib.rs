#![forbid(unsafe_code)]

//! ClearGrid `cleargrid-olap`: Arrow-layout columnar store, DAX evaluator, and Excel `CUBE*` functions.

pub mod columnar;
pub mod cube;
pub mod dax;

pub use columnar::{ColumnData, ColumnarTable, DataType, OlapError};
pub use cube::{cube_member, cube_ranked_member, cube_set_count, cube_value};
pub use dax::{eval_dax, FilterCond, OlapModel, Relationship};
