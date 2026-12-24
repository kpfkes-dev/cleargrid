# ClearGrid — Honest Excel / ECMA-376 Parity Audit

Date: `2026-12-24`  
Baseline commit track: Phase 1 complete (`508` unique functions, `628/628` oracle contract vectors across 14 modules, `0 mismatches`).

## 1. Verification Tiers (No Self-Deception)

| Tier | What It Actually Means | Status |
|---|---|---|
| **A. Contract Oracle (`tools/oracle_diff.py`)** | Automated JSON-RPC execution via `cleargrid-cli` against `contracts/<module>.json` (strict type, error code, epsilon, and 2D array comparison). | **628/628 vectors passing, 0 mismatches** across 14 modules (`functions-core`: 114 vectors including direct JSON arrays for `MMULT`, `MINVERSE`, `LINEST`, `GROUPBY`, `PIVOTBY`, `MAP`, `SCAN`, `BYROW`, `BYCOL`, `MAKEARRAY`). |
| **B. Rust Conformance / Unit Tests (`cargo test --workspace`)** | Verified directly in Rust against ECMA-376 / IEEE-754 / textbook identities inside `crates/*/tests/conformance_*.rs`. | **All passing (`0 failed; 0 ignored`)**. |
| **C. Live Microsoft Excel / LibreOffice Calc Diff** | Automated side-by-side execution against a real `soffice` or `EXCEL.EXE` binary on identical `.xlsx` fixtures. | **NOT YET RUN.** `oracle_diff.py` currently ran in contract-only mode because neither Excel COM nor LibreOffice headless was executed in this environment. |
| **D. Intentionally Sandboxed Offline** | Network/external import functions that fail closed with `#CALC!` instead of making outbound network requests. | `WEBSERVICE`, `IMPORTCSV`, `IMPORTTEXT`, `IMPORTHTML`, `IMPORTXML`, `IMPORTRANGE`. |

## 2. Phase 1 Hardening Closed in This Pass

1. **Exact `DAYS360` (ECMA-376 §18.17.7.80):** Replaced approximation with exact US (NASD) `30U/360` and European `30E/360` calendar math (leap years, end-of-Feb rules, slot 60, 31st-day rules, `#NUM!` on negative serials).
2. **Exact Coupon Schedule (`basis` 0–4):** `COUPPCD`, `COUPNCD`, `COUPNUM`, `COUPDAYBS`, `COUPDAYS`, `COUPDAYSNC` now walk backwards from maturity using real Gregorian month stepping with EOM preservation. Tested at **0-day tolerance (`eps = 0.0`)**.
3. **Consistent `year_frac` Error Propagation:** Removed `.unwrap_or(0.0)` error swallowing. `year_frac` returns `Result<f64, CellError>` and propagates `#NUM!` for negative serials and invalid `basis` (`< 0` or `> 4`).
4. **Native JSON 2D Arrays in `cleargrid-cli`:** `eval_fn` and `eval_expr` serialize `CellValue::Array` to `{"type":"array","value":[[...],[...]]}`. `oracle_diff.py` compares 2D arrays element-wise with numeric epsilon. Direct vectors replace `INDEX(...)` workarounds.
5. **Real Higher-Order `LAMBDA` Closures:** `MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`, `MAKEARRAY` execute real `LAMBDA(...)` bodies over elements/rows/columns/indices via `rewrite_let_lambda` (with brace-aware `split_top_level_args`). Calling them without a lambda returns `#CALC!`.
6. **Live Sheet Context in `calc-graph`:** Added `current_cell()` and `get_cell_formula()` to `EvalContext`; implemented `ROW`, `COLUMN`, `ISREF`, `ISFORMULA`, `FORMULATEXT`, `INDIRECT`, `OFFSET` directly in `eval_expr`.
7. **Real Runtime Clock & RNG:** `NOW`, `TODAY`, `RAND`, `RANDBETWEEN`, `RANDARRAY` now use real system time and a thread-local xorshift64* PRNG by default. Deterministic values are active only when `CLEARGRID_DETERMINISTIC=1` or `set_deterministic_mode(true)` is set (tests/oracle).

## 3. Function Category Coverage & Honest Gaps

