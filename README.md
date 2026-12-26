<p align="center">
  <img src="docs/assets/logo.svg" alt="ClearGrid — Desktop Spreadsheet Engine & Studio" width="420">
</p>

<p align="center">
  <strong>Early Alpha / MVP</strong> — Native, clean-room spreadsheet engine and dual-frontend desktop suite built in Rust (<code>#![forbid(unsafe_code)]</code>).
</p>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green.svg" alt="License"></a>
  <img src="https://img.shields.io/badge/unsafe-forbid-blue.svg" alt="Forbid Unsafe">
  <img src="https://img.shields.io/badge/status-Early%20Alpha%20%2F%20MVP-orange.svg" alt="Status">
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

- **Zero `unsafe` code:** workspace-wide `#![forbid(unsafe_code)]`.
- **Dual UI:** `cleargrid-studio` (Tauri v2 offline desktop UI) + `cleargrid-desktop` (pure `egui`/`eframe` native fallback).
- **Offline bundle:** all CSS, inline SVG icons, and app assets are compiled directly into `cleargrid-studio` with zero external CDN requests.

---

## What Works Today (MVP)

- **Formula engine (`functions-core` + `calc-graph`):** 505 built-in worksheet functions, dynamic arrays & spill, `LET`/`LAMBDA`, `GROUPBY`/`PIVOTBY`, 9 exact Excel error codes, 1900/1904 date systems.
- **Ribbon & Backstage:** `File` Backstage (`Home`, `Info`, `New`, `Open`, `Save As`, `Export .xlsx/.cgrid/.csv/.tsv`, `Print`, `Options` with 12 distinct settings panels & 9 locales including Arabic `RTL`), plus all 10 tabs (`Home`, `Insert`, `Draw`, `Page Layout`, `Formulas`, `Data`, `Review`, `View`, `Automate`, `Help`).
- **Grid & Editing:** `1000+ × 50+` virtualized row windowing with horizontal scrollbar (fixed column widths), direct typing, `F2` inline editor, `F4` ref-mode cycling (`A1 → $A$1 → A$1 → $A1`), formula autocomplete + argument tooltip, paired color reference highlights, Undo/Redo (multi-cell Delete = 1 step), Copy/Cut/Paste with relative reference shifting, marching ants, drag-to-resize columns (10px hit target) + double-click AutoFit, fill-handle series drag, AutoFilter, `SUBTOTAL(9/109)` respecting hidden/filtered rows, Freeze Panes, Sort, Remove Duplicates, Goal Seek.
- **4-Edge Borders:** Visual dropdown popover with 10 modes (`All`, `Outside`, `Thick Box`, `Inside`, `Top`, `Bottom`, `Left`, `Right`, `Top + Dbl Bot`, `None`) rendered with `border-collapse: separate` and full ECMA-376 `.xlsx` round-trip.
- **Interactive Charts:** Floating draggable & corner-resizable SVG charts with live type switcher (**8 types:** `Column`, `Stacked`, `Bar (H)`, `Line`, `Area`, `Pie`, `Doughnut`, `Scatter`) and double-click inline title editing.
- **Visual analytics & auditing:** Data Bars, Icon Sets, live PivotTable Fields pane, **Agent PR-Diff Review** drawer, **X-Ray Formula Debugger** (step-by-step trace, Trace Precedents/Dependents SVG arrows, Recalc Heatmap), and Workbook Risk Audit badge.
- **File I/O:** `.xlsx` round-trip preserves formulas, values, `numFmt`, font (`name`/`size`/`bold`/`italic`/`underline`/`strikethrough`/`color`), fill color, 4-edge borders, alignment, comments, conditional formatting, AutoFilter, freeze panes, column widths, and charts. Native `.cgrid`, `.csv`, and `.tsv` import/export.

---

## Screenshots (Live `PrintWindow` Captures)

| Workbook (Light) | Workbook (Dark) |
|---|---|
| ![Workbook Light](docs/screenshots/workbook_light.png) | ![Workbook Dark](docs/screenshots/workbook_dark.png) |

| 4-Edge Outside Borders (`B11:D14`) | Trace Precedents SVG Arrows |
|---|---|
| ![Outside Borders](docs/screenshots/outside_border.png) | ![Trace Precedents](docs/screenshots/s2_trace_precedents.png) |

| Backstage Options (12 Panels) | Russian UI (`ru`) |
|---|---|
| ![Backstage Options](docs/screenshots/backstage_options.png) | ![Russian UI](docs/screenshots/workbook_ru.png) |

| Arabic RTL (`ar`) | Insert Chart |
|---|---|
| ![Arabic RTL](docs/screenshots/options_ar_rtl.png) | ![Insert Chart](docs/screenshots/s2_barchart_no_filter.png) |

---

## Build & Test

```powershell
# Run full workspace test suite (locked)
cargo test --workspace --locked

# Build ClearGrid Studio (Tauri v2, offline release)
cargo build --release -p cleargrid-studio --offline

# Build ClearGrid Desktop (egui fallback, offline release)
cargo build --release -p cleargrid-desktop --offline
```

---

## Measured Performance & Memory (Windows 11)

| Metric | `cleargrid-studio` (Tauri v2 + WebView2) | `cleargrid-desktop` (`egui` / `glow`) |
|---|---|---|
| Release binary size | `6.84 MB` (`ClearGrid-Studio.exe`) | `6.45 MB` (`ClearGrid-W2.exe`) |
| Host process RAM | `27.36 MB` WS | `87.30 MB` WS / `87.91 MB` Private |
| **Total RAM incl. WebView2 (7 procs)** | **`392.48 MB` WS / `255.79 MB` Private** | **`87.30 MB` WS / `87.91 MB` Private** |
| Scroll FPS (`1000×50`, jump-scroll) | `19.1 FPS` (`52.25 ms/frame`) | `99.8 FPS` (native immediate-mode) |
| Black-box `EXCEL.EXE` COM parity | `29/29 MATCH` (`scripts/parity_harness/run_parity.py`) | Core engine shared |

---

## Known Limitations (Early Alpha)

- **Large-sheet scroll speed in `cleargrid-studio`:** row virtualization caps rendered DOM rows (~50 rows), but aggressive jump-scrolling on `1000×50` still rebuilds all 50 columns as HTML `<td>` elements (`19.1 FPS`). Column virtualization or a `<canvas>` grid renderer is needed to reach 60+ FPS.
- **Total WebView2 footprint:** the host binary is `27.36 MB` WS, while the full 7-process WebView2 tree uses **`392.48 MB` WS / `255.79 MB` Private**. Use `cleargrid-desktop` (`egui`) when minimal RAM (`87 MB`) is preferred.
- **Partial localizations (6 locales):** `en`, `ru`, and `uk` are complete; `de`, `fr`, `es`, `ar`, `ja`, and `zh` still contain English fallback strings in nested modals/KPIs.
- **Ribbon depth:** `Draw`, `Page Layout`, and `Automate` tabs contain MVP subsets compared to mature desktop suites.
- **Offline sandbox:** `WEBSERVICE` / `IMPORT*` remain intentionally disabled offline.

## Good First Issues

Want to help? Great places to start:
- **Translations:** Finish missing strings for `de`, `fr`, `es`, `ar` (RTL), `ja`, and `zh` in `crates/cleargrid-studio/ui/i18n.js` and `locales/*.json` (use the Translation issue template).
- **Edge-case tests:** Add regression tests for ECMA-376 formulas, borders, or `.xlsx` round-trip quirks.
- **Grid performance:** Add horizontal column virtualization to `buildGridRowsHtml()` in `crates/cleargrid-studio/ui/app.js`.

## Clean-Room Boundary

- 100% original branding, vector icons (`docs/assets/`, `crates/cleargrid-studio/ui/icons.js`), and clean-room implementation.
- Zero copied proprietary source code, trademarks, or third-party office suite screenshots/assets.
- See [.agents/rules/clean-room-boundary.md](.agents/rules/clean-room-boundary.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Dual-licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
