<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/logo.svg">
    <img src="docs/assets/logo.svg" alt="ClearGrid logo" width="380">
  </picture>
</p>

<p align="center">
  Offline-first pure-Rust spreadsheet for formula auditing and safe <code>.xlsx</code> editing (<code>#![forbid(unsafe_code)]</code>).
</p>

<p align="center">
  <a href="https://github.com/kpfkes-dev/cleargrid/actions/workflows/release.yml"><img src="https://github.com/kpfkes-dev/cleargrid/actions/workflows/release.yml/badge.svg" alt="Release CI"></a>
  <a href="https://github.com/kpfkes-dev/cleargrid/releases/tag/v0.3.0-alpha"><img src="https://img.shields.io/badge/release-v0.3.0--alpha-orange.svg" alt="v0.3.0-alpha"></a>
  <img src="https://img.shields.io/badge/rust-1.85%2B-informational.svg" alt="Rust 1.85+">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green.svg" alt="License MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/unsafe-forbid-blue.svg" alt="Forbid Unsafe">
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#highlights">Highlights</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="https://github.com/kpfkes-dev/cleargrid/issues">Issues</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/workbook_dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/workbook_light.png">
    <img src="docs/screenshots/workbook_light.png" alt="ClearGrid Studio workbook view" width="960">
  </picture>
</p>

---

## Download

**Current pre-release:** [`v0.3.0-alpha`](https://github.com/kpfkes-dev/cleargrid/releases/tag/v0.3.0-alpha) (alpha builds are published as pre-releases and may not appear as "Latest" in the GitHub sidebar).

- **Windows:** `cleargrid-studio.exe` (`ClearGrid-Studio.exe` in tagged releases) built by [`.github/workflows/release.yml`](.github/workflows/release.yml)
- **Linux:** `ClearGrid.Studio_0.3.0-alpha_amd64.AppImage` (+ `.zsync` and `.sha256`) built by [`.github/workflows/linux-appimage.yml`](.github/workflows/linux-appimage.yml)
- **CLI & experimental client:** `cleargrid-cli` (headless CI oracle) and `cleargrid-desktop` (lightweight `egui` client) built alongside Studio in `release.yml`

---

<a id="highlights"></a>
## Why ClearGrid

- **Risk X-Ray:** On open, scans workbooks and emits a scored report covering circular references, volatile functions, hardcoded constants in formulas, external links, hidden sheets, and cell errors.
- **X-Ray Step Debugger:** Steps through nested expressions, `LET`/`LAMBDA`, ranges, and exact error origins with live Precedents/Dependents SVG arrows and a recalc heatmap.
- **Git-diffable `.cgrid`:** Exports workbooks to a canonical, sorted, LF-only text format for clean pull request diffs, paired with a branch sandbox for atomic `Accept` / `Reject` review of AI/agent edits.
- **`cleargrid-cli`:** Runs headless workbook checks and formula evaluation in CI with zero UI dependencies and a built-in MCP/JSON-RPC interface.

### What a silent formula break looks like in `.cgrid`

Replacing a live formula (`B1 f A1*2` with cached result `20`) with a hardcoded `20` shows up as a 3-line diff in git:

```diff
 # ClearGrid .cgrid v1
 kind=xlsx
 date_system=1900
 name workbook TaxRate =0.2
 [sheet:Sheet1]
 A1 n 10
-B1 f A1*2
-B1 v n 20
+B1 n 20
```

---

## Architecture

```mermaid
flowchart TB
    subgraph Core["ClearGrid Rust Core (14 crates)"]
        direction LR
        Engine["engine-core · formula-parser · calc-graph · functions-core"]
        IO["xlsx-io · legacy-formats · formatting-print-review · settings-engine"]
        Analysis["analytics-solver · auditing-views · tables-charts · i18n-locales · ui-grid · agent-bridge"]
    end

    Studio["cleargrid-studio (Primary UI: Tauri v2, offline)"]
    Desktop["cleargrid-desktop (Experimental: egui / glow)"]
    CLI["cleargrid-cli (Headless CI & MCP oracle)"]

    Core --> Studio
    Core --> Desktop
    Core --> CLI
```

Five additional Phase 3 crates (`cleargrid-vba`, `cleargrid-etl`, `cleargrid-olap`, `cleargrid-sync`, `cleargrid-plugin-sdk`) sit in the workspace as standalone experimental prototypes with unit tests. They are **not wired** into `cleargrid-studio`, `cleargrid-desktop`, or `cleargrid-cli`.

---

## Verified Status

| Metric | Result | Source / Command |
|---|---|---|
| Workspace crates | `22` (`14` core, `3` binaries, `5` unwired Phase 3) | `Cargo.toml` |
| Rust tests (`173` `#[test]` attrs) | `172 passed, 0 failed, 1 ignored` (`83` targets) | `cargo test --workspace --locked --offline` |
| Built-in function catalog | `505` unique functions | `crates/cleargrid-desktop/src/fn_catalog.rs` |
| Studio i18n key parity | `9/9` locales, `591/591` keys (`missing=0, extra=0`) | `node scripts/check_i18n_parity.mjs` |
| Black-box `EXCEL.EXE` COM parity | `50/50 MATCH, 0 DIFF` | `python scripts/parity_harness/run_parity.py` |
| Dirty `.xlsx` stress corpus (`100` books) | `100/100` open/save/Excel reopen, `92/100` formula value parity, `0` panics | [docs/xlsx_corpus_100_report.md](docs/xlsx_corpus_100_report.md) |
| Strict display parity (corpus) | `66/90` display-comparable files | [docs/xlsx_corpus_100_report.md](docs/xlsx_corpus_100_report.md) |

The single ignored Rust test (`tests::roundtrip_xlsx_for_excel_com_check`) is invoked directly by `scripts/parity_harness/run_parity.py` with `CLEARGRID_RT_IN`/`OUT`.

---

<details>
<summary><strong>What Works Today</strong></summary>

- **Calculation engine:** 505 catalog functions, dynamic arrays and spill (`#SPILL!` when blocked), `LET`/`LAMBDA`, `GROUPBY`/`PIVOTBY`, 9 exact Excel error codes, and 1900/1904 date systems.
- **Auditing and safe editing:** Risk X-Ray audit badge, X-Ray step debugger, Precedents/Dependents SVG arrows, recalc heatmap, non-linear command history, `.cgrid` export/import/diff, and Agent PR-Diff drawer (`Accept` / `Reject` as one undo frame).
- **Studio UI (`cleargrid-studio`, primary):** Offline Tauri v2 desktop app (zero external CDN requests), Backstage (`Home`, `Info`, `New`, `Open`, `Save As`, `Export`, `Print`, `Options` with 12 panels), 10 ribbon tabs, 2D row + column virtualized grid, `F2`/`F4` editing, autocomplete, OS clipboard TSV sync, AutoFilter, freeze panes (`#666666` divider), undo/redo, fill-handle series drag, Goal Seek, PivotTable Fields pane, and 8 draggable/resizable SVG chart types.
- **UI Parity Wave 1:** 19-item Borders menu with shared `.b-edge` edge rendering, 4-tier color palette, live number format previews, selection mini-toolbar, and ECMA-376 `.xlsx` border/style round-trip.
- **File I/O:** `.xlsx` round-trip verified against live `EXCEL.EXE` (`CorruptLoad=0`) for formulas, cached values, built-in `numFmtId` reuse, fonts, fills, 4-edge borders, alignment, comments, data validations, hyperlinks, tables, sheet protection, row heights, rich-text shared strings, conditional formatting, AutoFilter, freeze panes, column widths, array formulas, and multi-series charts. Also supports `.cgrid`, `.csv`, and `.tsv`.
- **Localization:** `en`, `ru`, `uk`, `de`, `fr`, `es`, `ar` (RTL chrome), `ja`, and `zh` at `591/591` key parity.
- **Packaging:** Linux AppImage ships with freedesktop `Categories=Office;Spreadsheet;`, `X-AppImage-*` metadata, `.upd_info`, and `.zsync`.

</details>

<a id="screenshots"></a>
<details>
<summary><strong>All Screenshots</strong></summary>

<p align="center">
  <img src="docs/assets/demo.gif" alt="ClearGrid Studio live walkthrough: borders, context menu, dynamic array spill, chart resize, and X-Ray debugger" width="900">
</p>

| Light Theme | Dark Theme |
|---|---|
| ![Workbook Light](docs/screenshots/workbook_light.png) | ![Workbook Dark](docs/screenshots/workbook_dark.png) |

| 4-Edge Outside Borders | Trace Precedents SVG Arrows |
|---|---|
| ![Outside Borders](docs/screenshots/outside_border.png) | ![Trace Precedents](docs/screenshots/s2_trace_precedents.png) |

| Backstage Options (12 Panels) | Russian UI (`ru`) |
|---|---|
| ![Backstage Options](docs/screenshots/backstage_options.png) | ![Russian UI](docs/screenshots/workbook_ru.png) |

| Arabic RTL (`ar`) | Bar Chart |
|---|---|
| ![Arabic RTL](docs/screenshots/options_ar_rtl.png) | ![Bar Chart](docs/screenshots/s2_barchart_no_filter.png) |

</details>

<details>
<summary><strong>Early Alpha Limitations</strong></summary>

- **Two frontends, unequal maturity:** `cleargrid-studio` (Tauri v2) is the primary UI. `cleargrid-desktop` (`egui`/`glow`) is an experimental lightweight client sharing the same core engine.
- **Unwired Phase 3 crates:** `cleargrid-vba`, `cleargrid-etl`, `cleargrid-olap`, `cleargrid-sync`, and `cleargrid-plugin-sdk` are standalone prototypes with unit tests only; do not treat them as shipped features.
- **Remaining corpus formula diffs (`92/100`):** 8 synthetic workbooks still differ from Excel on values across 3 root causes:
  - Structured table references `Table[Column]` (5 files)
  - `INDIRECT` / `OFFSET` range and blank-reference edge cases (2 files)
  - `SUBTOTAL(109)` over hidden rows, where Studio drops `hidden_rows`/`hidden_cols`/`merges` on open and round-trip (2 files; 1 overlaps with structured refs)
- **Strict display parity (`66/90`):** Host Excel locale separators and date/time/duration number formats on formula results still differ from ClearGrid's en-US display output.
- **DOM grid ceiling in Studio:** 2D row/column virtualization helps, but aggressive jump-scrolling in WebView2 hits HTML `<table>` reflow limits. Locked 60+ FPS requires moving the grid to `<canvas>`.
- **Monolith files in Studio:** `crates/cleargrid-studio/src/studio_state.rs` (`6,015` lines) and `crates/cleargrid-studio/ui/app.js` (`3,869` lines) still need splitting before larger refactors.
- **Synthetic corpus only so far:** The 100-workbook corpus is clean-room generated. Testing against a real public `.xlsx` corpus is pending.
- **Arabic RTL grid direction:** Chrome, ribbon, formula bar, sheet tabs, and status bar mirror RTL (`dir="rtl"`). The grid container stays LTR so column letters, sticky headers, charts, and trace arrows stay aligned.
- **OOXML scope:** Common structures round-trip cleanly, not every ECMA-376 extension (no PivotTable caches, slicers, SmartArt, or macro execution in Studio).
- **Offline sandbox:** `WEBSERVICE` / `IMPORT*` stay disabled offline by design.
- **Linux AppImage:** Experimental CI build; verified on Ubuntu 26.10 / GNOME 51.0 (Wayland) by [@xmha97](https://github.com/xmha97).

</details>

<details>
<summary><strong>Build &amp; Test from Source</strong></summary>

```powershell
# Run workspace tests (locked, offline)
cargo test --workspace --locked --offline

# Verify Studio i18n key parity (9 locales)
node scripts/check_i18n_parity.mjs

# Run Excel COM parity harness (requires Excel on Windows)
python scripts/parity_harness/run_parity.py

# Build release binaries
cargo build --release -p cleargrid-cli -p cleargrid-desktop -p cleargrid-studio
```

Release artifacts are built by [`.github/workflows/release.yml`](.github/workflows/release.yml) and [`.github/workflows/linux-appimage.yml`](.github/workflows/linux-appimage.yml).

For historical reference, **pre-Wave 1 Windows 11 baseline measurements** recorded:
- `cleargrid-studio`: `27.64 MB` WS host process (`387.01 MB` WS / `248.57 MB` Private across 7 WebView2 processes); `34.8-40.5 FPS` jump-scroll on `1000x50` DOM grid.
- `cleargrid-desktop`: `87.30 MB` WS / `87.91 MB` Private total RAM.

</details>

---

## Documentation Map

| File | Audience / Purpose |
|---|---|
| [README.md](README.md) | Overview, downloads, architecture, and verified status for users and evaluators |
| [ROADMAP.md](ROADMAP.md) | Active priorities, completed milestones, versioning policy, and unwired Phase 3 status |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Setup steps, clean-room PR rules, and ways to contribute |
| [AGENTS.md](AGENTS.md) | Repository invariants, commands, and clean-room rules for AI coding agents |

## Good First Issues

- **Structured table references (`Table[Column]`):** Closes 5 of the 8 remaining corpus diffs.
- **`INDIRECT` / `OFFSET` edge cases:** Closes 2 corpus diffs.
- **`SUBTOTAL(109)` and hidden rows/cols/merges:** Preserve metadata on Studio open/round-trip (closes 2 corpus diffs).
- **`<canvas>` grid renderer in Studio:** Replace the DOM `<table>` grid to clear the WebView2 reflow ceiling.
- **Real public `.xlsx` corpus:** Add redistributable real-world `.xlsx` test files alongside the synthetic corpus.

## Clean-Room Boundary

Original branding, vector icons (`docs/assets/`, `crates/cleargrid-studio/ui/icons.js`), and clean-room implementation. No copied proprietary code, trademarks, or third-party office suite assets. See [.agents/rules/clean-room-boundary.md](.agents/rules/clean-room-boundary.md).

## License

Dual-licensed under [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
