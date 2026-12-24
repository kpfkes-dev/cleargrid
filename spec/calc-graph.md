# Specification: `calc-graph`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.17 Calculation & Dependency Graph, §18.2.2 `calcPr`), IEEE-754, ClearGrid `parity-invariants.md`.

## 1. Purpose
`calc-graph` manages the spreadsheet dependency DAG, incremental dirty invalidation, iterative (stack-safe) topological wave evaluation, circular reference detection, iterative calculation mode, volatile function tracking, and dynamic array spill bounds (`#SPILL!`). It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Dependency Extraction & Graph Structure
- Each formula cell registers a directed edge `precedent -> dependent` for every static cell reference, range reference (expanded/tracked), and sheet-qualified reference present in its AST.
- Replacing or clearing a formula cell removes its old incoming edges before registering new edges (dynamic ref rewiring).
- Setting a precedent cell marks only its transitive dependents dirty (incremental dirty invalidation), never unrelated subtrees.
- Graph exposes `precedents(cell)` and `dependents(cell)` for downstream `auditing-views`.

## 3. Iterative Topological & Wave Evaluation (No Stack Overflow)
- Evaluation MUST be **iterative** (Kahn's algorithm / wave layering by in-degree `0`), never recursive over cell dependencies, so chains of depth `1,000+` (tested at `2,000` depth) evaluate cleanly without stack overflow.
- Cells in the same topological wave are independent of each other (enabling future `rayon` parallel wave scheduling without changing semantics).
- **Diamond eval-once invariant:** In `A1 -> {B1, C1} -> D1`, changing `A1` evaluates each of `B1`, `C1`, and `D1` **exactly once** per recalculation pass (tracked by `eval_count(cell)`).

## 4. Circular References & Iterative Calculation
- Non-iterative mode (default): any cycle among dirty formula cells is detected deterministically and reported via `cycle_cells` and cell error state without hanging or panicking.
- Iterative mode (`iterative: true`, `max_iter: usize`, `max_change: f64`): evaluates strongly connected cycle members up to `max_iter` iterations, stopping early when `max(|new - old|) <= max_change` for all numeric cycle cells.

## 5. Volatility
- Built-in volatile function registry set: `NOW`, `TODAY`, `RAND`, `RANDBETWEEN`, `OFFSET`, `INDIRECT`, `INFO`, `CELL` (ASCII case-insensitive).
- A cell is marked volatile if its AST calls any volatile function directly.
- Calling `recalculate_volatile()` marks all volatile cells and their transitive dependents dirty before running wave evaluation.

## 6. Dynamic Array Spill
- When a formula evaluates to `CellValue::Array { rows, cols, values }`, the anchor cell occupies `(r, c)` and attempts to spill across `r..r+rows`, `c..c+cols`.
- If any target cell outside the anchor `(r, c)` is non-empty (occupied by a user value, another formula, or another spill), the anchor MUST emit `CellValue::Error(CellError::Spill)` (`#SPILL!`) and MUST NOT overwrite the obstructing cell.
- If the spill extends beyond `MAX_ROWS` or `MAX_COLS`, the anchor emits `#SPILL!`.
- When an obstructing cell is cleared, the blocked spill cell is marked dirty and spills cleanly on the next recalculation.
- Updating/clearing a spilled anchor clears its previously owned spill cells.

## 7. Core Expression Evaluator & Error Precedence
- Strict error precedence: if either operand of a binary/unary operator is `CellValue::Error(e)`, propagate `e` immediately (left operand wins for binary ops). Never coerce errors to `0`, `false`, or `""`.
- Numeric coercion for arithmetic (`+`, `-`, `*`, `/`, `^`, unary `+`/`-`, `%`):
  - `Empty` -> `0.0`
  - `Bool(true)` -> `1.0`, `Bool(false)` -> `0.0`
  - `Text(s)` -> parse finite `f64` after trimming; otherwise `#VALUE!`
- Division by `0.0` -> `#DIV/0!`.
- `0^0` -> `1.0` (spreadsheet parity).
- `-2^2` -> `(-2)^2 = 4.0`.
- `NaN` / `±Infinity` from arithmetic (e.g., `(-1)^0.5`, `10^400`) -> `#NUM!`.
- `-0.0` normalized to `+0.0`; subnormal underflows flushed to `+0.0`.
- String concatenation `&`: `Empty` -> `""`, `Bool` -> `"TRUE"`/`"FALSE"`, `Number` -> canonical decimal string.
- Comparisons (`=`, `<>`, `<`, `>`, `<=`, `>=`):
  - Text comparison is ASCII case-insensitive (`"abc" = "ABC"` -> `TRUE`).
  - Type ordering when comparing mismatched types: `Number < Text < Bool` (empty compares as `0`/`""`/`FALSE` against the other operand's type).
- Unknown function calls return `#NAME?` unless handled by a registered function callback.
- Unresolved bare names return `#NAME?`.
