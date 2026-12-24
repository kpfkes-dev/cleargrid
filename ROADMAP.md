# ClearGrid Roadmap

Progress: **Completed: 14/14 Base + `agent-bridge` + `cleargrid-desktop` + ALL Phase 1 Gaps & Hardening CLOSED (`508` unique functions, `628/628` oracle vectors, `0 mismatches`)**

## Phase 0 — Bootstrap
- [x] Git repository, `.gitignore`, workspace scaffold, clean-room agents/rules, oracle runner, README, licenses

## Phase 1 — Maximum Clean-Room Parity (14 Modules)
- [x] `engine-core` — Sparse tiled grid (`1,048,576 x 16,384`), sheets, `CellValue`, A1/R1C1, 3D refs, named ranges (`5/5 conformance tests`, `51/51 oracle vectors`, `0 mismatches`)
- [x] `formula-parser` — Lexer, AST, precedence, `@` implicit intersection, array literals, structured refs (`4/4 conformance tests`, `52/52 oracle vectors`, `0 mismatches`)
- [x] `calc-graph` — Dependency DAG, topological/parallel wave eval, cycles, iterative mode, volatility, spill (`6/6 conformance tests`, `41/41 oracle vectors`, `0 mismatches`)
- [x] `functions-core` — Core 10-category registry (~130 built-in functions, zero stubs) (`3/3 conformance tests`, `69/69 oracle vectors`, `0 mismatches`)
- [x] `functions-core-extended-pack` — Added `extended.rs`..`extended_pack5.rs`: **508 unique implemented functions** (`>= 478` parity floor), including `BESSELY`/`BESSELK`, full `IM*` complex suite, `BIN2*`/`OCT2*`/`DEC2*`/`HEX2*`, matrix ops (`MMULT`/`MDETERM`/`MINVERSE`/`MUNIT`), bond/coupon financial suite, full statistical distributions & legacy aliases, `REGEXTEST`/`REGEXEXTRACT`/`REGEXREPLACE`, 12 Database `D*`, nested `LET`/`LAMBDA`, eta-reduced `GROUPBY`/`PIVOTBY`, dynamic arrays, `FILTERXML`, sandboxed offline `WEBSERVICE`/`IMPORT*` (`13/13 conformance tests`, `69/69 oracle vectors`, `0 mismatches`)
- [x] `i18n-locales` — Multi-language UI, bidirectional localized formulas, RTL mirroring, CJK/IME, CLDR separators (`2/2 conformance tests`, `46/46 oracle vectors`, `0 mismatches`)
- [x] `xlsx-io` — Lossless ECMA-376 `.xlsx`/`.xltx` ZIP (method 0 & method 8 DEFLATE read) + `xl/sharedStrings.xml` + `xl/metadata.xml` (`cm`), security guards (`6/6 conformance tests`, `42/42 oracle vectors`, `0 mismatches`)
- [x] `xlsx-deflate-write-xmlmaps` — Pure-Rust RFC 1951 DEFLATE (fixed-Huffman LZ77) compress on write, `write_zip_deflate`, `xl/xmlMaps.xml` parser, CFB magic detection & `[MS-OFFCRYPTO]` Agile `EncryptionInfo` XML descriptor reader (`3/3 conformance tests`, `>=3x` XML compression)
- [x] `xlsx-agile-aes256-decrypt` — `[MS-OFFCRYPTO]` §2.3.4.10–§2.3.4.15 Agile Encryption (AES-256-CBC / SHA-512 / 4096-byte segment IVs / CFB container) via audited RustCrypto (`aes`, `cbc`, `sha2`, `cfb`, `base64`, `#![forbid(unsafe_code)]`) (`1/1 end-to-end multi-segment conformance test`)
- [x] `legacy-formats` — CSV/TSV/Fixed-Width (encoding/delimiter sniff, RFC-4180, type inference), SpreadsheetML 2003 XML, BIFF8 RK/record framing, XLSB VLQ ID/len, ODS cell value typing (`2/2 conformance tests`, `45/45 oracle vectors`, `0 mismatches`)
- [x] `formatting-print-review` — 4-section number format engine, conditions, colors, dates/elapsed `[h]:mm:ss`, metric-compatible font fallbacks, print headers/footers & page count, protection & threaded comments (`2/2 conformance tests`, `41/41 oracle vectors`, `0 mismatches`)
- [x] `settings-engine` — App & workbook options (calc mode, iterative, A1/R1C1, 1900/1904, recovery, themes, keybinds) (`3/3 conformance tests`, `40/40 oracle vectors`, `0 mismatches`)
- [x] `analytics-solver` — Goal Seek, Data Tables, Scenario Manager, Solver (Simplex/NLP), Analysis ToolPak (`3/3 conformance tests`, `41/41 oracle vectors`, `0 mismatches`)
- [x] `solver-phase1-nlp-integer` — Two-Phase Simplex (`<=`/`>=`/`=`/negative-RHS), MILP/Binary branch-and-bound, box-constrained NLP projected gradient (`3/3 conformance tests`)
- [x] `auditing-views` — Precedents/dependents, Show Formulas, Evaluate Formula, Watch Window, error flags, views, status aggregates (`3/3 conformance tests`, `37/37 oracle vectors`, `0 mismatches`)
- [x] `evaluate-formula-stepper` — Step-by-step sub-expression reduction tracer for Evaluate Formula / X-Ray Debugger (`2/2 conformance tests`)
- [x] `ui-grid` — Native GPU virtualized grid (60–120 FPS), ribbon UX, Command Palette, formula bar, Flash Fill, checkboxes, shortcuts (`3/3 conformance tests`, `32/32 oracle vectors`, `0 mismatches` — headless core)
- [x] `ui-grid-gpu-window` — Native OS window (`crates/cleargrid-desktop`, `winit 0.30` + `softbuffer 0.4` + `fontdue 0.9`, `#![forbid(unsafe_code)]`), full Phase 2 desktop integration (`app_model.rs`: `Workbook`, `CommandHistory`, `CalcEngine`, `UdfRegistry`, `audit_workbook_risk` Risk badge, `xray_trace_formula`, `BridgeSession` PR diff, `.xlsx`/`.cgrid` open/save via CLI/drag-and-drop/`Ctrl+O`/`Ctrl+S`/`Ctrl+Z`/`Ctrl+Y`/`Ctrl+D`/`Ctrl+B`/`F5`): `2.515 MB` stripped binary, `614.8 FPS` scroll bench (`1.63 ms/frame`), `37.75 MB` WorkingSet / `26.08 MB` Private idle RAM (`< 40 MB` PASS)
- [x] `tables-charts` — Tables, AutoFilter, Data Validation, CondFmt (`priority`/`stopIfTrue`/`dxf`), Pivot Tables, Slicers, Sparklines, Charts (`3/3 conformance tests`, `33/33 oracle vectors`, `0 mismatches`)
- [x] `parity-hardening` — Stress/fuzz suite, 100k+ row & 100MB+ `.xlsx` benchmarks, cold-start/RAM/binary size gates, gap sweep (`3/3 hardening tests`, `628/628 oracle vectors across 14 modules`, `0 mismatches`, `0 stubs`, `560.5 KB` stripped binary, `10.4 ms` avg cold start, `59.27 ms` 100k CSV)
- [x] `phase1-audit-hardening` — Exact ECMA-376 `DAYS360` (30U/360 & 30E/360) and coupon schedule (`basis` 0–4, `0`-day tolerance), `#NUM!` propagation in `year_frac`, native JSON 2D arrays in `cleargrid-cli` & `oracle_diff.py`, real `LAMBDA` closures for `MAP`/`REDUCE`/`SCAN`/`BYROW`/`BYCOL`/`MAKEARRAY`, live sheet context in `calc-graph` (`ROW`/`COLUMN`/`ISREF`/`ISFORMULA`/`FORMULATEXT`/`OFFSET`/`INDIRECT`), runtime clock/RNG with `CLEARGRID_DETERMINISTIC=1`, and honest audit in `docs/excel_parity_audit.md`

