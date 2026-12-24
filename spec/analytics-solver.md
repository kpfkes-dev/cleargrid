# Spec: `analytics-solver`

Public-standard numerical analysis, optimization, what-if modeling, and descriptive statistics engine.

## Clean-Room Sources
- Public numerical methods: secant method with bisection fallback (root finding), ordinary least squares (OLS), Pearson product-moment correlation, sample moments.
- Public optimization theory: Dantzig Simplex algorithm (standard form maximize $c^T x$ subject to $Ax \le b$, $x \ge 0$, $b \ge 0$).
- Zero proprietary code, UI copy, or decompiled logic.
- `#![forbid(unsafe_code)]`, zero stubs, zero panics on degenerate inputs.

## Core Capabilities

1. **Goal Seek (`goal_seek`)**
   - Given scalar objective $f(x)$, `target`, initial guess `x0`, tolerance `tol` (default `1e-7`), and `max_iters` (default `100`):
   - Solves $g(x) = f(x) - \text{target} = 0$ via damped secant / finite-difference Newton with bracketed bisection fallback.
   - Returns `Err(SolverError::NoConvergence)` on flat/constant functions, non-finite values, or unbracketed divergence (mapped to `#NUM!` at oracle boundary).

2. **Data Tables (`data_table_1d`, `data_table_2d`)**
   - 1-way table: evaluates $f(x)$ over an ordered slice of row/column inputs.
   - 2-way table: evaluates $f(x, y)$ over a Cartesian grid of row inputs $\times$ column inputs.

3. **Scenario Manager (`Scenario`, `ScenarioManager`)**
   - Stores named sets of `(variable_name, value)` overrides.
   - Evaluates a caller-provided model function across all registered scenarios and produces a summary table.

4. **Linear Program Solver (`solve_lp_simplex`)**
   - Solves standard-form linear programs:
     - Maximize $c^T x$ (or minimize by negating $c$).
     - Subject to $A x \le b$, $x \ge 0$, with $b \ge 0$.
   - Uses tableau Simplex with Bland's rule tie-breaking to prevent cycling.
   - Detects `Unbounded` and `Infeasible` (negative RHS without Phase-I feasibility) cleanly.
   - Iteration limit guard prevents non-termination.

5. **Analysis ToolPak (`descriptive_stats`, `pearson_correlation`, `linear_regression`, `histogram`, `moving_average`, `exponential_smoothing`, `variance_ratio`)**
   - `descriptive_stats`: `count`, `sum`, `mean`, `median`, `min`, `max`, `range`, `sample_variance`, `sample_std_dev`. Requires `count >= 1` (`sample_variance` / `sample_std_dev` require `count >= 2`, otherwise `None` / `#DIV/0!`).
   - `pearson_correlation`: sample Pearson $r \in [-1, 1]$. Zero variance or mismatched/short lengths return `Err(SolverError::DivByZero)` / `InvalidInput`.
   - `linear_regression`: simple OLS returning `slope`, `intercept`, `r_squared`.
   - `histogram`: inclusive upper-bound bins `(x <= bin[i])` plus trailing overflow bucket `"More"`.
   - `moving_average`: unweighted trailing window of size `period` (`1 <= period <= data.len()`).
   - `exponential_smoothing`: single exponential smoothing series $F_0 = A_0$, $F_t = \alpha A_t + (1 - \alpha) F_{t-1}$ for $t \ge 1$ and $\alpha \in [0, 1]$.
   - `variance_ratio`: F-ratio $s_1^2 / s_2^2$ (errors if either sample has `< 2` points or $s_2^2 = 0$).

## Error Mapping
- Non-finite outputs, divergence, infeasible/unbounded LP, invalid parameters: explicit `SolverError` variants mapped cleanly to spreadsheet error codes (`#NUM!`, `#DIV/0!`, `#VALUE!`) or explicit solver status tokens (`UNBOUNDED`, `INFEASIBLE`).
