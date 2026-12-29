# ClearGrid: Real-World 100 XLSX Corpus Crash-Test Report

Commit under test: `11bf6b7` (baseline PR #33) + `fix/real-corpus-top3` + `fix/bom-and-chartsheets-p4` + `fix/real-corpus-formula-parity-p5`  
Run date: `2026-12-29`  
Oracle: live `EXCEL.EXE` (Microsoft Office 16, COM `CorruptLoad=0`, host Windows locale: Russian)  
Corpus location: `tmp/real_corpus/` (gitignored; zero third-party `.xlsx` binaries committed to git)

> This report covers 100 **external, real-world `.xlsx` files** (58 edge-case fixtures from public open-source spreadsheet libraries + 42 real open-data reports from government and financial publishers). It is distinct from the synthetic clean-room stress test in `docs/xlsx_corpus_100_report.md`.  
> Note on sources: `SheetJS/test_files` returned HTTP 403 (`Repository access blocked`) on GitHub, so `PhpSpreadsheet`, `ClosedXML`, `exceljs`, and `umya-spreadsheet` were included alongside `calamine`, `excelize`, `openpyxl`, and `Apache POI`.

## 0. Formula Parity Update (`fix/real-corpus-formula-parity-p5`: Before -> After)

Fixes applied in `fix/real-corpus-formula-parity-p5` (Priority 5, closing #36):
1. **`TEXT()` + `date1904`** (`formatting-print-review`, `functions-core`): pass `date1904` context via `format_value_with_date_system`, tokenize case-insensitive date/time tokens (`d`/`dd`/`ddd`/`dddd`, `m`/`mm`/`mmm`/`mmmm`, `y`/`yy`/`yyyy`, `h`/`m`/`s`, fractional seconds, `am/pm`, `a/p`), and handle optional `#`/`?` decimal placeholders, leading literal commas, and trailing decimals (`038`, `044`).
2. **2010+ stats/calendar functions** (`extended_pack5.rs`, `extended_pack4.rs`): exact `T.INV.2T` in `CONFIDENCE.T`, `.trunc()` `df1`/`df2` in `F.DIST`/`F.INV`/`T.INV`, full `NETWORKDAYS.INTL`/`WORKDAY.INTL` weekend bitmask and holiday counting, and `AGGREGATE` audit (error-ignoring dispatch before `first_error`, nested `SUBTOTAL`/`AGGREGATE` skipping, functions `1..=19`, exact IEEE-754 equality in `MODE.SNGL`) (`051`).
3. **Legacy CSE arrays and matrices** (`calc-graph`, `xlsx-io`, `extended_pack4.rs`): `set_array_formula` writes declared `<f t="array" ref="...">` target ranges without self-blocking `#SPILL!`; `MDETERM`, `MINVERSE`, and `MMULT` reject non-numeric/empty matrix entries with `#VALUE!` (`042`).
4. **`SUBTOTAL(9, ...)` with AutoFilter and edge cases** (`xlsx-io`, `calc-graph`, `formula-parser`, `functions-core`): track `auto_filter_hidden_rows` separately so `SUBTOTAL(1..11)` excludes AutoFilter-hidden rows while `SUBTOTAL(101..111)` excludes both manual and AutoFilter hiding (`036`); direct non-numeric scalar in `AVERAGE` returns `#VALUE!`; disjoint range space intersection returns `#NULL!`; `VLOOKUP` checks match failure (`#N/A`) before `col_idx` errors; external workbook prefix `[1]Sheet!A1` parses cleanly (`008`).

| Metric | Before (after Top-3 + P4) | After (`fix/real-corpus-formula-parity-p5`) | Delta |
| --- | --- | --- | --- |
| ClearGrid open (`read_package`) | `100 / 100` (`100.0%`) | `100 / 100` (`100.0%`) | `0` |
| Panics / crashes | `0` (`0.0%`) | `0` (`0.0%`) | `0` |
| ClearGrid recalc (`CalcEngine`) | `100 / 100` (`100.0%`) | `100 / 100` (`100.0%`) | `0` |
| ClearGrid save (DEFLATE) | `100 / 100` (`100.0%`) | `100 / 100` (`100.0%`) | `0` |
| Excel original open (`CorruptLoad=0`) | `97 / 100` (`97.0%`) | `97 / 100` (`97.0%`) | `0` |
| Excel round-trip open (`CorruptLoad=0`) | `99 / 100` (`99.0%`) | `99 / 100` (`99.0%`) | `0` (`0` regressions) |
| Clean all-pass files (every stage OK + 100% formula match) | `90 / 100` | `93 / 100` | `+3` (`008`, `036`, `042`) |
| Formula-bearing files (100% match vs live `EXCEL.EXE`) | `28 / 35` (`80.0%`) | `31 / 35` (`88.6%`) | `+3` |
| Formula parse errors across all 100 files | `1` (`008!A5`) | `0` | `-1` |
| Formula cells vs live `EXCEL.EXE` (strict) | `2,960 / 3,977` (`74.43%`) | `3,351 / 3,977` (`84.26%`) | `+391` (`+9.83 pp`) |
| Formula cells vs live `EXCEL.EXE` (excl. vol/loc) | `2,960 / 3,975` (`74.47%`) | `3,351 / 3,975` (`84.30%`) | `+391` (`+9.83 pp`, `vol=0, loc=2, real=624`) |
| Wall time (P5 run) | | `49.82s` (`cg=13.14s`, `xl=36.68s`) | |

Per-file formula breakdown (Before -> After):

| File | vs live `EXCEL.EXE` (Before -> After) | vs orig XML cache (Before -> After) | Remaining diffs cause |
| --- | --- | --- | --- |
| `008_cal_errors.xlsx` | `4/7` (`57.1%`) -> `7/7` (`100.0%`) | `4/7` (`57.1%`) -> `7/7` (`100.0%`) | None (`0` parse errors) |
| `036_poi_ConditionalFormattingSamples.xlsx` | `351/352` (`99.7%`) -> `352/352` (`100.0%`) | `351/352` (`99.7%`) -> `352/352` (`100.0%`) | None |
| `038_poi_DateFormatTests.xlsx` | `0/45` (`0.0%`) -> `26/45` (`57.8%`) | `0/45` (`0.0%`) -> `45/45` (`100.0%`) | Host RU Excel Cyrillic names + `#VALUE!` on `am/pm` ms |
| `041_poi_FormulaEvalTestData.xlsx` | `1,021/1,295` (`78.8%`) -> `1,023/1,295` (`79.0%`) | `1,066/1,295` (`82.3%`) -> `1,068/1,295` (`82.5%`) | Legacy range-scalar broadcasting (out of P5 scope) |
| `042_poi_MatrixFormulaEval.xlsx` | `12/36` (`33.3%`) -> `36/36` (`100.0%`) | `12/36` (`33.3%`) -> `36/36` (`100.0%`) | None |
| `044_poi_NumberFormatTests.xlsx` | `0/325` (`0.0%`) -> `0/325` (`0.0%`) | `61/325` (`18.8%`) -> `109/325` (`33.5%`) | Host RU Excel `#VALUE!` on `.` sep; fraction formats vs orig |
| `051_umya_functions_2010.xlsx` | `171/517` (`33.1%`) -> `507/517` (`98.1%`) | `171/517` (`33.1%`) -> `507/517` (`98.1%`) | `NORM.INV`/`NORM.S.INV`/`HYPGEOM.DIST`/`VAR.S` `1e-9`..`1e-12` precision at `ROUND(...,12)` |

## 0b. Top-3 Root-Cause Fix Update (`fix/real-corpus-top3`: Before -> After)

Fixes applied in `fix/real-corpus-top3`:
1. Strip stale `xl/calcChain.xml` (part, `workbook.xml.rels` relationship, and `[Content_Types].xml` Override) on read and write.
2. Preserve `<dxfs>` (keeping original `0..K-1` indices intact for `xl/tables/*.xml` `*DxfId` references and appending new CF `<dxf>` items after them), `<tableStyles>`, `<cellStyles>`, sanitized `<cellStyleXfs>`, and root `xmlns:*` declarations (such as `xmlns:xr`) when rewriting `xl/styles.xml`.
3. Safely strip UTF-8 BOM (`\u{feff}`) without byte-slice panics, normalize SpreadsheetML element namespace prefixes (such as `x:` in `085`), normalize Windows backslash `\` separators in ZIP entry names after traversal/drive-letter checks, enforce `1..=255` in `CHAR()` (`1..=0x10FFFF` in `UNICHAR()`), and omit illegal XML 1.0 control characters in `xml_escape`.

| Metric | Before (PR #33) | After (`fix/real-corpus-top3`) | Delta |
| --- | --- | --- | --- |
| ClearGrid open (`read_package`) | `98 / 100` (`98.0%`) | `100 / 100` (`100.0%`) | `+2` |
| Panics / crashes | `1` (`085`) | `0` (`0.0%`) | `-1` |
| ClearGrid recalc (`CalcEngine`) | `98 / 98` (`100.0%`) | `100 / 100` (`100.0%`) | `+2` |
| ClearGrid save (DEFLATE) | `98 / 98` (`100.0%`) | `100 / 100` (`100.0%`) | `+2` |
| Excel original open (`CorruptLoad=0`) | `97 / 100` (`97.0%`) | `97 / 100` (`97.0%`) | `0` |
| Excel round-trip open (`CorruptLoad=0`) | `79 / 98` saved (`80.6%`) | `99 / 100` saved (`99.0%`) | `+20` (`0` regressions) |
| Clean all-pass files (every stage OK + 100% formula match) | `74 / 100` | `90 / 100` | `+16` |
| Formula cells vs live `EXCEL.EXE` (strict) | `2,959 / 3,977` (`74.40%`) | `2,960 / 3,977` (`74.43%`) | `+1` (`041` `CHAR(-1)`) |
| Formula cells vs live `EXCEL.EXE` (excl. vol/loc) | `2,959 / 3,975` (`74.44%`) | `2,960 / 3,975` (`74.47%`) | `+1` (`vol=0, loc=2, real=1,015`) |
| `xl/calcChain.xml` left in saved outputs | present on source files | `0 / 100` | stripped |
| `041` `sheet1.xml` XML well-formedness | malformed (raw `\x00` in `F220`) | well-formed (`<v>#VALUE!</v>`) | fixed |
| `085` `x:`-prefixed workbook (`24,114` cells) | open panic | `1` sheet, `24,114` cells, Excel RT `OK` | fixed |

Remaining 1 Excel round-trip failure (`CorruptLoad=0`):
- `014_cal_new_error_values.xlsx`: already rejected by Office 16 `EXCEL.EXE` on original (`orig=False`).

Note on NY Fed chartsheet workbooks (`074`, `075`, `076`, `095`) and POI `036`:
- After `fix/real-corpus-top3`, Excel COM `CorruptLoad=0` opened all 5, though `xl/chartsheets/*` and non-chart `xl/drawings/*` + `.rels` were still dropped.
- After Priority 4 (`fix/bom-and-chartsheets-p4`), all 5 preserve every chartsheet, drawing, `.rels`, and chart part byte-for-byte with `0` broken relationships, `0` dangling `[Content_Types].xml` overrides, and clean Excel COM `CorruptLoad=0` open:
  - `036_poi_ConditionalFormattingSamples.xlsx`: `36/36` drawing/rels parts intact (`18` drawings + `18` `.rels`, `18` worksheet `<drawing>` tags/rels), `EXCEL_OK sheets=18 charts=0`.
  - `074_nyfed_hhdc_2024q2.xlsx`: `252/252` parts intact (`36` chartsheets + `36` `chartsheets/_rels` + `72` drawings + `36` `drawings/_rels` + `36` charts + `36` `charts/_rels`), `EXCEL_OK sheets=73 charts=36`.
  - `075_nyfed_hhdc_2024q3.xlsx`: `252/252` parts intact, `EXCEL_OK sheets=73 charts=36`.
  - `076_nyfed_hhdc_2024q4.xlsx`: `252/252` parts intact, `EXCEL_OK sheets=73 charts=36`.
  - `095_nyfed_hhdc_2023q4.xlsx`: `252/252` parts intact, `EXCEL_OK sheets=73 charts=36`.

## 1. Corpus Composition

Total size: `24,171,036` bytes (23.05 MB) across `100` unique valid `.xlsx` archives (`PK\x03\x04`, valid `[Content_Types].xml`, valid `xl/workbook.xml`).

- **58 OSS edge-case fixtures:** `calamine` (17), `apache_poi` (17), `phpspreadsheet` (8), `openpyxl` (6), `excelize` (4), `closedxml` (2), `exceljs` (2), `umya` (2)
- **42 real open-data reports:** `FRED` (10), `NY Fed` (7), `readxl_real` (7), `UK ONS` (4), `US BEA` (3), `World Bank` (3), `US BLS` (2), `Microsoft` (1), `calamine_real` (1), `public_geo` (1), `public_math` (1), `public_finance` (1), `public_ops` (1)
- **Feature coverage (file count):** `formulas` (38 raw `<f` matches; 35 formula-comparable against live Excel), `merges` (25), `drawings` (22), `shared_formulas` (21), `charts` (10), `tables` (10), `comments` (8), `pivots` (5), `date1904` (4), `cf` (4), `dv` (3)
- **Raw XML formula tags:** `3,984` total (`3,977` sampled/comparable cells in Excel oracle stage)

## 2. Executive Summary Table (Baseline PR #33; see Section 0 for post-fix numbers)

| Metric | Result | Rate | Notes |
| --- | --- | --- | --- |
| ClearGrid open (`read_package`) | `98 / 100` | `98.0%` | 1 error (`002`), 1 panic (`085`) |
| ClearGrid recalc (`CalcEngine`) | `98 / 98` opened | `100.0%` | 0 recalc panics (`98 / 100` overall) |
| ClearGrid save (`write_package`, DEFLATE) | `98 / 98` opened | `100.0%` | All 98 outputs verified `compress_type=8` (DEFLATE) for XML/rels |
| Excel original open (`CorruptLoad=0`) | `97 / 100` | `97.0%` | 3 `calamine` fixtures rejected even on original (`003`, `006`, `014`) |
| Excel round-trip open (`CorruptLoad=0`) | `79 / 98` saved | `80.6%` | **19 failures** (`2` N/A where ClearGrid failed to open) |
| Formula-bearing files (100% match) | `28 / 35` | `80.0%` | Same count strict and excl. volatile/locale |
| Formula cells vs live `EXCEL.EXE` (strict) | `2,959 / 3,977` | `74.40%` | 0 volatile diffs, 2 auto-detected locale string diffs, 1,016 raw diffs |
| Formula cells vs live `EXCEL.EXE` (excl. vol/loc) | `2,959 / 3,975` | `74.44%` | Includes host RU-locale `#VALUE!` on `TEXT()` in `044` and `038` |
| Formula cells vs original XML cache | `3,061 / 3,977` | `76.97%` | Removes host Russian Excel locale noise from `044`/`038`/`041`; 4 remaining diffs are stale/empty caches in `022` (3) and `023` (1) where ClearGrid matches live `EXCEL.EXE` |
| Panics / crashes | `1` | `1.0%` | UTF-8 BOM slice panic in `085_real_ekaterinburg_ip9.xlsx` |
| Wall time | `37.58s` | | ClearGrid harness: `11.19s`; live `EXCEL.EXE` COM: `26.39s` |

### Key Reality Check vs Synthetic Corpus

The synthetic clean-room suite (`docs/xlsx_corpus_100_report.md`) reported `100/100` open, `100/100` Excel round-trip, and `98/100` formula match. On real-world `.xlsx` files, **26 out of 100 files** exhibited at least one issue:

- **1 panic** on a real municipal/open-data Russian Excel file with a UTF-8 BOM (`085`).
- **1 open error** on Windows-style backslash ZIP entry names (`002`).
- **19 Excel round-trip rejections (`CorruptLoad=0`)**, including Microsoft `Financial Sample.xlsx`, US BLS `labor-productivity`, UK ONS `pop_mid2023` & `retail_sales`, and all 4 NY Fed Household Debt & Credit workbooks (`2023Q4`-`2024Q4`).
- **7 formula-divergent workbooks** (`008`, `036`, `038`, `041`, `042`, `044`, `051`).
- **3 fixtures rejected by `EXCEL.EXE` even on original** (`003`, `006`, `014`; included transparently).
- **74 / 100 files** passed every stage cleanly (open, recalc, DEFLATE save, Excel orig open, Excel round-trip `CorruptLoad=0`, and 100% formula match where formulas exist).

### Volatile, Locale, and Non-Comparable Formula Classification

- **Volatile functions (`NOW`, `TODAY`, `RAND`, `RANDBETWEEN`, `RANDARRAY`):** `0` diffs across all 3,977 compared cells.
- **Auto-detected locale string diffs (`2` cells in `041`):** `EverythingTests!G876` (`LOWER(B16)`: `'true'` vs `'истина'`) and `EverythingTests!I1436` (`UPPER(B16)`: `'TRUE'` vs `'ИСТИНА'`).
- **Additional host RU-locale artifacts (not auto-tagged as decimal separator diffs):**
  - `044_poi_NumberFormatTests.xlsx`: all `325` cells return `#VALUE!` in Russian-locale `EXCEL.EXE` because format strings in `B2:B326` use `.` decimal separator, whereas original XML cache contains formatted strings. ClearGrid matches `61 / 325` (`18.8%`) against original XML cache (264 real ClearGrid `TEXT()` number-format bugs).
  - `038_poi_DateFormatTests.xlsx`: Russian `EXCEL.EXE` formats weekday/month names in Cyrillic (`сб-окт-1952`, `суббота-октябрь-1952`) and returns `#VALUE!` on `am/pm` millisecond formats (`A12`, `A13`). ClearGrid matches `0 / 45` (`0.0%`) against **both** Excel and original XML cache.
  - `041_poi_FormulaEvalTestData.xlsx`: `F27` (`"its "&(2<3)&" blue"`) gives `'its TRUE blue'` in ClearGrid/orig cache vs `'its ИСТИНА blue'` in RU Excel; `R8` (`2/3`) returns `0.6666666666666666` in ClearGrid/orig cache vs `-0.33333333333333337` date-coerced COM quirk in Excel.
- **3 raw-`<f>` files excluded from the 35-file formula comparison:** `002` (failed to open in ClearGrid), `014` (failed to open in original `EXCEL.EXE`), `057_opx_conditional_formatting.xlsx` (`cg_f=0`; raw regex hit `<f` tags that are not worksheet cell formulas).

## 3. Experimental Proof Summary (Excel Round-Trip Ablation)

Rather than guessing why `EXCEL.EXE` (`CorruptLoad=0`) rejected 19 saved files, each failing output was mutated one part at a time and reopened in live `EXCEL.EXE`:

| Root cause | Proven by ablation | Files fixed immediately |
| --- | --- | --- |
| Stripped `<dxfs>` in `xl/styles.xml` while preserving `xl/tables/table*.xml` | Adding original `<dxfs>` alone flips `FAIL` -> `OK` | `033`, `039`, `063`, `072`, `081`, `082` (+ `096` with calcChain drop) |
| Stale `xl/calcChain.xml` kept verbatim while `sheetId`s are renumbered `1..N` | Dropping `xl/calcChain.xml` + its rel/CT override flips `FAIL` -> `OK` | `017`, `034`, `038`, `044`, `045` (+ `096` with `<dxfs>`) |
| Dropped `xl/chartsheets/sheet*.xml` leaving dangling `workbook.xml.rels` & CT overrides | `BROKEN WB REL TARGET: chartsheets/sheet*.xml` + `DANGLING CONTENT_TYPE Override` | `074`, `075`, `076`, `095` |
| Missing `xl/drawings/_rels/drawing*.xml.rels` + stripped styles (`dxfs`/`tableStyles`/`cellStyles`) + stale `calcChain.xml` | Restoring missing parts + original `styles.xml` + dropping `calcChain.xml` flips `FAIL` -> `OK` | `036` |
| Illegal raw `\x00` byte emitted into `sheet1.xml` (`CHAR(-1)` + unguarded `xml_escape`) | `xml.etree.ElementTree`: `not well-formed (invalid token): line 1, column 1000237` | `041` |
| Original already rejected by `EXCEL.EXE` (`CorruptLoad=0`) | `XL_ORIG_FAIL` before ClearGrid touched it (note: `sharedStrings.xml` also dropped) | `014` |

## 4. Full Registry of All 26 Failed / Diverged Files

### 4.1 ClearGrid Open Failures & Panics (2 files)

1. **`002_cal_backward_slash_part_name.xlsx`** (`calamine`)
   - Stage/type: `open` error
   - Exact error: `CorruptXml("missing xl/workbook.xml")`
   - Root cause: `crates/xlsx-io/src/zip_store.rs` (`read_zip_store`) stores ZIP entry names verbatim without normalizing Windows backslashes (`xl\workbook.xml`) to `/`. `crates/xlsx-io/src/ooxml_roundtrip.rs` then looks up `"xl/workbook.xml"` and fails.
   - Fix: Normalize `\` -> `/` when inserting ZIP entry keys in `read_zip_store` (after `validate_zip_path` checks traversal). Effort: **`S`**.

2. **`085_real_ekaterinburg_ip9.xlsx`** (`readxl_real`)
   - Stage/type: `open` **panic**
   - Exact panic: `start byte index 1 is not a char boundary; it is inside '\u{feff}' (bytes 0..3) of '﻿<?xml version="1.0" encoding="utf-8"?><Types xmlns=...'`
   - Root cause: `crates/xlsx-io/src/ooxml_roundtrip.rs` (`top_level_elements`): leading UTF-8 BOM (`0xEF 0xBB 0xBF`) is not ASCII whitespace and not `<`, so `pos += 1` lands at byte index `1`, and `xml[pos..]` panics.
   - Fix: Strip leading `'\u{feff}'` in `read_package` (and `top_level_elements`) and never increment `pos` by `1` byte on non-ASCII characters before slicing `&str`. Effort: **`S`**.

### 4.2 Original Rejected by `EXCEL.EXE` (`CorruptLoad=0`) (3 files)

3. **`003_cal_bool_cell_values.xlsx`** (`calamine`)
   - Stage/type: `excel_orig` open fail (CG open/save: `OK`; XL round-trip: `OK`, because ClearGrid normalized booleans on save)
   - Exact error: COM `-2146827284` (`Workbooks.Open` failed on original)
   - Root cause: Intentionally malformed fixture containing illegal ECMA-376 boolean cell values (`<c r="C1" t="b"><v>false</v></c>`, `<c r="I1" t="b"><v>-1</v></c>`, `<c r="G1" t="b"><v>00</v></c>`). Not a ClearGrid bug; ClearGrid actually repaired it on round-trip.
   - Fix: None required in ClearGrid. Effort: **`-`**.

4. **`006_cal_date_east_asian.xlsx`** (`calamine`)
   - Stage/type: `excel_orig` open fail (CG open/save: OK; XL RT: `OK`!)
   - Exact error: COM `-2146827284` on original
   - Root cause: Minimal hand-crafted `calamine` fixture (`sheetData` with `s="0..N"` without full Excel metadata/namespaces) rejected by `EXCEL.EXE` `CorruptLoad=0`. ClearGrid opened and rewrote a valid file Excel accepted.
   - Fix: None required in ClearGrid. Effort: **`-`**.

5. **`014_cal_new_error_values.xlsx`** (`calamine`)
   - Stage/type: `excel_orig` open fail + `excel_rt` open fail
   - Exact error: COM `-2146827284` on both original and round-trip; `sheet2.xml` contains Excel 365 rich-data error cells (`#CALC!`, `#SPILL!`, `#VALUE!`) plus `xl/richData/*` and `xl/metadata.xml`. Note ClearGrid also omitted `xl/sharedStrings.xml` on save (normal when rewriting strings inline, but worth keeping consistent with `t="s"`).
   - Root cause: Host Office 16 `EXCEL.EXE` rejects the original rich-data fixture under `CorruptLoad=0`.
   - Fix: Track `xl/richData/*` and modern error types separately if targeting full Excel 365 rich-data parity. Effort: **`M`**.

### 4.3 Excel Round-Trip Failures (`CorruptLoad=0`) (18 additional files; 19 total incl. `014`)

#### Group A: Stripped `<dxfs>` in `xl/styles.xml` (6 files pure + 1 combined + 1 in `036`)

6. **`033_php_TableFormulae.xlsx`** (`phpspreadsheet`)
   - Stage/type: `round-trip` (`CorruptLoad=0` fail)
   - Example: `xl/tables/table1.xml` references 14 `*DxfId` attributes + `TableStyleMedium2`; regenerated `xl/styles.xml` omits `<dxfs>`. Proven fixed by injecting original `<dxfs>` alone (`dxfs=OK`).
   - Root cause: `crates/xlsx-io/src/ooxml_roundtrip.rs` (`write_package` regenerates minimal `xl/styles.xml`, dropping `<dxfs>`).
   - Fix: Preserve original `<dxfs>` (and `<tableStyles>`, `<cellStyles>`) verbatim from source `xl/styles.xml` when present. Effort: **`M`**.

7. **`039_poi_ExcelPivotTableSample.xlsx`** (`apache_poi`)
   - Stage/type: `round-trip` (`CorruptLoad=0` fail)
   - Example: `xl/tables/table1.xml` references `*DxfId` + `TableStyleMedium2`; original `styles.xml` has `<dxfs>`, output omits it. Proven fixed by `dxfs=OK`.
   - Root cause: Same (`ooxml_roundtrip.rs` drops `<dxfs>` in `xl/styles.xml`).
   - Fix: Same as `033`. Effort: **`M`**.

8. **`063_bls_labor_productivity.xlsx`** (`US BLS`)
   - Stage/type: `round-trip` (`CorruptLoad=0` fail)
   - Example: 5 worksheet `tableParts`; `table1.xml` has 326 `*DxfId` refs, `table2.xml` has 86. Output `styles.xml` omits `<dxfs>`. Proven fixed by `dxfs=OK`.
   - Root cause: Same (`ooxml_roundtrip.rs` drops `<dxfs>` in `xl/styles.xml`).
   - Fix: Same as `033`. Effort: **`M`**.

9. **`072_msft_financial_sample.xlsx`** (`Microsoft`)
   - Stage/type: `round-trip` (`CorruptLoad=0` fail)
   - Example: `xl/tables/table1.xml` (`financials`, `A1:P701`) has `headerRowDxfId="14" dataDxfId="13" headerRowCellStyle="Currency" dataCellStyle="Currency"`; output `styles.xml` omits `<dxfs>`. Proven fixed by `dxfs=OK`.
   - Root cause: Same (`ooxml_roundtrip.rs` drops `<dxfs>` in `xl/styles.xml`).
   - Fix: Same as `033`. Effort: **`M`**.

10. **`081_ons_pop_mid2023.xlsx`** (`UK ONS`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail)
    - Example: 6 worksheet `tableParts`; `table3.xml` has 95 `*DxfId` refs. Output `styles.xml` omits `<dxfs>`. Proven fixed by `dxfs=OK`.
    - Root cause: Same (`ooxml_roundtrip.rs` drops `<dxfs>` in `xl/styles.xml`).
    - Fix: Same as `033`. Effort: **`M`**.

11. **`082_ons_retail_sales.xlsx`** (`UK ONS`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail)
    - Example: 28 worksheet `tableParts`; `table2.xml` has 25 `*DxfId` refs. Output `styles.xml` omits `<dxfs>`. Proven fixed by `dxfs=OK`.
    - Root cause: Same (`ooxml_roundtrip.rs` drops `<dxfs>` in `xl/styles.xml`).
    - Fix: Same as `033`. Effort: **`M`**.

12. **`096_real_DataTableCities.xlsx`** (`public_geo`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `14/14 = 100.0%`)
    - Example: `table1.xml` and `table2.xml` each have 6 `*DxfId` refs AND `xl/calcChain.xml` is kept verbatim alongside regenerated cells/rels. Proven fixed by `dxfs+nocc=OK`.
    - Root cause: `ooxml_roundtrip.rs` drops `<dxfs>` AND keeps stale `xl/calcChain.xml`.
    - Fix: Preserve `<dxfs>` + strip `xl/calcChain.xml` (and its rel/override). Effort: **`S`+`M`**.

#### Group B: Stale `xl/calcChain.xml` with Remapped `sheetId`s (5 files pure + `096` + `036`)

13. **`017_cal_pivots.xlsx`** (`calamine`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `22/22 = 100.0%`)
    - Example: Original `sheetId` order `['2','3','4','5','1','6']` rewritten as `['1','2','3','4','5','6']` while stale `xl/calcChain.xml` kept verbatim. Proven fixed by `drop_calcchain=OK`.
    - Root cause: `crates/xlsx-io/src/ooxml_roundtrip.rs` keeps `xl/calcChain.xml` in `passthrough_parts` and `calcChain` relationship in `extra_workbook_rels`, even though `sheetId`s are reassigned sequentially (`1..N`).
    - Fix: Drop `xl/calcChain.xml` (and its relationship + `[Content_Types].xml` Override) on write so Excel rebuilds a clean calc chain, or preserve original `sheetId`s. Effort: **`S`**.

14. **`034_poi_50755_workday.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `3/3 = 100.0%`)
    - Example: Original `sheetId="2"` rewritten as `sheetId="1"` while `xl/calcChain.xml` retained (`rId5`). Proven fixed by `drop_calcchain=OK`.
    - Root cause: Same (`ooxml_roundtrip.rs` retains stale `xl/calcChain.xml`).
    - Fix: Same as `017`. Effort: **`S`**.

15. **`045_poi_shared_formulas.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `40/40 = 100.0%`)
    - Example: Original `sheetId="5"` rewritten as `sheetId="1"` while `xl/calcChain.xml` retained. Proven fixed by `drop_calcchain=OK`.
    - Root cause: Same (`ooxml_roundtrip.rs` retains stale `xl/calcChain.xml`).
    - Fix: Same as `017`. Effort: **`S`**.

*(Note: `038_poi_DateFormatTests.xlsx` and `044_poi_NumberFormatTests.xlsx` also fail round-trip purely due to stale `xl/calcChain.xml` (`sheetId ['2','1'] -> ['1','2']`), proven `drop_calcchain=OK`, and are listed under Section 4.4 with their formula diffs.)*

#### Group C: Dropped `xl/chartsheets/sheet*.xml` (4 files)

16. **`074_nyfed_hhdc_2024q2.xlsx`** (`NY Fed`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `289/289 = 100.0%`)
    - Example: 144 missing parts (`xl/chartsheets/*` and `xl/chartsheets/_rels/*`), 108 added parts (`xl/drawings/_rels/*`), 36 broken `workbook.xml.rels` targets (`rId2 -> chartsheets/sheet1.xml` .. `rId72 -> chartsheets/sheet36.xml`), 36 dangling `[Content_Types].xml` Overrides (`/xl/chartsheets/sheet*.xml`).
    - Root cause: `crates/xlsx-io/src/ooxml_roundtrip.rs` does not model chartsheet parts; `read_package` loads/discards them into `SheetModel` / `xl/worksheets/sheet*.xml` while leaving original `chartsheets` relationship and content-type entries dangling.
    - Fix: Pass through `xl/chartsheets/*` (and their `_rels` and drawings) byte-for-byte without remapping them to worksheets, or add first-class `ChartSheet` support. Effort: **`L`**.

17. **`075_nyfed_hhdc_2024q3.xlsx`** (`NY Fed`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `292/292 = 100.0%`)
    - Example: Same 36 dangling `chartsheets/sheet*.xml` rels and CT overrides as `074`.
    - Root cause: Same (`ooxml_roundtrip.rs` chartsheets handling).
    - Fix: Same as `074`. Effort: **`L`**.

18. **`076_nyfed_hhdc_2024q4.xlsx`** (`NY Fed`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `295/295 = 100.0%`)
    - Example: Same 36 dangling `chartsheets/sheet*.xml` rels and CT overrides as `074`.
    - Root cause: Same (`ooxml_roundtrip.rs` chartsheets handling).
    - Fix: Same as `074`. Effort: **`L`**.

19. **`095_nyfed_hhdc_2023q4.xlsx`** (`NY Fed`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail; formula match `283/283 = 100.0%`)
    - Example: Same 36 dangling `chartsheets/sheet*.xml` rels and CT overrides as `074`.
    - Root cause: Same (`ooxml_roundtrip.rs` chartsheets handling).
    - Fix: Same as `074`. Effort: **`L`**.

### 4.4 Formula Diffs, Parse Errors, and Combined Failures (7 files)

20. **`008_cal_errors.xlsx`** (`calamine`)
    - Stage/type: `formula diff` (`4/7 = 57.1%` vs both Excel and orig cache) + `1` formula parse error
    - Exact examples:
      - `Feuil1!A3` `=AVERAGE("a","b")`: ClearGrid `#DIV/0!` vs Excel `#VALUE!`
      - `Feuil1!A4` `=A1:B1 D1:D9` (space intersection operator): ClearGrid `#VALUE!` vs Excel `#NULL!`
      - `Feuil1!A7` `=VLOOKUP(B1,B1,B1,3)` (`B1` is empty): ClearGrid `#REF!` vs Excel `#N/A`
      - `Feuil1!A5` `=[1]Feuil8!A1`: parse error `Syntax("unexpected trailing token: Ident(\"Feuil8\")")` (fell back to XML cache `#REF!`, matching Excel)
    - Root cause:
      - `crates/functions-core/src/math_stats.rs` (`fn_average`): ignores non-numeric direct scalar args and emits `#DIV/0!` when count is 0, instead of returning `#VALUE!` on direct non-numeric scalar args.
      - `crates/formula-parser` / `crates/calc-graph`: range intersection operator (space) returns `#VALUE!` instead of `#NULL!` on disjoint ranges.
      - `crates/functions-core/src/lookup_array.rs` (`fn_vlookup`): validates `col_idx < 1` before checking lookup match failure (`#N/A`) on empty key/table.
      - `crates/formula-parser`: external workbook index prefix `[1]Sheet!A1` fails to parse.
    - Fix: Distinguish direct scalar args from ranges in `AVERAGE`; return `#NULL!` for empty range intersection; check lookup match/error precedence in `VLOOKUP`; recognize external `[n]` prefix in parser. Effort: **`M`**.

21. **`036_poi_ConditionalFormattingSamples.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail) + `formula diff` (`351/352 = 99.7%` vs both Excel and orig cache)
    - Exact examples:
      - Formula: `Regional sales2!B13` `=SUBTOTAL(9, Table69[Sales])`: ClearGrid `9,071,953` vs Excel `1,469,066` (table `Table69` in `xl/tables/table7.xml` has `<autoFilter>` with 5 hidden rows; `SUBTOTAL(9)` MUST exclude AutoFilter-hidden rows).
      - Round-trip: `38` missing `xl/drawings/_rels/drawing*.xml.rels` parts + stripped `xl/styles.xml` (`<dxfs>`, `<tableStyles>`, `<cellStyles>`) + stale `xl/calcChain.xml` (`sheetId`s reassigned from `[36,9,18,...]` to `[1..18]`). Proven fixed by `restore_missing + orig_styles + drop_calcchain = OK`.
    - Root cause:
      - `crates/xlsx-io/src/ooxml_roundtrip.rs`: `read_package` calls `parts.remove(&drawing_path)` / `parts.remove(&d_rels_path)` and only regenerates chart drawings, dropping non-chart drawings and `.rels`.
      - `crates/xlsx-io/src/ooxml_roundtrip.rs`: drops `<dxfs>`/`<tableStyles>`/`<cellStyles>` and keeps stale `calcChain.xml`.
      - `crates/calc-graph` / `crates/functions-core`: `SUBTOTAL(9, ...)` does not exclude rows hidden by an AutoFilter (only `109` excludes manually hidden rows).
    - Fix: Keep unmodeled drawings + `.rels` in `passthrough_parts`; preserve `styles.xml` `<dxfs>`/`<tableStyles>`/`<cellStyles>`; drop `calcChain.xml`; distinguish AutoFilter-hidden vs manually-hidden rows for `SUBTOTAL(1..11)`. Effort: **`M`**.

22. **`038_poi_DateFormatTests.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail) + `formula diff` (`0/45 = 0.0%` vs both live Excel and orig XML cache)
    - Exact examples:
      - `Tests!A2` `=TEXT(C2, B2)`: ClearGrid `'d-m-y'` vs Excel/orig `'11-10-52'`
      - `Tests!A3` `=TEXT(C3, B3)`: ClearGrid `'10-10-48'` vs Excel/orig `'11-10-52'` (missing `date1904` offset: 4 years + 1 day)
      - `Tests!A4` `=TEXT(C4, B4)`: ClearGrid `'10d-10m-48y'` vs orig `'Sat-Oct-1952'` (RU Excel: `'сб-окт-1952'`)
      - `Tests!A5` `=TEXT(C5, B5)`: ClearGrid `'1010-1010-1948'` vs orig `'Saturday-October-1952'` (RU Excel: `'суббота-октябрь-1952'`)
      - `Tests!A10` `=TEXT(C10, B10)`: ClearGrid `'h:m:s'` vs Excel/orig `'14:35:27'`
      - `Tests!A11` `=TEXT(C11, B11)`: ClearGrid `'14:35:27 a/p'` vs Excel/orig `'02:35:27 p'`
      - Round-trip: stale `xl/calcChain.xml` (`sheetId ['2','1'] -> ['1','2']`). Proven `drop_calcchain=OK`.
    - Root cause:
      - `crates/functions-core/src/extended_pack4.rs:487` (`"TEXT"`): calls `formatting_print_review::format_value(&CellValue::number(v), &fmt)` without passing `date1904` context, and `formatting-print-review` does not properly tokenize case-insensitive `d`/`dd`/`ddd`/`dddd`, `m`/`mm`/`mmm`/`mmmm`, `y`/`yy`/`yyyy`, `h`/`hh`/`m`/`s`/`ss`, `am/pm`, `a/p` date/time codes.
      - `ooxml_roundtrip.rs` retains stale `xl/calcChain.xml`.
    - Fix: Pass `date1904` into `TEXT()` and implement ECMA-376 date/time format tokenizer in `formatting-print-review`; drop `xl/calcChain.xml` on save. Effort: **`M`**.