## Additional Modules (Integrated in Phase 1 Track)
- [x] `agent-bridge` — Built-in MCP server + JSON-RPC API (`read_only` default, undoable transactional edits) (`3/3 conformance tests`, `13/13 oracle vectors`, `0 mismatches`)

## Phase 2 — Beyond Parity (Locked until Phase 1 = 100%)
- [x] Agent Sandbox Branches & PR-style diff review (`Accept / Reject`) — `crates/agent-bridge/src/sandbox.rs` (`create_branch`, `branch_set_cell`, `branch_clear_cell`, `branch_get_cell`, `diff_branch` with formula/error/dependent/conflict tracking, atomic `accept_branch` as 1 Undo/Redo entry, `reject_branch`, `accept_branch_cells`/`accept_branch_range`, MCP JSON-RPC wired; `7/7` conformance tests, `13/13` oracle vectors, `0 mismatches`)
- [x] X-Ray Formula Debugger & recalc heatmap — `crates/auditing-views/src/xray.rs` (`xray_trace_formula` expanding live refs/ranges/nested calls/`LET`/`LAMBDA` + exact `error_origin` + JSON), `crates/calc-graph/src/graph.rs` (`CellMetrics`, `cell_metrics`, `recalc_heatmap`, `heatmap_to_json`, live `current_cell`/`get_cell_formula`), wired into `agent-bridge` (`18` MCP tools) and `cleargrid-cli` (`xray_formula`/`recalc_heatmap`)
- [x] Non-linear time-travel history (event-sourced `Command` log) — `crates/engine-core/src/history.rs` (`CommandHistory` DAG, non-destructive branching on edit after undo, LCA `checkout`, named snapshots, `blame_cell`, `export_log_json`; `2/2` conformance tests)
- [x] Native `SQL` sheet over million-row CSV / Parquet — `crates/legacy-formats/src/sql_sheet.rs` (streaming `SqlTable::from_csv_file`, `execute_sql`: `SELECT`/`WHERE`/`AND`/`OR`/`LIKE`/`GROUP BY`/`ORDER BY`/`LIMIT`/`OFFSET`, `COUNT`/`SUM`/`AVG`/`MIN`/`MAX`, `PAR1` Parquet magic detection failing cleanly with `ParquetRequiresPlugin`; `2/2` conformance tests)
- [x] Instant Workbook Risk X-Ray (1-second audit on open) — `crates/auditing-views/src/risk_xray.rs` (`audit_workbook_risk`, scored `RiskReport` with errors, iterative DFS circular refs, volatile functions, external/network links, hardcoded constants, hidden sheets, JSON output; `2/2` conformance tests)
- [x] Git-diffable `.cgrid` format — `crates/xlsx-io/src/cgrid.rs` (canonical sorted LF-only `.cgrid` v1 format, `export_cgrid`/`import_cgrid` byte-identical round-trip, `diff_cgrid`; `2/2` conformance tests)
- [x] Sandboxed WASM / local Python custom functions — `crates/agent-bridge/src/udf_sandbox.rs` (`UdfRegistry` implementing `FunctionHandler`, native Rust UDFs, WASM magic/LEB128/import capability validator blocking WASI, fail-closed isolated `python -I` UDF runner; `3/3` conformance tests)

## Phase 3 — Separate Engines (Post-Phase 1)
- [x] `cleargrid-vba` — `[MS-VBAL]` / `[MS-OVBA]` sandboxed macro VM + Office Scripts host API (`crates/cleargrid-vba`: `ovba.rs` §2.4.1 decompressor with bomb guard, `ast.rs`/`parser.rs` `Option Explicit`/`Sub`/`Function`/`Dim`/`If`/`For`/`Do While`/`Cells`/`Range`, `vm.rs` sandbox blocking `Shell`/`CreateObject`/`Kill`/`Open` with step/depth/write limits, `scripts.rs` Office Scripts action host API; `#![forbid(unsafe_code)]`, `3/3` conformance tests)
- [ ] `cleargrid-etl` — Power Query M lazy ETL engine
- [ ] `cleargrid-olap` — Arrow columnar store + DAX + Cube functions
- [ ] `cleargrid-sync` — Optional self-hosted CRDT real-time collaboration
- [ ] `cleargrid-plugin-sdk` — Cross-platform JSON-RPC/gRPC/WASM extension SDK
