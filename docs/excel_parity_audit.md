# ClearGrid — Honest Excel / ECMA-376 Parity Audit

Date: `2026-12-24`  
Baseline: **Phase 1 + Phase 2 complete**, **502 unique functions** in `functions-core`, **`628/628` contract oracle vectors**, **live `EXCEL.EXE` v16.0 build 20625.0 COM differential sweep**.

## 1. Verification Tiers (No Self-Deception)

| Tier | What It Actually Means | Status |
|---|---|---|
| **A. Contract Oracle (`tools/oracle_diff.py`)** | Automated JSON-RPC execution via `cleargrid-cli` against `contracts/<module>.json` (strict type, error code, epsilon, and 2D array comparison). | **628/628 vectors passing, 0 mismatches** across 14 modules. |
| **B. Rust Conformance / Unit Tests (`cargo test --workspace`)** | Verified directly in Rust against ECMA-376 / IEEE-754 / textbook identities inside `crates/*/tests/conformance_*.rs`. | **All passing (`0 failed; 0 ignored`)**. |
| **C. Live Microsoft Excel COM Sweep (`tools/excel_com_sweep.py`)** | Automated side-by-side execution in real `EXCEL.EXE` v16.0 build 20625.0 (`Formula2` + `CalculateFull()`) vs `target/release/cleargrid-cli.exe` on **524 formulas covering all 502 functions**. | **455 / 472 evaluated cases MATCH (`96.4%`)**, **433 unique functions ALL MATCH**, **17 mismatches**, **27 `EXCEL_UNSUPPORTED` / inline-array COM rejections**, **14 `REQUIRES_SHEET_CTX`**, **6 `SANDBOX_OFFLINE`**, **5 `NONDETERMINISTIC`**. |
| **D. Intentionally Sandboxed Offline** | Network/external import functions that fail closed with `#CALC!` instead of making outbound network requests. | `WEBSERVICE`, `IMPORTCSV`, `IMPORTTEXT`, `IMPORTHTML`, `IMPORTXML`, `IMPORTRANGE`. |

## 2. Live `EXCEL.EXE` Sweep Breakdown (Before → After Fixes)

Initial live sweep (`tools/excel_com_sweep.py`) exposed **61 mismatches** (`411 MATCH`, `390` unique fns ALL MATCH).  
After fixing real calculation bugs in `extended_pack4.rs`, `extended_pack5.rs`, `lookup_array.rs`, `extended.rs`, and `extended_pack2.rs`:

- **Matched cases:** `411` → **`455`** (+44)
- **Mismatched cases:** `61` → **`17`** (−44)
- **Unique functions ALL MATCH:** `390` → **`433`** (+43)

### Real Bugs Caught & Fixed in This Sweep
1. **`CEILING.MATH` / `FLOOR.MATH`:** Fixed inverted `mode` sign rule for negative numbers.
2. **`DATEVALUE`:** Replaced buggy `(153 * adj_m + 8) / 5` formula (off by 32 days) with `civil_to_serial_1900`.
3. **`DATEDIF` (`MD`, `YD`):** Replaced average `365.25`/`30.4375` approximation with exact Gregorian calendar logic.
4. **`WEEKNUM`:** Replaced `doy % 365 / 7` with exact Jan-1 weekday formula supporting `return_type` 1, 2, 11–17.
5. **`YEARFRAC` (basis 1):** Fixed leap-year actual/actual denominator (`366` vs `365`) instead of flat `365.25`.
6. **`REPLACEB` / `SEARCHB`:** Implemented missing `REPLACEB` and case-insensitive `SEARCHB`.
7. **`F.DIST`:** Added missing `cumulative = FALSE` PDF branch (previously always returned CDF).
8. **`BETA.DIST` / `BETADIST`:** Split legacy `BETADIST(x, a, b, [A], [B])` from `BETA.DIST(x, a, b, cum, [A], [B])`.
9. **`CHISQ.TEST` / `CHITEST`:** Fixed contingency-table degrees of freedom `(rows - 1) * (cols - 1)`.
10. **`T.TEST` / `TTEST`:** Implemented paired (`type = 1`) and Welch (`type = 3`) modes alongside pooled (`type = 2`).
11. **`PERCENTRANK` / `PERCENTRANK.EXC`:** Fixed 3-decimal truncation and `EXC` `(less + 1) / (n + 1)` formula.
12. **`ERF` / `ERF.PRECISE` / `ERFC` / `ERFC.PRECISE` / `CONFIDENCE` / `CONFIDENCE.NORM`:** Replaced Abramowitz & Stegun `1.5e-7` approximation with high-precision power series + Laplace continued fraction (`< 1e-12`).
13. **`FILTERXML`:** Coerced numeric XML leaf text to `CellValue::Number` (matching Excel).
14. **`DROP` / `TAKE` / `FILTER`:** Preserved 2D matrix shape and optional `columns` argument.
15. **`IM*` comparison:** All 16 `IM*` functions match Excel digits exactly; Windows Ukrainian locale uses `,` instead of `.` as decimal separator.