23. **`041_poi_FormulaEvalTestData.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail, **malformed XML**) + `formula diff` (`1,021/1,295 = 78.8%` vs live RU Excel; `1,066/1,295 = 82.3%` vs orig XML cache; `2` auto-detected locale diffs)
    - Exact examples:
      - Malformed XML: `xl/worksheets/sheet1.xml` col `1,000,237`: `<c r="F220" s="8" t="str"><f>CHAR(-1)</f><v>\x00</v></c>` (raw NUL byte!).
      - `EverythingTests!K23` `=C7+G7:J7`: ClearGrid `1.0` vs Excel/orig `#VALUE!`
      - `EverythingTests!H27` `=K7:L10&D7&F7`: ClearGrid `#SPILL!` vs Excel/orig `#VALUE!`
      - `EverythingTests!O31` `=G7:J7/B8`: ClearGrid `1.0` vs Excel/orig `#VALUE!`
      - `EverythingTests!K39` `=G7:J7>=G7:J7`: ClearGrid `true` vs Excel/orig `#VALUE!`
      - RU-locale only (ClearGrid matches orig XML cache): `F27` (`'its TRUE blue'` vs `'its ИСТИНА blue'`), `G876` (`LOWER(B16)`), `I1436` (`UPPER(B16)`), `R8` (`2/3`).
    - Root cause:
      - `crates/functions-core/src/logic_text_info.rs:107` (`fn_char`): only checks `char::from_u32(n)`, allowing `n == 0` (`"\0"`) and `n > 255` and shadowing the stricter `1..=255` check in `crates/functions-core/src/extended.rs:351`.
      - `crates/xlsx-io/src/security.rs:124` (`xml_escape`): emits XML 1.0 illegal control characters (`\x00-\x08`, `\x0B`, `\x0C`, `\x0E-\x1F`) verbatim.
      - `crates/calc-graph`: scalar/range binary ops return `#SPILL!` or top-left element instead of `#VALUE!` when legacy (non-CSE) range mismatches occur.
    - Fix: Enforce `(1..=255).contains(&n)` (with `n.is_finite()`) in `fn_char` (`logic_text_info.rs`) and reject/strip illegal XML 1.0 control chars in `xml_escape` (`security.rs`); align range-scalar broadcasting rules in `calc-graph`. Effort: **`S`** (for `CHAR` + `xml_escape`), **`M`** (for array/range broadcast parity).

