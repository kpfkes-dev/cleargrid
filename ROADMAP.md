# ClearGrid Roadmap

Progress: **Completed: 0/14 — In Progress: `engine-core` (awaiting MSVC/MinGW linker for `cargo test` + `oracle_diff.py`)**

## Phase 0 — Bootstrap
- [x] Git repository, `.gitignore`, workspace scaffold, clean-room agents/rules, oracle runner, README, licenses

## Phase 1 — Maximum Clean-Room Parity (14 Modules)
- [/] `engine-core` — Sparse tiled grid (`1,048,576 x 16,384`), sheets, `CellValue`, A1/R1C1, 3D refs, named ranges (`spec` + `firewall: PASS` + conformance tests + impl committed on `feat/engine-core`; blocked on `link.exe` to execute `cargo test` & `oracle_diff.py`)
- [ ] `formula-parser` — Lexer, AST, precedence, `@` implicit intersection, array literals, structured refs
- [ ] `calc-graph` — Dependency DAG, topological/parallel wave eval, cycles, iterative mode, volatility, spill
- [ ] `functions-core` — 478+ ECMA-376 & modern functions (Math, Stats, Logical, Lookup, Text/Regex, Date, Financial, Info, DB, Eng, Compat, Web/Import, Subtotal, Dynamic Arrays/LAMBDA)
- [ ] `i18n-locales` — Multi-language UI, bidirectional localized formulas, RTL mirroring, CJK/IME, CLDR separators
- [ ] `xlsx-io` — Lossless ECMA-376 `.xlsx`/`.xltx` round-trip, `xl/metadata.xml` (`cm`), Agile Encryption AES-256, XML Maps
- [ ] `legacy-formats` — `[MS-XLS]` `.xls`, `[MS-XLSB]` `.xlsb`, `.ods`, XML 2003, CSV/TSV/Fixed-Width wizard
- [ ] `formatting-print-review` — Number format engine, styles, print/PDF/A, metric-compatible fallback fonts, comments, protection
- [ ] `settings-engine` — App & workbook options (calc mode, iterative, A1/R1C1, 1900/1904, recovery, themes, keybinds)
- [ ] `analytics-solver` — Goal Seek, Data Tables, Scenario Manager, Solver (Simplex/NLP), Analysis ToolPak
- [ ] `auditing-views` — Precedents/dependents, Show Formulas, Evaluate Formula, Watch Window, error flags, views, status aggregates
- [ ] `ui-grid` — Native GPU virtualized grid (60–120 FPS), ribbon UX, Command Palette, formula bar, Flash Fill, checkboxes, shortcuts
- [ ] `tables-charts` — Tables, AutoFilter, Data Validation, CondFmt (`priority`/`stopIfTrue`/`dxf`), Pivot Tables, Slicers, Sparklines, Charts
- [ ] `parity-hardening` — Stress/fuzz suite, 100k+ row & 100MB+ `.xlsx` benchmarks, cold-start/RAM/binary size gates, gap sweep

## Additional Modules (Integrated in Phase 1 Track)
- [ ] `agent-bridge` — Built-in MCP server + JSON-RPC API (`read_only` default, undoable transactional edits)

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
