<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/logo.svg">
    <img src="docs/assets/logo.svg" alt="ClearGrid logo" width="380">
  </picture>
</p>

<p align="center">
  Offline-first pure-Rust spreadsheet for formula auditing, CI PR diffs, SQL/Parquet queries, and low-token MCP editing (<code>#![forbid(unsafe_code)]</code>).
</p>

<p align="center">
  <a href="https://github.com/kpfkes-dev/cleargrid/actions/workflows/ci.yml"><img src="https://github.com/kpfkes-dev/cleargrid/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/kpfkes-dev/cleargrid/actions/workflows/release.yml"><img src="https://img.shields.io/badge/release-v0.4.2--alpha-orange.svg" alt="v0.4.2-alpha"></a>
  <img src="https://img.shields.io/badge/rust-1.85%2B-informational.svg" alt="Rust 1.85+">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green.svg" alt="License MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/unsafe-forbid-blue.svg" alt="Forbid Unsafe">
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#highlights">Why ClearGrid</a> ·
  <a href="#verified-status">Status</a> ·
  <a href="#mcp">MCP</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="https://github.com/kpfkes-dev/cleargrid/issues">Issues</a>
</p>



https://github.com/user-attachments/assets/d18cdc1f-a962-4de6-acd4-5fb2fe4303d5


---

<a id="highlights"></a>
## Why ClearGrid

ClearGrid is not trying to out-Excel Microsoft Office on every legacy corner case. It focuses on four workflows where Excel and browser spreadsheets fall short:

1. **Risk X-Ray (v2):** On open or in CI, scans workbooks for circular references, volatile functions, hardcoded constants in formulas, external links, hidden sheets, and error cells. Supports deterministic JSON baselines to acknowledge known risks and fail only on new ones. Paired with the X-Ray step debugger and live Precedents/Dependents SVG arrows.
2. **Git-friendly `.cgrid` + `cleargrid-cli` PR-diff:** Exports workbooks to a canonical, sorted, LF-only text format so spreadsheet changes read like normal code diffs. Run `cleargrid-cli diff --format markdown` in GitHub Actions to post cell and formula diffs straight to `$GITHUB_STEP_SUMMARY` (see [`docs/examples/cleargrid-pr-diff.yml`](docs/examples/cleargrid-pr-diff.yml)). Inside Studio, an Agent PR-Diff drawer lets you `Accept` or `Reject` sandbox edits as one undo frame.
3. **SQL + Apache Arrow Parquet:** Run multi-sheet `INNER`/`LEFT JOIN` SQL directly over workbook sheets, CSV/TSV files, or optional Parquet files (`--features parquet`, codecs `UNCOMPRESSED`, `SNAPPY`, `ZSTD`, `GZIP`). Queries persist cleanly in `.cgrid` and run from both Studio's SQL drawer and `cleargrid-cli sql`.
4. **Low-token MCP (`stdio`):** Built-in `cleargrid-cli mcp` server exposes schema-first outlines, R1C1-compressed TSV ranges, and dry-run delta patches so AI agents stop dumping entire JSON sheets into context. Defaults to `read_only` mode.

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

### PR Diff in CI (GitHub Action)

Drop in the composite action [`action.yml`](action.yml) (ready-to-copy workflow: [`docs/examples/cleargrid-pr-diff.yml`](docs/examples/cleargrid-pr-diff.yml)):

```yaml
- uses: kpfkes-dev/cleargrid@main # switch to next release tag after v0.4.2-alpha
  with:
    before: /tmp/model.prev.xlsx
    after: model.xlsx
    format: markdown
    baseline: ci/risk-baseline.json
    fail-on-new-risk: "true"
```

Or run the CLI directly:

```bash
cleargrid-cli diff model.prev.xlsx model.xlsx \
  --format markdown \
  --baseline ci/risk-baseline.json \
  --fail-on-new-risk >> "$GITHUB_STEP_SUMMARY"
```

Exit codes: `0` clean, `1` error, `2` new unacked Risk X-Ray finding, `3` unacked error cell/formula. Zero-server **in-browser WASM demo**: [`docs/wasm-demo/index.html`](docs/wasm-demo/index.html) (`1.64 MiB` raw / `610 KiB` gzip, built from [`crates/cleargrid-wasm`](crates/cleargrid-wasm/)).

### Non-Goals

ClearGrid does **not** try to replace Microsoft Excel 1-for-1:

- No VBA / macro execution
- No cloud real-time collaboration (offline-first, git-native)
- No pixel-perfect PDF / print layout or Office pagination parity
- No new feature work in `cleargrid-desktop` (frozen/archived `egui` reference client)

ClearGrid focuses exclusively on **`.cgrid` PR-diff**, **Risk X-Ray**, **SQL / Apache Arrow Parquet**, and **low-token MCP for AI agents**.

---

<a id="download"></a>
## Download

**Current pre-release:** [`v0.4.2-alpha`](https://github.com/kpfkes-dev/cleargrid/releases/tag/v0.4.2-alpha) (alpha builds are published as pre-releases and may not appear as "Latest" in the GitHub sidebar).

- **Windows:** `cleargrid-studio.exe` built by [`.github/workflows/release.yml`](.github/workflows/release.yml)
- **Linux:** `ClearGrid.Studio_0.4.2-alpha_amd64.AppImage` (+ `.zsync` and `.sha256`) built by [`.github/workflows/linux-appimage.yml`](.github/workflows/linux-appimage.yml)
- **macOS:** `aarch64` and `x86_64` binaries built by [`.github/workflows/release.yml`](.github/workflows/release.yml)
- **Headless CLI:** `cleargrid-cli` (`2.97 MiB` on `v0.4.0-alpha` release / `6.57 MiB` with `--features parquet`) built alongside Studio and the **frozen/archived** `egui` client `cleargrid-desktop`

---

<a id="verified-status"></a>
## Verified Status

All metrics below come from checked-in reports, benchmarks, or reproducible commands on current `main` (post-`v0.4.0-alpha`, PRs #38-#42):

| Metric | Result | Source / Command |
|---|---|---|
| Active workspace crates | `17` (`14` core, `3` binaries) | `Cargo.toml` |
| Rust tests | `310 passed, 0 failed, 1 ignored` (extra Parquet tests behind `--features parquet`) | `cargo test --workspace --locked --offline` |
| Memory safety | `#![forbid(unsafe_code)]` across workspace | `Cargo.toml` |
| Built-in function catalog | `505` catalog entries (incl. `9` stubs & `6` offline `#CALC!` imports; `81` have full docs) | `crates/cleargrid-studio/src/fn_docs.rs` |
| Studio i18n key parity | `9/9` locales, `730/730` keys (`missing=0, extra=0`) | `node scripts/check_i18n_parity.mjs` |
| Real-world `.xlsx` corpus (`100` external books) | `100/100` open, `0` panics, `0` parse errors, `99/100` live `EXCEL.EXE` round-trip (`CorruptLoad=0`, P5; Office 16 opens `97/100` originals), Wave 4 vs orig XML cache: `3,524 / 3,979` (`88.56%`, `041`: `1,074/1,295`), P5 live `EXCEL.EXE`: `3,351 / 3,975` (`84.30%`, `624` real formula diffs) excl. vol/loc / `3,351 / 3,977` (`84.26%`) strict | [docs/real_xlsx_corpus_100_report.md](docs/real_xlsx_corpus_100_report.md) |
| WASM PR-Diff & Risk X-Ray module | `1.64 MiB` raw / `610 KiB` gzip (`crates/cleargrid-wasm`, zero external JS deps) | `cargo build --manifest-path crates/cleargrid-wasm/Cargo.toml --target wasm32-unknown-unknown --release` |
| Real corpus wall time (baseline PR #33) | `11.19s` ClearGrid harness vs `26.39s` live `EXCEL.EXE` COM | [docs/real_xlsx_corpus_100_report.md](docs/real_xlsx_corpus_100_report.md) |
| Synthetic `.xlsx` stress corpus (`100` books) | `100/100` open/save/Excel reopen, `98/100` formula parity, `68/90` strict display match, DEFLATE `-76.9%` (`4.34x`: `85,760,036` -> `19,781,664` bytes) | [docs/xlsx_corpus_100_report.md](docs/xlsx_corpus_100_report.md) |
| Studio `<canvas>` HiDPI renderer | `1.94 ms` avg @ `dpr 2.0` (`30,000` cells, p50 `2.10 ms`, p95 `3.40 ms`, `515.5 FPS`) | WebView2 CDP benchmark (PR #28) |
| `cleargrid-cli.exe` release size | `2.97 MiB` on `v0.4.0-alpha` release / `6.57 MiB` with `--features parquet` (`UNCOMPRESSED`, `SNAPPY`, `ZSTD`, `GZIP`) | PR #32 / `v0.4.0-alpha` |

The single ignored Rust test (`tests::roundtrip_xlsx_for_excel_com_check`) is invoked directly by `scripts/parity_harness/run_parity.py` with `CLEARGRID_RT_IN`/`OUT`.

---

<a id="mcp"></a>
## Low-Token MCP Server (`cleargrid-cli mcp`)

Reproducible benchmark on a 200-row P&L workbook (2 sheets, `1,821` cells, `805` formulas) via `cargo run -p agent-bridge --example token_benchmark --locked --offline`:

| Payload | Bytes | Est. Tokens (`bytes/4`) | vs Naive Full Dump |
|---|---:|---:|---:|
| Naive full JSON dump (all sheets) | `62,099` | `15,525` | baseline |
| `get_outline` | `656` | `164` | `-98.9%` (`94.7x`) |
| `read_range_compact` (TSV + R1C1) | `9,657` | `2,415` | `-84.4%` (`6.4x`) |
| `read_range_compact` `E2:F201` (R1C1) | `137` | `35` | `-99.8%` (`453.3x`) |
| `patch_cells` `dry_run` (2 edits) | `896` | `224` | `-98.6%` (`69.3x`) |

Connect any `stdio` MCP client (read-only by default; pass `--read-write` only when you want atomic undoable commits):

```json
{
  "mcpServers": {
    "cleargrid": {
      "command": "cleargrid-cli",
      "args": ["mcp", "path/to/model.xlsx"]
    }
  }
}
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

    Studio["cleargrid-studio (Primary UI: Tauri v2 + HiDPI canvas)"]
    Desktop["cleargrid-desktop (Frozen/Archived: egui / glow)"]
    CLI["cleargrid-cli (Headless diff, xray, sql, mcp)"]

    Core --> Studio
    Core --> Desktop
    Core --> CLI
```

---

<details>
<summary><strong>What Works Today</strong></summary>

- **Calculation engine:** 505 catalog functions, dynamic arrays and spill (`#SPILL!` when blocked), `LET`/`LAMBDA`, `GROUPBY`/`PIVOTBY`, structured table references (`Table[Column]`), 9 exact Excel error codes, and 1900/1904 date systems.
- **Auditing and safe editing:** Risk X-Ray v2 with deterministic baseline ack, X-Ray step debugger, Precedents/Dependents SVG arrows clipped cleanly to freeze-pane quadrants, recalc heatmap, non-linear command history, `.cgrid` export/import/diff, and Agent PR-Diff drawer (`Accept` / `Reject` as one undo frame).
- **SQL & Parquet:** Multi-sheet `INNER`/`LEFT [OUTER] JOIN ... ON` SQL engine in `legacy-formats`, `.cgrid` saved query persistence, Studio SQL runner drawer, `cleargrid-cli sql`, and optional Apache Arrow Parquet reader (`--features parquet`, `UNCOMPRESSED`/`SNAPPY`/`ZSTD`/`GZIP`).
- **Studio UI (`cleargrid-studio`, primary):** Offline Tauri v2 desktop app (zero external CDN requests), HiDPI `<canvas>` grid renderer (`canvas_geometry.js`, `canvas_paint.js`, `canvas_grid.js`), Backstage (`Home`, `Info`, `New`, `Open`, `Save As`, `Export`, `Print`, `Options` with 12 panels), 10 ribbon tabs, `F2`/`F4` editing, autocomplete, OS clipboard TSV sync, AutoFilter, freeze panes, undo/redo, fill-handle series drag, Goal Seek, PivotTable Fields pane, and 8 draggable/resizable SVG chart types.
- **File I/O:** DEFLATE `.xlsx` write (`-76.9%` vs STORE), stale `xl/calcChain.xml` stripping, `<dxfs>`/`<tableStyles>`/`<cellStyles>` preservation in `xl/styles.xml`, UTF-8 BOM & `x:` namespace normalization, backslash ZIP path normalization, `CHAR()`/`xml_escape` XML 1.0 safety, hardened `dataValidation` XML, hidden rows/cols/merges/`<autoFilter>` round-trip, and `.cgrid`/`.csv`/`.tsv` support.
- **Localization:** `en`, `ru`, `uk`, `de`, `fr`, `es`, `ar` (RTL chrome), `ja`, and `zh` at `730/730` key parity.
- **Packaging:** Linux AppImage ships with freedesktop `Categories=Office;Spreadsheet;`, `X-AppImage-*` metadata, `.upd_info`, and `.zsync`.

</details>

<a id="screenshots"></a>
<details>
<summary><strong>All Screenshots</strong></summary>

<p align="center">
  <img src="docs/screenshots/context_menu_mini_toolbar.png" alt="ClearGrid Studio context menu and mini-toolbar over FY2026 Revenue Model" width="900">
</p>

| Light Theme | Dark Theme |
|---|---|
| ![Workbook Light](docs/screenshots/workbook_light.png) | ![Workbook Dark](docs/screenshots/workbook_dark.png) |

| 4-Edge Outside Borders | Trace Precedents SVG Arrows |
|---|---|
| ![Outside Borders](docs/screenshots/outside_border.png) | ![Trace Precedents](docs/screenshots/s2_trace_precedents.png) |

| Backstage Options (12 Panels) | SQL Query Drawer |
|---|---|
| ![Backstage Options](docs/screenshots/backstage_options.png) | ![SQL Query Drawer](docs/screenshots/sql_query_drawer.png) |

| Starter Templates | Bar Chart |
|---|---|
| ![Starter Templates](docs/screenshots/starter_templates.png) | ![Bar Chart](docs/screenshots/s2_barchart_no_filter.png) |

</details>

<details>
<summary><strong>Honest Alpha Limitations</strong></summary>

- **Real-world corpus status ([`docs/real_xlsx_corpus_100_report.md`](docs/real_xlsx_corpus_100_report.md)):** After closing Top-3 (`100/100` open, `0` panics, `99/100` live Excel round-trip), Priority 4 (PR #38, byte-for-byte `chartsheets` and `drawings` preservation on `036`/`074`/`075`/`076`/`095`), and Priority 5 (PR #39), results stand at **`93/100` clean all-pass**, **`31/35` formula files at 100%**, **`3,351/3,977` (`84.26%`) strict**, and **`3,351/3,975` (`84.30%`) excl. vol/loc** (`0` parse errors). Remaining diffs are mainly host RU-locale `TEXT()`/`NUMBER` formatting (`044`, `038`), legacy range-scalar broadcasting (`041`), and `1e-9`..`1e-12` precision at `ROUND(...,12)` (`051`).
- **Remaining synthetic corpus gaps:** 2 synthetic workbooks (`015`, `016`) still differ on `INDIRECT`/`OFFSET` range and blank-reference edge cases; strict display parity is `68/90`.
- **Two frontends (`cleargrid-desktop` frozen/archived):** `cleargrid-studio` (Tauri v2) is the **only actively developed UI**. `cleargrid-desktop` (`egui`/`glow`) is **frozen/archived** as a read-only reference client — do not open feature PRs against it. Both share the same core engine (`functions-core::fn_catalog` is the single source of truth).
- **Function catalog caveats:** `SHEET`, `SHEETS`, `AREAS`, `INFO`, `CELL`, `ASC`, `JIS`, `DBCS`, and `BAHTTEXT` are currently stub implementations; `WEBSERVICE` and `IMPORT*` return `#CALC!` offline by design. Only `81` of `505` entries have detailed parameter documentation.
- **Studio rounding:** Issue `#13` (half-away-from-zero rounding in `cleargrid-studio` formatting) is resolved in Wave 1 by delegating to `formatting-print-review::numfmt`.
- **Arabic RTL grid direction:** Chrome, ribbon, formula bar, sheet tabs, and status bar mirror RTL (`dir="rtl"`). The grid container stays LTR so column letters, sticky headers, charts, and trace arrows stay aligned.
- **OOXML scope:** Common structures round-trip cleanly, not every ECMA-376 extension (no PivotTable caches, slicers, SmartArt, or macro execution in Studio).
- **Offline sandbox:** `WEBSERVICE` / `IMPORT*` stay disabled offline by design.
- **Linux AppImage:** Experimental CI build; verified on Ubuntu 26.10 / GNOME 51.0 (Wayland) by [@xmha97](https://github.com/xmha97). AppStream metadata (`.appdata.xml`) is still open ([`#8`](https://github.com/kpfkes-dev/cleargrid/issues/8)).

</details>

<details>
<summary><strong>Build &amp; Test from Source</strong></summary>

```powershell
# Run workspace tests (locked, offline)
cargo test --workspace --locked --offline

# Test optional Apache Arrow Parquet support
cargo test -p legacy-formats -p cleargrid-cli --features parquet --locked --offline

# Verify Studio i18n key parity (9 locales, 718 keys)
node scripts/check_i18n_parity.mjs

# Run Excel COM parity harness (requires Excel on Windows)
python scripts/parity_harness/run_parity.py

# Build release binaries
cargo build --release -p cleargrid-cli -p cleargrid-desktop -p cleargrid-studio
```

Release artifacts are built by [`.github/workflows/release.yml`](.github/workflows/release.yml) and [`.github/workflows/linux-appimage.yml`](.github/workflows/linux-appimage.yml).

For historical reference, **pre-Wave 1 Windows 11 baseline measurements** recorded:
- `cleargrid-studio`: `27.64 MB` WS host process (`387.01 MB` WS / `248.57 MB` Private across 7 WebView2 processes); `34.8-40.5 FPS` jump-scroll on the old `1000x50` DOM grid (superseded by `<canvas>` Stage 2).
- `cleargrid-desktop`: `87.30 MB` WS / `87.91 MB` Private total RAM.

</details>

---

## Documentation Map

| File | Audience / Purpose |
|---|---|
| [README.md](README.md) | Overview, differentiators, downloads, MCP setup, and verified status |
| [ROADMAP.md](ROADMAP.md) | Active priorities, completed milestones, versioning policy, and unwired Phase 3 status |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Setup steps, clean-room PR rules, and ways to contribute |
| [AGENTS.md](AGENTS.md) | Repository invariants, commands, and clean-room rules for AI coding agents |
| [docs/real_xlsx_corpus_100_report.md](docs/real_xlsx_corpus_100_report.md) | Real-world 100 `.xlsx` crash test, ablation proof, and Top-3 fix results |
| [docs/xlsx_corpus_100_report.md](docs/xlsx_corpus_100_report.md) | Clean-room synthetic 100 `.xlsx` stress report |

## Clean-Room Boundary

Original branding, vector icons (`docs/assets/`, `crates/cleargrid-studio/ui/icons.js`), and clean-room implementation. No copied proprietary code, trademarks, or third-party office suite assets. See [.agents/rules/clean-room-boundary.md](.agents/rules/clean-room-boundary.md).

## License

Dual-licensed under [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