24. **`042_poi_MatrixFormulaEval.xlsx`** (`apache_poi`)
    - Stage/type: `formula diff` (`12/36 = 33.3%` vs both Excel and orig cache; round-trip OK)
    - Exact examples:
      - `Sheet1!H2` `=B2:D4 + E2:G4`: ClearGrid `#SPILL!` vs Excel/orig `0.0`
      - `Sheet1!H6` `=TRANSPOSE(B6:D8)`: ClearGrid `#SPILL!` vs Excel/orig `0.0`
      - `Sheet1!H10` `=MDETERM(B10:D12)`: ClearGrid `0.0` vs Excel/orig `#VALUE!` (non-numeric/blank cells inside matrix)
      - `Sheet1!H14` `=MINVERSE(B14:D16)`: ClearGrid `#NUM!` vs Excel/orig `#VALUE!`
      - `Sheet1!H18` `=MMULT(B18:D20,E18:G20)`: ClearGrid `#SPILL!` vs Excel/orig `#VALUE!`
    - Root cause:
      - `crates/calc-graph`: legacy CSE array formulas (`<f t="array" ref="...">`) are evaluated with dynamic-array spill rules, emitting `#SPILL!` when neighboring cells in `ref` are occupied (their own legacy array outputs).
      - `crates/functions-core/src/extended_pack4.rs` (`eval_mdeterm`, `eval_minverse`): coerce non-numeric/empty matrix entries to `0.0` instead of returning `#VALUE!`.
    - Fix: Recognize legacy `<f t="array" ref="...">` ranges so they write into their declared area without self-blocking with `#SPILL!`; return `#VALUE!` in `MDETERM`/`MINVERSE`/`MMULT` when any cell is non-numeric or empty. Effort: **`M`**.

