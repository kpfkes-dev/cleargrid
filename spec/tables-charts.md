# Spec: `tables-charts`

Clean-room specification for spreadsheet structured tables, AutoFilter, Data Validation, Conditional Formatting (`priority` / `stopIfTrue` / `dxf`), Pivot Tables, Slicers, Sparklines, and Chart data series normalization.

## Clean-Room Sources
- Public ECMA-376 Part 1 semantics (`table`, `autoFilter`, `dataValidation`, `conditionalFormatting` with `priority`/`stopIfTrue`/`dxfId`, `pivotTableDefinition`, sparklines, chart value axes).
- Zero proprietary source code, UI copy, or trademarks.
- `#![forbid(unsafe_code)]`, zero stubs, zero panics.

## Core Capabilities

1. **Structured Tables (`TableDef`)**
   - Stores `name`, `start_row`, `end_row`, `headers: Vec<String>`.
   - `column_index(header)` performs case-insensitive lookup.
   - `data_row_count()` excludes the header row.

2. **AutoFilter (`filter_rows`)**
   - Evaluates a `FilterPredicate` (`NumGt`, `NumGe`, `NumLt`, `NumLe`, `NumEq`, `TextEquals`, `TextContains`, `InList`) over row strings and returns matching 0-indexed row positions.

3. **Data Validation (`validate_cell`)**
   - `WholeNumber { min, max }`: rejects non-integers and out-of-range values.
   - `Decimal { min, max }`: checks finite numeric bounds.
   - `List(items)`: exact case-sensitive membership check (or trimmed match).
   - `TextLength { min, max }`: checks Unicode scalar char count bounds.

4. **Conditional Formatting (`CondRule`, `eval_cond_rules`)**
   - Rules sorted ascending by `priority` (1 = highest precedence).
   - If a rule matches, its `dxf_id` is appended to the result; if `stop_if_true == true`, evaluation halts immediately.
   - Predicates: `GreaterThan(f64)`, `LessThan(f64)`, `Between(f64, f64)`, `EqualText(String)`.

5. **Pivot Aggregation (`pivot_aggregate`)**
   - Groups `(group_key, numeric_value)` records in deterministic `BTreeMap` order.
   - Aggregation ops: `Sum`, `Count`, `Average`, `Min`, `Max`.

6. **Slicer (`Slicer`)**
   - Tracks selected categorical keys; empty selection means "all allowed" (or explicit toggle).

7. **Sparklines (`sparkline_normalize`)**
   - Normalizes a numeric series into `[0.0, 1.0]`. Constant series maps every point to `0.5`.

8. **Chart Value Axis (`chart_axis_bounds`)**
   - Computes `(axis_min, axis_max)` with non-zero span guard (`min == max` expands to `(v - 1.0, v + 1.0)`).
