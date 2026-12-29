# ClearGrid Roadmap

Progress: **22 workspace crates (`14` core + `3` binaries + `5` unwired Phase 3 prototypes) | `191 passed, 0 failed, 1 ignored` (`85` test targets, `192` `#[test]` attrs) | `505` catalog functions | `710/710` i18n keys (`9/9` locales) | `50/50 MATCH, 0 DIFF` Excel COM parity | `100/100` dirty `.xlsx` open/save/Excel reopen (`98/100` formula parity, `68/90` display match, `0` panics)**

## Versioning Policy
- Current workspace version: **`v0.3.0-alpha`** (`Cargo.toml` + `crates/cleargrid-studio/tauri.conf.json`).
- Releases stay on **`v0.x.y-alpha`** (and later `beta`/`rc`) until stable production readiness.
- Historical tags `v1.0.0`, `v1.0.1`, `v1.1.0`, and `v1.2.0` (2026-12-25) are archived early experiments. They are intentionally preserved as git history and do not represent a stable v1 release.

## Next Priorities (Active Focus)
1. [ ] **Split Studio monoliths:** decompose `crates/cleargrid-studio/src/studio_state.rs` (`6,015` lines) and `crates/cleargrid-studio/ui/app.js` (`3,869` lines) into focused modules without changing behavior.
2. [ ] **`<canvas>` grid renderer in Studio:** replace DOM `<table>` rendering to remove WebView2 layout reflow limits and reach locked 60+ FPS scrolling.
3. [ ] **Real public `.xlsx` corpus:** expand verification beyond the 100 clean-room generated stress workbooks with redistributable real-world `.xlsx` files.
4. [ ] **Core corpus parity gaps (closes remaining 2/100 diffs):**
   - [x] Structured table references (`Table[Column]`) in ListObject formulas (`008`, `047`, `067`, `070`, `050`).
   - [ ] `INDIRECT` / `OFFSET` range and blank-reference semantics (2 files: `015`, `016`).
   - [x] `SUBTOTAL(109)` over hidden rows and preserving `hidden_rows` / `hidden_cols` / `merges` on Studio open and round-trip (`044`, `050`), plus `<autoFilter>` child XML preservation.
5. [ ] **Display formatting parity (`68/90` strict):** apply date/time/duration number formats to formula results and handle locale-aware decimal/thousands display cleanly.

## Phase 0 - Bootstrap
- [x] Git repository, `.gitignore`, workspace scaffold, clean-room agents/rules, oracle runner, README, licenses