25. **`044_poi_NumberFormatTests.xlsx`** (`apache_poi`)
    - Stage/type: `round-trip` (`CorruptLoad=0` fail) + `formula diff` (`0/325 = 0.0%` vs live RU Excel; `61/325 = 18.8%` vs orig XML cache)
    - Exact examples:
      - `Tests!A6` `=TEXT(C6, B6)`: ClearGrid `'12.30'` vs orig `'12.3'` (RU Excel `#VALUE!`)
      - `Tests!A8` `=TEXT(C8, B8)`: ClearGrid `'$12.30'` vs orig `'$12.3'` (RU Excel `#VALUE!`)
      - `Tests!A27` `=TEXT(C27, B27)`: ClearGrid `'1,234,567'` vs orig `',1234567'` (RU Excel `#VALUE!`)
      - `Tests!A28` `=TEXT(C28, B28)`: ClearGrid `'1,234,567.0'` vs orig `'1,234,567.'` (RU Excel `#VALUE!`)
      - Round-trip: stale `xl/calcChain.xml` (`sheetId ['2','1'] -> ['1','2']`). Proven `drop_calcchain=OK`.
    - Root cause: `crates/formatting-print-review` numeric formatter (called by `TEXT()` at `extended_pack4.rs:487`) does not accurately handle optional `#` decimal placeholders, leading literal commas, and trailing decimal points. Round-trip fail caused by stale `xl/calcChain.xml`.
    - Fix: Align ECMA-376 custom numeric pattern rules in `formatting-print-review`; drop `xl/calcChain.xml` on save. Effort: **`M`**.

