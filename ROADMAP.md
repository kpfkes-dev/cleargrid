# ClearGrid Roadmap

Progress: **22 workspace crates (`14` core + `3` binaries + `5` unwired Phase 3 prototypes) | `299 passed, 0 failed, 1 ignored` (`96` targets, `303` `#[test]` attrs incl. 3 `--features parquet`) | `505` catalog functions | `718/718` i18n keys (`9/9` locales) | `50/50 MATCH, 0 DIFF` Excel COM parity | Real 100 `.xlsx`: `100/100` open, `0` panics, `99/100` Excel RT (`CorruptLoad=0`), `93/100` clean all-pass, `31/35` formula files at 100%, `3,351/3,977` (`84.26%`) strict (`3,351/3,975` / `84.30%` excl. vol/loc) | Synthetic 100 `.xlsx`: `98/100` formula parity, `68/90` display match, DEFLATE `-76.9%` (`4.34x`)**

## Versioning Policy
- Current workspace version: **`v0.4.1-alpha`** (`Cargo.toml`, `crates/cleargrid-studio/tauri.conf.json`, `crates/cleargrid-studio/ui/views.js` fallback).
- Releases stay on **`v0.x.y-alpha`** (and later `beta`/`rc`) until stable production readiness.
- Historical tags `v1.0.0`, `v1.0.1`, `v1.1.0`, and `v1.2.0` (2026-12-25) are archived early experiments. They are intentionally preserved as git history and do not represent a stable v1 release.

## Next Priorities (Active Focus)
1. [ ] **Synthetic corpus remaining 2/100 diffs:** `INDIRECT` / `OFFSET` range and blank-reference semantics (`015`, `016`).
2. [ ] **Display formatting parity (`68/90` strict):** apply date/time/duration number formats to formula results and handle locale-aware decimal/thousands display cleanly.
3. [ ] **Good first issues (`#2`, `#8`, `#9`, `#13`):** expand real `.xlsx` regression tests, add AppStream `.appdata.xml` metadata to Linux AppImage, proofread `de`/`fr`/`es`/`ar`/`ja`/`zh` locales (`718/718`), and switch `cleargrid-studio` formatting to Excel half-away-from-zero rounding.
4. [ ] **Remaining real-corpus formula diffs:** host RU-locale `TEXT()`/`NUMBER` formatting (`044`, `038`), legacy range-scalar broadcasting (`041`), and `1e-9`..`1e-12` precision at `ROUND(...,12)` (`051`).

