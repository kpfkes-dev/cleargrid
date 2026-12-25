<p align="center">
  <img src="docs/assets/logo.svg" alt="ClearGrid — Desktop Spreadsheet Engine & Studio" width="420">
</p>

<p align="center">
  Native, clean-room spreadsheet engine and dual-frontend desktop suite built in Rust (<code>#![forbid(unsafe_code)]</code>).
</p>

---

## Architecture

```
                         +----------------------------------+
                         |        ClearGrid Rust Core       |
                         |  engine-core · formula-parser    |
                         |  calc-graph · functions-core     |
                         |  xlsx-io · legacy-formats        |
                         |  analytics-solver · agent-bridge |
                         |  auditing-views · settings-engine|
                         |  i18n-locales (9 locales, RTL)   |
                         +----------------+-----------------+
                                          |
                 +------------------------+------------------------+
                 |                                                 |
  +--------------v--------------+                   +--------------v--------------+
  |      cleargrid-studio       |                   |      cleargrid-desktop      |
  |   Tauri v2 + WebView2 UI    |                   |   egui / glow fallback UI   |
  | 100% offline CSS/JS/SVG     |                   |   Single native binary      |
  | Zero external CDN requests  |                   |   ~6.45 MB release EXE      |
  +-----------------------------+                   +-----------------------------+
```

- **Zero unsafe code:** workspace-wide `#![forbid(unsafe_code)]`.
- **Dual UI:** `cleargrid-studio` (Tauri v2 offline desktop UI matched to the 16-screen Stitch design system) + `cleargrid-desktop` (pure `egui`/`eframe` native fallback).
- **Offline bundle:** all CSS, inline SVG multi-tone icons, and app assets are compiled directly into `cleargrid-studio` with zero external CDN dependencies.

---

## What Works (Verified)

- **Formula engine (`functions-core` + `calc-graph`):** 505 built-in worksheet functions, dynamic arrays & spill, `LET`/`LAMBDA`, `GROUPBY`/`PIVOTBY`, 9 exact Excel error codes, 1900/1904 date systems.
- **Ribbon & Backstage:** `File` Backstage (`Home`, `Info`, `New` with inline SVG mini-grid previews, `Open`, `Save As`, `Export .xlsx/.cgrid/.csv/.tsv`, `Print`, `Options` with 12 categories & 9 locales including Arabic `RTL`), plus all 10 tabs (`Home`, `Insert`, `Draw`, `Page Layout`, `Formulas`, `Data`, `Review`, `View`, `Automate`, `Help`).
- **Grid interactions:** direct typing, `F2` inline editor, formula bar, Name Box, Undo/Redo, Copy/Cut/Paste with relative formula ref shifting (`$A$1` preserved), Paste Special, AutoFit column width, AutoFilter popover, Freeze Panes, Sort A→Z/Z→A, Remove Duplicates, Text to Columns, Goal Seek, Subtotal, Checkboxes, Sparklines, Hyperlinks, Symbols, freehand SVG Ink.
- **Visual analytics:** proportional **Data Bars**, 3-tier **Icon Sets**, floating draggable **Bar / Line / Pie charts**, **PivotTable Fields** pane building live `Pivot Summary` sheets.
- **AI & auditing:** **Agent PR-Diff Review** drawer (`Accept` / `Reject` per cell or batch), **X-Ray Formula Debugger** (step-by-step trace, precedents/dependents highlighting, **Recalc Heatmap**), and **Workbook Risk Audit** badge.
- **Command integrity:** `109 / 109` UI controls wired via Tauri IPC — see [docs/ui_command_matrix.md](docs/ui_command_matrix.md). Unknown commands fail strictly with an error (zero `queued:*` fallbacks).
- **File I/O:** `.xlsx` round-trip preserves formulas, values, cell-level `numFmt`, font (`name`/`size`/`bold`/`italic`/`color`), fill color, alignment (`horizontal`/`vertical`/`wrapText`), comments, conditional formatting rules, AutoFilter, freeze panes, column widths, and charts (verified in live `EXCEL.EXE` v16.0 with `CorruptLoad=0`). Native `.cgrid`, `.csv`, and `.tsv` import/export.

---

## Screenshots

| Workbook (Light) | Workbook (Dark) |
|---|---|
| ![Workbook Light](docs/screenshots/workbook_light.png) | ![Workbook Dark](docs/screenshots/workbook_dark.png) |

| File Backstage | Options (12 Categories & 9 Locales) |
|---|---|
| ![File Backstage](docs/screenshots/file_backstage.png) | ![Backstage Options](docs/screenshots/backstage_options.png) |

| Insert Tab & Chart | Formulas & Insert Function (`fx`) |
|---|---|
| ![Insert Chart](docs/screenshots/ribbon_insert_chart.png) | ![Formulas fx](docs/screenshots/ribbon_formulas_fx.png) |

| Data & PivotTable Fields | Review & Comments |
|---|---|
| ![Data Pivot](docs/screenshots/ribbon_data_pivot.png) | ![Review Comments](docs/screenshots/ribbon_review_comments.png) |

| Format Cells Modal (6 Tabs) | Context Menu & Mini-Toolbar |
|---|---|
| ![Format Cells](docs/screenshots/format_cells_modal.png) | ![Context Menu](docs/screenshots/context_menu_mini_toolbar.png) |

| Agent PR-Diff Review Drawer | X-Ray Formula Debugger & Risk Audit |
|---|---|
| ![Agent PR Diff](docs/screenshots/agent_pr_diff.png) | ![X-Ray Risk Audit](docs/screenshots/xray_risk_audit.png) |

---

## Build & Test

```powershell
# Run workspace test suite (locked)
cargo test --workspace --locked

# Run ClearGrid Studio backend unit & command-wiring tests
cargo test -p cleargrid-studio

# Build ClearGrid Studio (Tauri v2, offline release)
cargo build --release -p cleargrid-studio --offline

# Build ClearGrid Desktop (egui fallback, offline release)
cargo build --release -p cleargrid-desktop --offline
```

---

## Measured Performance & Memory (Windows 11)

| Metric | `cleargrid-studio` (Tauri v2 + WebView2) | `cleargrid-desktop` (`egui` / `glow`) |
|---|---|---|
| Release binary size | `6.83 MB` (`ClearGrid-Studio.exe`) | `6.45 MB` (`ClearGrid-W2.exe`) |
| Host process RAM | `~27 MB` WS / `~6 MB` Private | `87.30 MB` WS / `87.91 MB` Private |
| **Total RAM incl. WebView2 (7 procs)** | **`432.31 MB` WS / `279.47 MB` Private** | **`87.30 MB` WS / `87.91 MB` Private** |
| Grid rendering | Virtualized row window (+5 overscan) | Native immediate-mode (`99.8 FPS`) |
| Black-box `EXCEL.EXE` COM parity | `29/29 MATCH` (`scripts/parity_harness/run_parity.py`) | Core engine shared |

## Clean-Room Boundary

- 100% original branding, vector icons (`docs/assets/` and `crates/cleargrid-studio/ui/icons.js`), and clean-room implementation.
- Zero copied proprietary source code, trademarks, or third-party office suite screenshots/assets.
- See [.agents/rules/clean-room-boundary.md](.agents/rules/clean-room-boundary.md).

## Honest Limitations

- **`cleargrid-studio` grid virtualization:** current HTML `<table>` renders 32×16 cells quickly; loading 50,000 unvirtualized `<td>` nodes (1000×50) drops scroll to `25.1 FPS` (`39.78 ms/frame`). Virtual scrolling or canvas grid rendering is required for large sheets in WebView2.
- **Total WebView2 footprint:** `ClearGrid-Studio.exe` host is lightweight, but the full 7-process WebView2 tree uses **`432.31 MB` WS / `279.47 MB` Private**. Use `cleargrid-desktop` (`egui`) when low RAM (`87 MB`) and native immediate-mode rendering matter most.
- **Border/font XML styles:** `xlsx-io::SheetModel` round-trips `numFmt`, font (`name`/`size`/`bold`/`italic`/`underline`/`strikethrough`/`color`), fill color, borders (`all`/`top`/`bottom`/`top_bottom`), and alignment (`horizontal`/`vertical`/`wrapText`), plus comments, conditional formatting, AutoFilter, freeze panes, col widths, and charts.
- `WEBSERVICE` / `IMPORT*` remain intentionally sandboxed offline.
