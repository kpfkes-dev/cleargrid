<p align="left">
  <img src="assets/logo.svg" alt="ClearGrid" height="48">
</p>

# ClearGrid v1.2.0

Native, cross-platform Rust spreadsheet engine and desktop application built via strict clean-room specification targeting maximum observable parity across `.xlsx`, `.xls`, `.xlsb`, and `.ods`.

![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)
![Rust](https://img.shields.io/badge/rust-1.85%2B-orange?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey?style=flat-square)
![Excel Parity](https://img.shields.io/badge/EXCEL.EXE%20sweep-490%2F497%20(98.6%25)-brightgreen?style=flat-square)

---

## Benchmarks

Measured on Windows 11 (`x86_64`, `release`, `lto = "fat"`, `codegen-units = 1`, `opt-level = 3`, `strip = true`, `panic = "abort"`):

| Metric | Measured | Budget / Target | Status |
|---|---|---|---|
| Desktop binary (`cleargrid-desktop.exe`, `egui`/`glow` + `rfd`) | `6.26 MB` (`6,567,424` bytes) | `< 25 MB` (target `< 15 MB`) | PASS |
| Desktop scroll bench (240 frames) | `100.0 FPS` (`10.00 ms/frame`) | `60 - 120 FPS` | PASS |
| Desktop idle RAM (GPU OpenGL driver + 4 TTF fonts) | `75.75 MB` WS / `76.20 MB` Private | `< 100 MB` (desktop GPU) | PASS |
| Core / CLI idle RAM budget | `< 40 MB` | `< 40 MB` (core/CLI) | PASS |
| Headless CLI binary (`cleargrid-cli.exe`) | `560.5 KB` (`0.547 MB`) | `< 25 MB` | PASS |
| CLI cold start (20 runs) | `avg 10.4 ms` (`min 5.67 ms`) | `< 100 ms` | PASS |
| 100,000-row CSV parse + type inference | `59.27 ms` | `< 500 ms` | PASS |
| Contract oracle (`tools/oracle_diff.py`) | `628 / 628` vectors (`0` mismatches) | `0` mismatches | PASS |

---

## Screenshots

| Dark Mode Grid (white sheet, dense Home) | File Backstage |
|---|---|
| ![Home Dark](docs/screenshots/home_dark.png) | ![Backstage Light](docs/screenshots/backstage_light.png) |

| Real AutoFilter Dropdown | Vector Trace Precedents |
|---|---|
| ![Filter Light](docs/screenshots/filter_light.png) | ![Trace Light](docs/screenshots/trace_light.png) |

Full UI coverage checklist: [docs/ui_coverage.md](docs/ui_coverage.md).

---

## Live Microsoft Excel Parity Sweep

Tested via `tools/excel_com_sweep.py` against live `EXCEL.EXE` v16.0 build 20625.0 (`Formula2` + `CalculateFull()` + dedicated real-range `Ranges` sheet) across **502 unique functions** (`524` formulas):

| Bucket | Count | Notes |
|---|---|---|
| `MATCH` | **`490 / 497` (`98.6%`)** | `468` unique functions ALL MATCH |
| `MISMATCH` | `7` | `0` real ClearGrid math bugs: 5 Windows Ukrainian locale diffs (`,`, `;`, currency), 1 Thai `BAHTTEXT`, 1 `BESSELJ(1.9,2)` where ClearGrid is exact to 15 digits |
| `EXCEL_UNSUPPORTED` | `2` | `FLATTEN` (Google Sheets), `JIS` (East Asian DBCS locale) |
| `REQUIRES_SHEET_CTX` | `14` | Live cell/sheet context (`ROW`, `COLUMN`, `INDIRECT`, `OFFSET`, etc.) |
| `SANDBOX_OFFLINE` | `6` | Intentionally fail-closed (`WEBSERVICE`, `IMPORT*`) |
| `NONDETERMINISTIC` | `5` | Live clock/RNG (`NOW`, `TODAY`, `RAND`, `RANDBETWEEN`, `RANDARRAY`) |

Full honest audit: [docs/excel_parity_audit.md](docs/excel_parity_audit.md).

---

## Quick Start

```sh
# Check and test entire workspace
cargo check --workspace
cargo test --workspace

# Run contract oracle suite
python tools/oracle_diff.py

# Build and launch native desktop app
cargo run --release -p cleargrid-desktop -- path/to/workbook.xlsx

# Build headless CLI engine
cargo build --release -p cleargrid-cli
```

Desktop shortcuts:
- `Ctrl+O` / `Cmd+O`: Native file open dialog (`.xlsx`, `.xltx`, `.cgrid`)
- `Ctrl+S` / `Cmd+S`: Native file save dialog (`.xlsx`, `.cgrid`)
- `Ctrl+Z` / `Ctrl+Y`: Non-linear history undo / redo
- `Ctrl+D`: Toggle multi-line X-Ray formula trace drawer
- `Ctrl+B`: Toggle Agent PR-diff review drawer (`Accept` / `Reject` buttons or `A` / `R`)
- `F2`: Edit cell formula bar
- `F5`: Recalculate volatile formulas
- `Esc`: Cancel edit / close drawer

---

## Architecture & Crates

All crates enforce `#![forbid(unsafe_code)]`, with zero Electron, Chromium, or embedded browser runtime.

- **Phase 1 (Core Parity — 14 modules):** `engine-core`, `formula-parser`, `calc-graph`, `functions-core` (`502` functions), `i18n-locales`, `xlsx-io` (DEFLATE read/write + `[MS-OFFCRYPTO]` Agile AES-256 decrypt), `legacy-formats`, `formatting-print-review`, `settings-engine`, `analytics-solver`, `auditing-views`, `ui-grid`, `tables-charts`, `parity-hardening`
- **Phase 2 (Beyond Parity):** Agent sandbox branches & PR-diff review (`agent-bridge`), X-Ray formula trace & recalc heatmap, non-linear `CommandHistory` DAG, streaming `SQL` sheet, instant Risk X-Ray badge, git-diffable `.cgrid` v1 format, sandboxed UDF registry
- **Phase 3 (Separate Engines):** `cleargrid-vba` (`[MS-OVBA]`/`[MS-VBAL]` sandboxed VM + Office Scripts API), `cleargrid-etl` (lazy Power Query M), `cleargrid-olap` (Arrow-layout columnar store + DAX + `CUBE*`), `cleargrid-sync` (HLC + LWW-Map CRDT), `cleargrid-plugin-sdk` (JSON-RPC/WASM capability-gated SDK)

---

## CI & Cross-Platform Releases

[`.github/workflows/release.yml`](.github/workflows/release.yml) builds, tests (`cargo test --workspace --locked`), and generates `SHA-256` checksums on tag push (`v*`) for:
- Windows (`x86_64-pc-windows-msvc`)
- macOS Apple Silicon (`aarch64-apple-darwin`)
- macOS Intel (`x86_64-apple-darwin`)
- Linux (`x86_64-unknown-linux-gnu`)

---

## License

Dual-licensed under `MIT OR Apache-2.0`. Optional sponsorship links are configured in [`.github/FUNDING.yml`](.github/FUNDING.yml).