## Recently Completed (v0.4.0-alpha)
- [x] **Real corpus Priority 4: verbatim `chartsheets` & `drawings` + UTF-8 BOM + `ooxml_roundtrip` split (PR #38):** preserved `xl/chartsheets/*` (4 NY Fed books) and non-chart `xl/drawings/*` + `.rels` (POI `036`) byte-for-byte on round-trip, stripped leading UTF-8 BOM, and split `ooxml_roundtrip.rs` into `mod.rs`, `passthrough.rs`, and `sheets.rs`.
- [x] **Real corpus Priority 5: formula semantics (PR #39):** fixed `TEXT()` date/number formatting (+ `date1904`), `CONFIDENCE.T`/`F.DIST`/`NETWORKDAYS.INTL`/`AGGREGATE`, legacy CSE matrix arrays, `MDETERM`/`MINVERSE`, `SUBTOTAL(9)` AutoFilter exclusion, and `AVERAGE`/`VLOOKUP`/`#NULL!` edge cases (`docs/real_xlsx_corpus_100_report.md`). Moved corpus to `93/100` clean all-pass, `31/35` formula files at 100%, `3,351/3,977` (`84.26%`) strict (`3,351/3,975` / `84.30%` excl. vol/loc), `0` parse errors.
- [x] **Module cleanup: split `dispatch.rs` and `events.js` (PR #40):** decomposed `dispatch.rs` (`2,444` lines) into `src/studio_state/dispatch/` submodules (`data.rs`, `edit.rs`, `files_review.rs`, `format.rs`, `mod.rs`, `sheets_view.rs`), split `events.js` into `events_canvas.js`/`events_keyboard.js`/`events_menus.js`, and removed `DATE_1904_SYSTEM` `thread_local`.
- [x] **Real-world 100 `.xlsx` stress test + Top-3 fixes (`docs/real_xlsx_corpus_100_report.md`, `58cefd9`):** `100/100` open (`0` panics), `100/100` recalc & DEFLATE save, `99/100` live `EXCEL.EXE` round-trip (`CorruptLoad=0`, up from `79/98`; Office 16 opens `97/100` originals), `2,960/3,977` strict (`2,960/3,975` excl. vol/loc). Fixed stale `xl/calcChain.xml` stripping, `<dxfs>`/`<tableStyles>`/`<cellStyles>` preservation, UTF-8 BOM panic, `x:` SpreadsheetML prefix normalization, backslash ZIP entry normalization, `CHAR()` `1..=255` bounds, and XML 1.0 control-char stripping in `xml_escape`.
- [x] **Studio monolith split (PR #18, PR #19):** decomposed `app.js` into 17 flat ES modules (`ui/modules/`, `app.js` now `154` lines) and `studio_state.rs` into 10 submodules (`src/studio_state/`).
- [x] **`<canvas>` HiDPI grid renderer Stage 1 & Stage 2 (PR #27, PR #28):** replaced DOM `<table>` rendering and split into `canvas_geometry.js` (`566` lines), `canvas_paint.js` (`922` lines), and `canvas_grid.js` (`217` lines) with quadrant-clipped trace SVG arrows, freeze-aware `scrollCellIntoView`, text rotation, pattern fills, and accounting underlines. Measured `1.94 ms` avg @ `dpr 2.0` (`30,000` cells, `515.5 FPS`).
- [x] **Risk X-Ray v2 + `cleargrid-cli` PR-diff (PR #29):** deterministic JSON baseline ack (`RiskBaseline`), `diff --format markdown|json|text`, `xray`, exit codes `0/1/2/3`, and GitHub Actions example (`docs/examples/cleargrid-pr-diff.yml`).
- [x] **Low-token MCP tools + `stdio` server (PR #30):** `get_outline` (`-98.9%`), `read_range_compact` TSV+R1C1 (`-84.4%`, `E2:F201` `-99.8%`), `patch_cells` dry-run (`-98.6%`), and `cleargrid-cli mcp [file] [--read-write]`.
- [x] **Multi-sheet `JOIN` SQL v1 + Apache Arrow Parquet (PR #31, PR #32):** `INNER`/`LEFT [OUTER] JOIN ... ON`, `.cgrid` query persistence, `cleargrid-cli sql`, Studio SQL drawer (`+8` i18n keys -> `718/718`), and optional `--features parquet` (`parquet = "59"`, `arrow-array = "59"`, `UNCOMPRESSED`/`SNAPPY`/`ZSTD`/`GZIP`). `cleargrid-cli.exe`: `3.03 MiB` default / `6.57 MiB` with `--features parquet`.
- [x] **DEFLATE `.xlsx` write & `dataValidation` XML hardening (PR #24):** switched `write_zip_store` to `write_zip_deflate` (`-76.9%`, `4.34x` on 100-book corpus) and fixed self-closing/namespaced DV XML parsing.
- [x] **Typed row/col coordinates (PR #22):** `Row1`/`Row0`/`Col1`/`Col0`/`CellRange1` newtypes.

## Phase 0 - Bootstrap
- [x] Git repository, `.gitignore`, workspace scaffold, clean-room agents/rules, oracle runner, README, licenses

## Phase 1 - Core Parity (14 Modules + Studio/Desktop)
- [x] `engine-core` - Sparse tiled grid (`1,048,576 x 16,384`), sheets, `CellValue`, A1/R1C1, 3D refs, named ranges
- [x] `formula-parser` - Lexer, AST, precedence, `@` implicit intersection, array literals, structured ref syntax
- [x] `calc-graph` - Dependency DAG, topological/parallel wave eval, cycles, iterative mode, volatility, spill
- [x] `functions-core` - Core 10-category registry + extended packs: **505 unique catalog functions** (`crates/cleargrid-desktop/src/fn_catalog.rs`)
- [x] `i18n-locales` - Multi-language UI, bidirectional localized formulas, RTL mirroring, CJK/IME, CLDR separators (`9/9` Studio locales at `718/718` keys)
- [x] `xlsx-io` - ECMA-376 `.xlsx`/`.xltx` ZIP (method 0 & method 8 DEFLATE read/write), `sharedStrings.xml`, `metadata.xml`, security guards, common OOXML passthrough, `xmlMaps.xml`, `[MS-OFFCRYPTO]` Agile AES-256-CBC decryption
- [x] `legacy-formats` - CSV/TSV/Fixed-Width, SpreadsheetML 2003 XML, BIFF8 framing, XLSB VLQ framing, ODS value typing, SQL `JOIN` v1, optional Arrow Parquet reader (`--features parquet`)
- [x] `formatting-print-review` - 4-section number format engine, conditions, colors, dates/elapsed `[h]:mm:ss`, font fallbacks, print headers/footers, protection & threaded comments
- [x] `settings-engine` - App & workbook options (calc mode, iterative, A1/R1C1, 1900/1904, recovery, themes, keybinds)
- [x] `analytics-solver` - Goal Seek, Data Tables, Scenario Manager, Solver (Two-Phase Simplex, MILP/Binary branch-and-bound, box-constrained NLP), Analysis ToolPak
- [x] `auditing-views` - Precedents/dependents, Show Formulas, Evaluate Formula stepper, Watch Window, error flags, views, status aggregates
- [x] `ui-grid` - Headless virtualized grid model, ribbon UX, Command Palette, formula bar, Flash Fill, checkboxes, shortcuts
- [x] `tables-charts` - Tables, AutoFilter, Data Validation, CondFmt (`priority`/`stopIfTrue`/`dxf`), Pivot Tables, Slicers, Sparklines, Charts
- [x] `agent-bridge` - Built-in MCP server + JSON-RPC API (`read_only` default, undoable transactional edits, low-token tools)
- [x] `cleargrid-studio` - Primary Tauri v2 offline UI (`#![forbid(unsafe_code)]`, HiDPI `<canvas>` grid, `505` functions, OS clipboard TSV, dynamic array spill, SQL drawer, `9/9` locales at `718/718` keys, Windows + Linux AppImage CI with `Categories=Office;Spreadsheet;`)
- [x] `cleargrid-desktop` - Experimental lightweight `egui`/`glow` desktop client sharing the core engine
- [x] `parity-hardening` - Stress/fuzz suite, `50/50 MATCH, 0 DIFF` black-box `EXCEL.EXE` COM parity harness, `phase1-audit-hardening`
- [x] **Corpus Wave 1 (`docs/xlsx_corpus_100_report.md`)** - `100/100` open without errors (`0` panics), `100/100` round-trip saved, `100/100` reopened in live `EXCEL.EXE` (`CorruptLoad=0`), `92/100` formula value parity (`fix/corpus-wave-1`, merged at `dfbadd2`)
- [x] **Corpus Wave 2 (structured refs + hidden rows/cols/merges + `<autoFilter>` children)** - `98/100` formula value parity, `68/90` display match (`008`, `044`, `047`, `050`, `067`, `070` resolved; only `015` / `016` remain)
- [x] **UI Parity Wave 1 & Wave 2 (`feat/ui-parity-wave1`, `feat/ui-parity-wave2`)** - 19-item Borders menu, `.b-edge` shared border edges, 4-tier color palette, live number format previews, selection mini-toolbar, popovers, DV modal, filter headers, Format Cells polish

## Phase 2 - Formula Auditing & Safe Editing (Shipped in Core / Studio / CLI)
- [x] Agent Sandbox Branches & PR-style diff review (`Accept / Reject`) - `crates/agent-bridge/src/sandbox.rs`
- [x] X-Ray Formula Debugger & recalc heatmap - `crates/auditing-views/src/xray.rs`, `crates/calc-graph/src/graph.rs`
- [x] Non-linear time-travel history (event-sourced `Command` log) - `crates/engine-core/src/history.rs`
- [x] Native `SQL` sheet with multi-sheet `JOIN` v1 & optional Arrow Parquet (`--features parquet`) - `crates/legacy-formats/src/sql_sheet.rs`
- [x] Instant Workbook Risk X-Ray v2 + baseline ack - `crates/auditing-views/src/risk_xray.rs`
- [x] Git-diffable `.cgrid` format + saved SQL query persistence - `crates/xlsx-io/src/cgrid.rs`
- [x] Sandboxed WASM / local Python custom function validator - `crates/agent-bridge/src/udf_sandbox.rs`
- [x] Low-token MCP `stdio` server - `crates/agent-bridge/src/compact.rs`, `crates/cleargrid-cli/src/mcp.rs`

## Phase 3 - Planned / Experimental (Not Wired)
> Standalone prototype crates exist in `Cargo.toml` with `3` unit tests each, but none of them are referenced by `cleargrid-studio`, `cleargrid-desktop`, or `cleargrid-cli`.

- [ ] `cleargrid-vba` *(planned / experimental, not wired)* - `[MS-VBAL]` / `[MS-OVBA]` sandboxed macro VM prototype
- [ ] `cleargrid-etl` *(planned / experimental, not wired)* - Power Query M lazy ETL prototype
- [ ] `cleargrid-olap` *(planned / experimental, not wired)* - Arrow columnar store + DAX + Cube prototype
- [ ] `cleargrid-sync` *(planned / experimental, not wired)* - Self-hosted CRDT collaboration prototype
- [ ] `cleargrid-plugin-sdk` *(planned / experimental, not wired)* - JSON-RPC / WASM extension SDK prototype

## Release Infrastructure
- [x] `.github/workflows/ci.yml` - Runs `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`, `cargo test --workspace --locked --offline`, `--features parquet` tests, `node scripts/check_i18n_parity.mjs`, and `node --check` on Studio JS
- [x] `.github/workflows/release.yml` - Builds `cleargrid-cli`, `cleargrid-desktop`, and `cleargrid-studio` across Windows (`x86_64`), Linux (`x86_64`), and macOS (`aarch64`, `x86_64`) with SHA-256 checksums
- [x] `.github/workflows/linux-appimage.yml` - Experimental Linux AppImage build with `Categories=Office;Spreadsheet;`, `X-AppImage-*` metadata, `.upd_info`, and `.zsync`