26. **`051_umya_functions_2010.xlsx`** (`umya`)
    - Stage/type: `formula diff` (`171/517 = 33.1%` vs both Excel and orig cache; round-trip OK)
    - Exact examples:
      - `Sheet1!B17` `=_xlfn.CONFIDENCE.T(F5=0.133333..., G8=6.6, G2=44)`: ClearGrid `1.5218113265463709` vs Excel/orig `1.5223611251194489`
      - `Sheet1!B24` `=_xlfn.F.DIST(F4=2, G8=6.6, G9=8, 1)`: ClearGrid `0.8227822902346309` vs Excel/orig `0.8208`
      - `Sheet1!B25` `=_xlfn.F.DIST(F4=2, G8=6.6, G9=8, 0)`: ClearGrid `0.1676562332647999` vs Excel/orig `0.165888`
      - `Sheet1!B44` `=NETWORKDAYS.INTL(41709, 41733, "1001000")`: ClearGrid `19.0` vs Excel/orig `18.0`
      - `Sheet1!B46` `=NETWORKDAYS.INTL(41709, 41733, 2, G44:G47)`: ClearGrid `19.0` vs Excel/orig `17.0`
      - Cascading: `ROUND(B*,12)=ROUND(C*,12)` -> `AND(Sheet2!C39:U47)` -> `AND(D2:D80)` (`174` cascading `ROUND` checks + `AGGREGATE` rows).
    - Root cause:
      - `crates/functions-core/src/extended_pack5.rs:54-62` (`"CONFIDENCE.T"`): uses a 1-term Cornish-Fisher approximation `z + (z^3 + z) / (4*df)` instead of exact `T.INV.2T(alpha, trunc(df))`.
      - `crates/functions-core/src/extended_pack5.rs:84` (`eval_f_dist`): uses float `d1`/`d2` instead of truncating `deg_freedom1`/`deg_freedom2` to integers (`6.6` -> `6`) per ECMA-376.
      - `crates/functions-core/src/extended_pack4.rs:364` (`NETWORKDAYS.INTL`): weekend mask / holiday range counting off by 1-2 days.
      - `crates/functions-core/src/extended_pack4.rs:141` (`eval_aggregate`): multiple `AGGREGATE` option/function mismatches on `Sheet2`.
    - Fix: Replace `CONFIDENCE.T` approximation with `eval_t_inv`; `.trunc()` `d1`/`d2` in `eval_f_dist` (and `eval_t_dist`/`eval_chisq_dist` where required by spec); fix `NETWORKDAYS.INTL` weekend bitmask/holiday iteration; audit `eval_aggregate`. Effort: **`M`**.