| Category | Verification Level | Honest Remaining Limitations |
|---|---|---|
| Math, Trig, Core Stats | A + B (`oracle_diff.py` + conformance) | Not yet cross-checked against live Excel on extreme floating-point tails (>1e15). |
| Logical, Text, Info | A + B | `CELL`, `INFO` return static minimal metadata outside a live UI host. |
| Date & Time (`DAYS360`, `COUP*`, `YEARFRAC`) | A + B (0-day tolerance on `DAYS360`/`COUP*`) | `DATEDIF` still uses simplified average year/month lengths (`365.25`/`30.4375`) rather than exact calendar Y/M/YM/YD/MD edge cases. `WEEKNUM` ignores optional `return_type`. `NETWORKDAYS`/`WORKDAY` ignore optional holiday range and weekend mask. |
| Financial (`PRICE`, `YIELD`, `DURATION`, `XIRR`, `XNPV`, `DISC`, `TBILLEQ`, `AMOR*`, `VDB`, `RATE`) | A + B | `ODDF*`/`ODDL*` alias regular bond pricing/yield rather than odd first/last stub-period formulas. `ACCRINT` uses simple `par * rate * year_frac(issue, settle, basis)` without `calc_method` stub handling. `AMORDEGRC` uses fixed coefficient `2.0` instead of life-tiered coefficients (`1.0`/`1.5`/`2.0`/`2.5`). |
| Statistical Distributions & Regression (`T.*`, `CHISQ.*`, `F.*`, `BETA.*`, `GAMMA.*`, `LINEST`, `FORECAST`) | A + B | `LINEST`/`LOGEST` return `[slope, intercept]` only (no optional `stats=TRUE` 5-row diagnostics matrix or multi-variable `X` OLS). `CONFIDENCE.T` uses Cornish-Fisher approximation rather than exact `T.INV.2T`. |
| Engineering (`BESSELY`, `BESSELK`, `IM*`, `BIN2*`/`OCT2*`/`DEC2*`/`HEX2*`) | A + B | `BESSELY`/`BESSELK` use non-integer limit `nu = n + 1e-6` (accurate ~1e-3..1e-5 for moderate `x`; not asymptotic expansion for very large `x`). |
| Dynamic Arrays & Lambdas (`MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`, `MAKEARRAY`, `LET`, `LAMBDA`, `GROUPBY`, `PIVOTBY`) | A + B (direct JSON arrays) | `rewrite_let_lambda` is lexical text rewriting, not a first-class AST closure value (so returning an unapplied lambda or passing a lambda stored in a named cell is not yet supported). |
| Sheet Context (`ROW`, `COLUMN`, `ISREF`, `ISFORMULA`, `FORMULATEXT`, `OFFSET`, `INDIRECT`) | B (`calc-graph` `LiveCtx` test) | Not yet exposed via `cleargrid-cli` JSON-RPC workbook fixture op; `OFFSET` with negative height/width returns `#REF!`. |
| XML / Network (`FILTERXML`, `WEBSERVICE`, `IMPORT*`) | A + B | `FILTERXML` supports simple `//tag` leaf extraction only (not full XPath 1.0 predicates/axes). Network functions intentionally fail closed with `#CALC!`. |

## 4. Stub & Error-Swallowing Audit

Command run across `crates/functions-core/src/{date_fin_eng,extended_pack4,extended_pack5}.rs`:
- `todo!`: **0**
- `unimplemented!`: **0**
- `unwrap_or(0.0)` in `days360` / `year_frac` / coupon math: **0** (remaining occurrences are optional argument defaults such as omitted `basis = 0`, `fv = 0`, `sec = 0`, `min = 0`).

## 5. What Still Needs Live Excel / LibreOffice Verification

Before claiming 100% real-world Excel parity:
1. Run `tools/oracle_diff.py --libreoffice` (or an Excel COM harness on Windows) on a shared `.xlsx` suite covering all 508 functions.
2. Tighten `DATEDIF`, `WEEKNUM`, `NETWORKDAYS`/`WORKDAY` holidays, `ODDF*`/`ODDL*`, `AMORDEGRC` tiered coefficients, and `LINEST(..., TRUE, TRUE)` 5-row diagnostics.
3. Replace `rewrite_let_lambda` string rewriting with first-class AST closures inside `calc-graph`.
