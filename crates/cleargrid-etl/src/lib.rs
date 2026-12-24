#![forbid(unsafe_code)]

//! ClearGrid `cleargrid-etl`: lazy Power Query M ETL engine.

pub mod m_lang;
pub mod pipeline;
pub mod table;

pub use m_lang::{eval_m_query, MError};
pub use pipeline::{AggFn, EtlError, JoinKind, Predicate, QueryPlan, RowExpr, Step};
pub use table::DataTable;