## 5. Prioritized Fix Plan (Sorted by ROI)

| Priority | Fix | Crate / File | Files unblocked / improved | Effort |
| --- | --- | --- | --- | --- |
| **1** | **Strip stale `xl/calcChain.xml` on save** (drop file + workbook rel + CT override) | `crates/xlsx-io/src/ooxml_roundtrip.rs` | **7 round-trip files** (`017`, `034`, `038`, `044`, `045`, + partial `036`, `096`) -> **DONE** (`0/100` outputs contain `calcChain`) | **`S`** |
| **2** | **Preserve `<dxfs>`, `<tableStyles>`, `<cellStyles>` in `xl/styles.xml`** when rewriting workbook | `crates/xlsx-io/src/ooxml_roundtrip.rs` | **8 round-trip files** (`033`, `039`, `063`, `072`, `081`, `082`, + `096`, `036`) -> **DONE** (`99/100` Excel RT `CorruptLoad=0`) | **`M`** |
| **3** | **Fix UTF-8 BOM panic, `x:` namespace prefix, backslash ZIP paths, `CHAR(-1)`, and `xml_escape` control chars** | `ooxml_roundtrip.rs`, `zip_store.rs`, `security.rs`, `logic_text_info.rs` | **3 critical crashes/corruptions** (`085` panic + `x:` prefix, `002` open fail, `041` malformed XML) -> **DONE** (`0` panics, `100/100` open, `99/100` Excel RT) | **`S`** |
| **4** | **Preserve `xl/chartsheets/*` and non-chart `xl/drawings/*` + `.rels` verbatim** | `crates/xlsx-io/src/ooxml_roundtrip/` (`mod.rs`, `passthrough.rs`, `sheets.rs`) | Lossless byte-for-byte chartsheet/drawing round-trip for `074`, `075`, `076`, `095` NY Fed (`252/252` parts each, `sheets=73 charts=36`) + `036` POI (`36/36` parts, `sheets=18`) -> **DONE** (`0` missing, `0` changed, `0` broken rels, `0` dangling CT, Excel COM `CorruptLoad=0` OK) | **`L`** |
| **5** | **Fix `TEXT()` date/number formatter (+ `date1904`), `CONFIDENCE.T`/`F.DIST`/`NETWORKDAYS.INTL`/`AGGREGATE`, legacy CSE arrays, `MDETERM`/`MINVERSE`, `SUBTOTAL(9)` AutoFilter, `AVERAGE`/`VLOOKUP`/`#NULL!`** | `functions-core`, `formatting-print-review`, `calc-graph`, `formula-parser`, `xlsx-io` | **6 formula-diff files** (`008` `7/7`, `036` `352/352`, `042` `36/36`, `051` `507/517`, `038` `45/45` vs orig / `26/45` vs RU Excel, `044` `109/325` vs orig) -> **DONE** (`3,351 / 3,977`, `84.26%` strict; `3,351 / 3,975`, `84.30%` excl. vol/loc; `31/35` 100% match; `93/100` clean all-pass) | **`M`** |

Executing **Priorities 1, 2, and 3** (`fix/real-corpus-top3`) eliminated **every panic** (`0`), achieved **`100 / 100` ClearGrid open / recalc / DEFLATE save**, and lifted live `EXCEL.EXE` round-trip (`CorruptLoad=0`) from **`79 / 98` (`80.6%`)** to **`99 / 100` (`99.0%`)** (leaving only `014`, already rejected by Office 16 on original).