## Phase 1 - Core Parity (14 Modules + Studio/Desktop)
- [x] `engine-core` - Sparse tiled grid (`1,048,576 x 16,384`), sheets, `CellValue`, A1/R1C1, 3D refs, named ranges
- [x] `formula-parser` - Lexer, AST, precedence, `@` implicit intersection, array literals, structured ref syntax
- [x] `calc-graph` - Dependency DAG, topological/parallel wave eval, cycles, iterative mode, volatility, spill
- [x] `functions-core` - Core 10-category registry + extended packs: **505 unique catalog functions** (`crates/cleargrid-desktop/src/fn_catalog.rs`)
- [x] `i18n-locales` - Multi-language UI, bidirectional localized formulas, RTL mirroring, CJK/IME, CLDR separators (`9/9` Studio locales at `710/710` keys)
- [x] `xlsx-io` - ECMA-376 `.xlsx`/`.xltx` ZIP (method 0 & method 8 DEFLATE read/write), `sharedStrings.xml`, `metadata.xml`, security guards, common OOXML passthrough, `xmlMaps.xml`, `[MS-OFFCRYPTO]` Agile AES-256-CBC decryption
- [x] `legacy-formats` - CSV/TSV/Fixed-Width, SpreadsheetML 2003 XML, BIFF8 framing, XLSB VLQ framing, ODS value typing
- [x] `formatting-print-review` - 4-section number format engine, conditions, colors, dates/elapsed `[h]:mm:ss`, font fallbacks, print headers/footers, protection & threaded comments
- [x] `settings-engine` - App & workbook options (calc mode, iterative, A1/R1C1, 1900/1904, recovery, themes, keybinds)
- [x] `analytics-solver` - Goal Seek, Data Tables, Scenario Manager, Solver (Two-Phase Simplex, MILP/Binary branch-and-bound, box-constrained NLP), Analysis ToolPak
- [x] `auditing-views` - Precedents/dependents, Show Formulas, Evaluate Formula stepper, Watch Window, error flags, views, status aggregates
- [x] `ui-grid` - Headless virtualized grid model, ribbon UX, Command Palette, formula bar, Flash Fill, checkboxes, shortcuts
- [x] `tables-charts` - Tables, AutoFilter, Data Validation, CondFmt (`priority`/`stopIfTrue`/`dxf`), Pivot Tables, Slicers, Sparklines, Charts
- [x] `agent-bridge` - Built-in MCP server + JSON-RPC API (`read_only` default, undoable transactional edits)
- [x] `cleargrid-studio` - Primary Tauri v2 offline UI (`#![forbid(unsafe_code)]`, `505` functions, OS clipboard TSV, dynamic array spill, 2D row+column virtualization, `9/9` locales at `710/710` keys, Windows + Linux AppImage CI with `Categories=Office;Spreadsheet;`)
- [x] `cleargrid-desktop` - Experimental lightweight `egui`/`glow` desktop client sharing the core engine
- [x] `parity-hardening` - Stress/fuzz suite, `50/50 MATCH, 0 DIFF` black-box `EXCEL.EXE` COM parity harness, `phase1-audit-hardening`
- [x] **Corpus Wave 1 (`docs/xlsx_corpus_100_report.md`)** - `100/100` open without errors (`0` panics), `100/100` round-trip saved, `100/100` reopened in live `EXCEL.EXE` (`CorruptLoad=0`), `92/100` formula value parity (`fix/corpus-wave-1`, merged at `dfbadd2`)
- [x] **Corpus Wave 2 (structured refs + hidden rows/cols/merges + `<autoFilter>` children)** - `98/100` formula value parity, `68/90` display match (`008`, `044`, `047`, `050`, `067`, `070` resolved; only `015` / `016` remain)
- [x] **UI Parity Wave 1 (`feat/ui-parity-wave1`, merged at `3850216`)** - 19-item Borders menu (presets + draw/erase + color/style submenus + More Borders), `.b-edge` shared border edges, 4-tier color palette, live number format previews, selection mini-toolbar, freeze divider `#666666`

## Phase 2 - Formula Auditing & Safe Editing (Shipped in Core / Studio)
- [x] Agent Sandbox Branches & PR-style diff review (`Accept / Reject`) - `crates/agent-bridge/src/sandbox.rs`
- [x] X-Ray Formula Debugger & recalc heatmap - `crates/auditing-views/src/xray.rs`, `crates/calc-graph/src/graph.rs`
- [x] Non-linear time-travel history (event-sourced `Command` log) - `crates/engine-core/src/history.rs`
- [x] Native `SQL` sheet over streaming CSV (`PAR1` Parquet fails cleanly) - `crates/legacy-formats/src/sql_sheet.rs`
- [x] Instant Workbook Risk X-Ray (1-second audit on open) - `crates/auditing-views/src/risk_xray.rs`
- [x] Git-diffable `.cgrid` format - `crates/xlsx-io/src/cgrid.rs`
- [x] Sandboxed WASM / local Python custom function validator - `crates/agent-bridge/src/udf_sandbox.rs`

## Phase 3 - Planned / Experimental (Not Wired)
> Standalone prototype crates exist in `Cargo.toml` with `3` unit tests each, but none of them are referenced by `cleargrid-studio`, `cleargrid-desktop`, or `cleargrid-cli`.

- [ ] `cleargrid-vba` *(planned / experimental, not wired)* - `[MS-VBAL]` / `[MS-OVBA]` sandboxed macro VM prototype
- [ ] `cleargrid-etl` *(planned / experimental, not wired)* - Power Query M lazy ETL prototype
- [ ] `cleargrid-olap` *(planned / experimental, not wired)* - Arrow columnar store + DAX + Cube prototype
- [ ] `cleargrid-sync` *(planned / experimental, not wired)* - Self-hosted CRDT collaboration prototype
- [ ] `cleargrid-plugin-sdk` *(planned / experimental, not wired)* - JSON-RPC / WASM extension SDK prototype

## Release Infrastructure
- [x] `.github/workflows/release.yml` - Builds `cleargrid-cli`, `cleargrid-desktop`, and `cleargrid-studio` across Windows (`x86_64`), Linux (`x86_64`), and macOS (`aarch64`, `x86_64`) with SHA-256 checksums
- [x] `.github/workflows/linux-appimage.yml` - Experimental Linux AppImage build with `Categories=Office;Spreadsheet;`, `X-AppImage-*` metadata, `.upd_info`, and `.zsync`
