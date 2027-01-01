# ClearGrid — Honest Excel / ECMA-376 Parity Audit

Date: `2027-01-01` (Wave 4 audit update; synced with [`docs/real_xlsx_corpus_100_report.md`](real_xlsx_corpus_100_report.md))  
Baseline: **`v0.4.3-alpha`**, **505 unique catalog functions** (see stub/partial notes below), **`628/628` contract oracle vectors**, **synthetic + real-world 100-file `.xlsx` corpora**, and **live `EXCEL.EXE` v16.0 build 20625.0 COM differential sweep**.

## 1. Verification Tiers (No Self-Deception)

| Tier | What It Actually Means | Status |
|---|---|---|
| **A. Contract Oracle (`tools/oracle_diff.py`)** | Automated JSON-RPC execution via `cleargrid-cli` against `contracts/<module>.json` (strict type, error code, epsilon, and 2D array comparison). | **628/628 vectors passing, 0 mismatches** across 14 modules (`functions-core`: `114/114`). |
| **B. Rust Conformance / Unit Tests (`cargo test --workspace`)** | Verified directly in Rust against ECMA-376 / IEEE-754 / textbook identities inside `crates/*/tests/conformance_*.rs`. | **All passing** |
| **C. Real-World 100 `.xlsx` Corpus ([`docs/real_xlsx_corpus_100_report.md`](real_xlsx_corpus_100_report.md))** | 100 external `.xlsx` files opened, recalculated, DEFLATE-saved, and reopened in live `EXCEL.EXE`. | **`100/100` open, `0` panics, `99/100` Excel round-trip (`CorruptLoad=0`, P5 baseline), `0` parse errors. Wave 4 re-run vs orig XML cache: `3,524 / 3,979` (`88.56%`, `041`: `1,074 / 1,295` / `82.9%`, `+6` vs P5 `1,068`). Live `EXCEL.EXE` P5 baseline: `3,351 / 3,975` (`84.30%`) excl. vol/loc (`624` real diffs), `3,351 / 3,977` (`84.26%`) strict.** |
| **D. Synthetic 100 `.xlsx` Corpus ([`docs/xlsx_corpus_100_report.md`](xlsx_corpus_100_report.md))** | 100 clean-room generated stress workbooks. | **`100/100` open/save/Excel reopen, `98/100` formula parity (`015`/`016` open), `68/90` strict display match.** |
| **E. Single-Cell Live Excel COM Sweep (`tools/excel_com_sweep.py`, 2026-12-24)** | Side-by-side execution of 524 synthetic single-formula cases covering 502 functions. | **`490 / 497` evaluated cases MATCH (`98.6%`), `7` mismatches** (6 host-locale/formatting + 1 `BESSELJ`), **`2` `EXCEL_UNSUPPORTED`**, **`14` `REQUIRES_SHEET_CTX`**, **`6` `SANDBOX_OFFLINE`**, **`5` `NONDETERMINISTIC`**. *Note: this synthetic sweep did NOT catch the 624 real-world formula diffs found later in Tier C.* |
| **F. Stub, Partial & Offline Functions** | Included in the 505 catalog count, **NOT** full Excel implementations. | **Stubs:** `SHEET` (always `1`), `SHEETS` (always `1`), `AREAS` (always `1`), `INFO` (always `"ClearGrid"`), `CELL` (always `""`), `ASC`/`JIS`/`DBCS`/`BAHTTEXT` (return input unchanged). **Intentionally offline (`#CALC!`):** `WEBSERVICE`, `IMPORTCSV`, `IMPORTTEXT`, `IMPORTHTML`, `IMPORTXML`, `IMPORTRANGE`. |

## 2. Known Real-World Formula & Display Gaps (`624` Diffs in Tier C)

The earlier `2026-12-24` claim of `"0 real ClearGrid numerical bugs"` was premature and is retracted. Real-world corpus testing (`2026-12-29`) surfaced these active gaps:

| File | Result | Root Cause |
|---|---|---|
| `041_poi_FormulaEvalTestData.xlsx` | `1,074 / 1,295` (`82.9%`) vs orig XML cache in Wave 4 (`+6` vs P5 `1,068 / 1,295`; P5 live Excel `1,023 / 1,295` / `79.0%`) | Legacy range-scalar broadcasting mismatch. |
| `044_poi_NumberFormatTests.xlsx` | `109 / 325` (`33.5%`) vs orig XML cache (`0 / 325` vs RU Excel) | `TEXT()` fraction/pattern gaps. |
| `051_umya_functions_2010.xlsx` | `505 / 517` (`97.7%`) vs orig XML cache in Wave 4 (P5 reported `507 / 517` / `98.1%`) | `1e-9`..`1e-12` precision at `ROUND(...,12)` for `NORM.INV`/`NORM.S.INV`/`HYPGEOM.DIST`/`AGGREGATE` `VAR.S`. |
| `038_poi_DateFormatTests.xlsx` | `45 / 45` vs orig XML cache (`26 / 45` vs RU Excel) | Host RU locale `am/pm` millisecond format differences. |
| Synthetic `015` / `016` | `98 / 100` formula parity | `INDIRECT` / `OFFSET` range and blank-reference semantics. |

## 3. Single-Cell COM Sweep Remaining Mismatches (7 Total from `2026-12-24`)

| Case | Excel v16.0 | ClearGrid | Verdict |
|---|---|---|---|
| `BESSELJ(1.9, 2)` | `0.329925828670` | `0.329925727692` | **ClearGrid is exact to 15 digits** (`0.329925727692387`). Excel's legacy `BESSELJ` has a known `1.01e-7` approximation error. Kept exact series in ClearGrid. |
| `ARRAYTOTEXT({1,2;3,4})` | `'1; 2; 3; 4'` | `'1, 2, 3, 4'` | Host Windows Ukrainian locale list separator (`;` vs canonical EN `,`). |
| `DOLLAR(1234.567, 2)` | `'1 234,57 ₴'` | `'$1234.57'` | Host Windows Ukrainian locale currency (`₴` vs canonical EN `$`). |
| `FIXED(1234.567, 2, TRUE)` | `'1234,57'` | `'1234.57'` | Host Windows Ukrainian locale decimal separator (`,` vs canonical EN `.`). |
| `TEXT(1234.5, "0.00")` | `#VALUE!` | `'1234.50'` | Host Excel rejects `.` format string in comma-decimal locale. |
| `VALUE("123.45")` | `#VALUE!` | `123.45` | Host Excel rejects `.` decimal string in comma-decimal locale. |
| `BAHTTEXT(123)` | `'หนึ่งร้อยยี่สิบสามบาทถ้วน'` | `'123'` | Thai currency word formatting not yet implemented (low priority). |

## 4. `EXCEL_UNSUPPORTED` (2 Functions)
- `FLATTEN` — Google Sheets compatibility function (`#NAME?` in Excel).
- `JIS` — East Asian DBCS locale function (`#NAME?` in non-JP Excel).

## 5. Status & Wave 4 Notes
- **Wave 4 formula fixes (`formula-parser`, `calc-graph`):** whole-row references (`1:1`, `$1:$1`, `Sheet1!1:1`, `A:A 1:1`), dynamic array `ROW(A1:A5)` / `COLUMN(A1:C1)`, `ISREF` for named ranges / `INDIRECT(...)` / `OFFSET(...)`, quote-aware `INDIRECT` (no `split_once('!')`, supports whole-row/col, named ranges, structured refs), and explicit `CalcReport::diagnostics` + `CalcEngine::last_cycles()` when circular references exist with `iterative == false`.
- **Real-world `.xlsx` corpus:** P5 live `EXCEL.EXE` parity stands at **`3,351 / 3,975` (`84.30%`, `624` real formula diffs)** excl. vol/loc (`3,351 / 3,977` / `84.26%` strict). Wave 4 re-run against original XML caches measures **`3,524 / 3,979` (`88.56%`)** with `100/100` open/recalc/save, `0` panics, and `0` parse errors (`041`: `1,074/1,295`, `051`: `505/517`). Live `EXCEL.EXE` COM sweep was not re-executed in Wave 4. See [`docs/real_xlsx_corpus_100_report.md`](real_xlsx_corpus_100_report.md) for per-file breakdowns.