## 3. Honest Remaining Mismatches (17 Cases)

### A. Real Numerical / Financial Gaps (8)
| Function | Excel v16.0 | ClearGrid | Cause |
|---|---|---|---|
| `AMORDEGRC` | `776` | `720` | Missing life-tiered coefficient (`1.0`/`1.5`/`2.0`/`2.5`) & first-period proration |
| `ODDFPRICE` | `113.597717` | `#NUM!` | Odd first stub-period bond formula not yet implemented |
| `ODDFYIELD` | `0.077246` | `#NUM!` | Odd first stub-period bond formula not yet implemented |
| `ODDLPRICE` | `99.878286` | `1407533.9` | Odd last stub-period bond formula not yet implemented |
| `ODDLYIELD` | `0.045192` | `2.0` | Odd last stub-period bond formula not yet implemented |
| `PRICE` | `94.634362` | `94.547745` | Uses rounded coupon count instead of exact `DSC/E` accrued coupon factor |
| `YIELD` | `0.065000` | `0.064857` | Same `bond_price_calc` stub difference as `PRICE` |
| `BESSELJ(1.9,2)` | `0.329925829` | `0.329925728` | Series truncation / diff `1.01e-7` (barely above `1e-7` tol) |

### B. Host Locale / Formatting / Default Total Differences (8)
- `ARRAYTOTEXT` (`;` vs `,`), `DOLLAR` (`1 234,57 ₴` vs `$1234.57`), `FIXED` (`,` vs `.`), `TEXT` (`"0.00"` rejected on comma-decimal host Excel), `VALUE` (`"123.45"` rejected on comma-decimal host Excel) — all Windows Ukrainian locale differences.
- `BAHTTEXT` — Thai word formatting not implemented (returns `"123"`).
- `GROUPBY` / `PIVOTBY` — Excel appends total row/column (`Итого`) by default (`total_depth = 1`).

### C. Test Harness Artifact (1)
- `AGGREGATE(9,4,{1,2,3,4})` — Excel rejects inline array literals in `AGGREGATE` unless given a cell range.

## 4. `EXCEL_UNSUPPORTED` Bucket (27)
- **Genuinely unsupported in Excel (`#NAME?`):** `FLATTEN` (Google Sheets), `JIS` (East Asian DBCS locale only).
- **COM rejected inline array literal (need real cell-range fixture, NOT Excel bugs):** `AVERAGEIF`, `AVERAGEIFS`, `COUNTBLANK`, `COUNTIF`, `COUNTIFS`, `MAXIFS`, `MINIFS`, `RANK`, `RANK.AVG`, `RANK.EQ`, `SUBTOTAL`, `SUMIF`, `SUMIFS`, `DAVERAGE`, `DCOUNT`, `DCOUNTA`, `DGET`, `DMAX`, `DMIN`, `DPRODUCT`, `DSTDEV`, `DSTDEVP`, `DSUM`, `DVAR`, `DVARP`.

## 5. Next Steps Before Claiming Full Bond/Range Parity
1. Implement exact ECMA-376 `DSC/E` coupon-fraction pricing in `PRICE`/`YIELD`, stub-period formulas in `ODDF*`/`ODDL*`, and tiered `AMORDEGRC`.
2. Add a real cell-range worksheet tab in `tools/excel_com_sweep.py` for the 25 range-only functions (`SUMIF*`, `COUNTIF*`, `AVERAGEIF*`, `RANK*`, `SUBTOTAL`, `D*`, `AGGREGATE`).
3. Add optional default total row/col to `GROUPBY`/`PIVOTBY`.
