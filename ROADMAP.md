# ClearGrid Roadmap

Progress: **Completed: 14/14 Base + `agent-bridge` — Remaining gaps: `functions-core-extended-478`, `xlsx-agile-encryption-xmlmaps`, `solver-phase1-nlp-integer`, `evaluate-formula-stepper`, `ui-grid-gpu-window`**

## Phase 0 — Bootstrap
- [x] Git repository, `.gitignore`, workspace scaffold, clean-room agents/rules, oracle runner, README, licenses

## Phase 1 — Maximum Clean-Room Parity (14 Modules)
- [x] `engine-core` — Sparse tiled grid (`1,048,576 x 16,384`), sheets, `CellValue`, A1/R1C1, 3D refs, named ranges (`5/5 conformance tests`, `51/51 oracle vectors`, `0 mismatches`)
- [x] `formula-parser` — Lexer, AST, precedence, `@` implicit intersection, array literals, structured refs (`4/4 conformance tests`, `52/52 oracle vectors`, `0 mismatches`)
- [x] `calc-graph` — Dependency DAG, topological/parallel wave eval, cycles, iterative mode, volatility, spill (`6/6 conformance tests`, `41/41 oracle vectors`, `0 mismatches`)
- [x] `functions-core` — Core 10-category registry (~130 built-in functions, zero stubs) (`3/3 conformance tests`, `69/69 oracle vectors`, `0 mismatches`)
- [x] `functions-core-extended-pack` — Added `extended.rs` (trig/hyperbolic, `FACTDOUBLE`/`MULTINOMIAL`/`PERMUT`/`COMBINA`/`GAMMALN`, `NORM.*`/`EXPON.DIST`/`POISSON.DIST`/`BINOM.DIST`, `BESSELJ`/`BESSELI`, `CONVERT`, `EXACT`/`CLEAN`/`CHAR`/`CODE`/`UNICODE`/`UNICHAR`/`TEXTBEFORE`/`TEXTAFTER`/`BASE`/`DECIMAL`/`ERROR.TYPE`, `EFFECT`/`NOMINAL`/`PDURATION`/`RRI`/`SLN`/`SYD`); 232 total dispatch arms (`2/2 extended conformance tests`)
- [ ] gap: `functions-core-remaining-478` — Remaining catalog to reach 478+ parity floor (PCRE2 regex, `GROUPBY`/`PIVOTBY`, `LET`/`LAMBDA`, `FILTERXML`/`WEBSERVICE`/`IMPORT*`, bond/coupon financial suite, `BESSELY`/`BESSELK`, Database `D*`, remaining distributions)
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
- [x] `ui-grid-gpu-window` — Native OS window (`crates/cleargrid-desktop`, `wgpu 24` + `winit 0.30` + `fontdue`, `#![forbid(unsafe_code)]`), live grid/selection/formula bar/mouse/keyboard: `3.94 MB` stripped binary (target `<15 MB`), `1361.8 FPS` scroll bench (`0.73 ms/frame`)
- [ ] gap: `desktop-idle-ram-under-40mb` — Current `wgpu` DX12/Vulkan driver WorkingSet is `166.52 MB` (Private `195.43 MB`) vs `< 40 MB` budget; investigate software/OpenGL/Direct2D/lighter swapchain & backend flags
- [x] `tables-charts` — Tables, AutoFilter, Data Validation, CondFmt (`priority`/`stopIfTrue`/`dxf`), Pivot Tables, Slicers, Sparklines, Charts (`3/3 conformance tests`, `33/33 oracle vectors`, `0 mismatches`)
- [x] `parity-hardening` — Stress/fuzz suite, 100k+ row & 100MB+ `.xlsx` benchmarks, cold-start/RAM/binary size gates, gap sweep (`3/3 hardening tests`, `570/570 oracle vectors across 13 modules`, `0 mismatches`, `0 stubs`, `560.5 KB` stripped binary, `10.4 ms` avg cold start, `59.27 ms` 100k CSV)

## Additional Modules (Integrated in Phase 1 Track)
- [x] `agent-bridge` — Built-in MCP server + JSON-RPC API (`read_only` default, undoable transactional edits) (`3/3 conformance tests`, `13/13 oracle vectors`, `0 mismatches`)

## Phase 2 — Beyond Parity (Locked until Phase 1 = 100%)
- [ ] Agent Sandbox Branches & PR-style diff review (`Accept / Reject`)
- [ ] X-Ray Formula Debugger & recalc heatmap
- [ ] Non-linear time-travel history (event-sourced `Command` log)
- [ ] Native `SQL` sheet over million-row CSV / Parquet
- [ ] Instant Workbook Risk X-Ray (1-second audit on open)
- [ ] Git-diffable `.cgrid` format
- [ ] Sandboxed WASM / local Python custom functions

## Phase 3 — Separate Engines (Post-Phase 1)
- [ ] `cleargrid-vba` — `[MS-VBAL]` / `[MS-OVBA]` sandboxed macro VM + Office Scripts host API
- [ ] `cleargrid-etl` — Power Query M lazy ETL engine
- [ ] `cleargrid-olap` — Arrow columnar store + DAX + Cube functions
- [ ] `cleargrid-sync` — Optional self-hosted CRDT real-time collaboration
- [ ] `cleargrid-plugin-sdk` — Cross-platform JSON-RPC/gRPC/WASM extension SDK
