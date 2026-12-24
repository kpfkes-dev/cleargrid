<p align="left">
  <img src="assets/logo.svg" alt="ClearGrid" height="48">
</p>

Native, cross-platform Rust spreadsheet engine and desktop application built via strict clean-room specification targeting maximum observable parity across `.xlsx`, `.xls`, `.xlsb`, and `.ods`.

English | Русский (pending) | Українська (pending)

![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)
![Rust](https://img.shields.io/badge/rust-1.85%2B-orange?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey?style=flat-square)
![Parity](https://img.shields.io/badge/phase%201%20parity-14%2F14%20modules-brightgreen?style=flat-square)

---

## Benchmarks

Measured on Windows 11 (`x86_64`, `release`, `lto = "fat"`, `strip = true`, headless engine):

- **Stripped binary size (`cleargrid-cli.exe`):** `560.5 KB` (`0.547 MB`) — budget `< 25 MB` (target `< 15 MB`)
- **Cold start (20 runs via PowerShell):** `min 5.67 ms`, `avg 10.4 ms`, `max 91.8 ms` — budget `< 100 ms`
- **100,000-row CSV parse + type inference (500,000 fields):** `59.27 ms` — budget `< 500 ms`
- **1,000 viewport queries over 1,048,576 rows (500 sparse overrides):** `2.25 ms`
- **Oracle parity:** `583/583` vectors across 14 contract modules (`0` mismatches)
- **Native desktop (`cleargrid-desktop.exe`, `wgpu 24` + `winit 0.30` + `fontdue`):** `3.943 MB` stripped binary, `1361.8 FPS` scroll bench (`0.73 ms/frame`), idle RAM `166.52 MB` WorkingSet / `195.43 MB` Private (exceeds `< 40 MB` target — tracked as `desktop-idle-ram-under-40mb` gap)
- **Headless engine (`cleargrid-cli.exe`):** `560.5 KB` stripped binary, `10.4 ms` avg cold start, `59.27 ms` 100k CSV

---

<details>
<summary><strong>Architecture Overview</strong></summary>

- **Headless core first:** `engine-core`, `formula-parser`, `calc-graph`, `functions-core`, `i18n-locales`, `xlsx-io`, and `legacy-formats` have zero UI crate dependencies.
- **Event-sourced command log:** All edits, undo/redo, and AI agent mutations flow through typed reversible commands.
- **Memory safety:** `#![forbid(unsafe_code)]` enabled workspace-wide.
- **Native UI:** Zero Electron, Chromium, or embedded browser runtime.

</details>

<details>
<summary><strong>Phase 1 Parity Matrix (14 Modules)</strong></summary>

| # | Module | Status |
|---|---|---|
| 1 | `engine-core` | Complete (`51/51` oracle vectors, `0` mismatches) |
| 2 | `formula-parser` | Complete (`52/52` oracle vectors, `0` mismatches) |
| 3 | `calc-graph` | Complete (`41/41` oracle vectors, `0` mismatches) |
| 4 | `functions-core` | Core Complete (`69/69` oracle vectors, `0` mismatches; extended catalog tracked as gap) |
| 5 | `i18n-locales` | Complete (`46/46` oracle vectors, `0` mismatches) |
| 6 | `xlsx-io` | Complete (`42/42` oracle vectors, `0` mismatches; DEFLATE method 8 + `sharedStrings.xml` done; Agile Encryption/XML Maps tracked as gap) |
| 7 | `legacy-formats` | Complete (`45/45` oracle vectors, `0` mismatches) |
| 8 | `formatting-print-review` | Complete (`41/41` oracle vectors, `0` mismatches) |
| 9 | `settings-engine` | Complete (`40/40` oracle vectors, `0` mismatches) |
| 10 | `analytics-solver` | Complete (`41/41` oracle vectors, `0` mismatches) |
| 11 | `auditing-views` | Complete (`37/37` oracle vectors, `0` mismatches) |
| 12 | `ui-grid` | Headless Core Complete (`32/32` oracle vectors, `0` mismatches; GPU window tracked as gap) |
| 13 | `tables-charts` | Complete (`33/33` oracle vectors, `0` mismatches) |
| 14 | `parity-hardening` | Complete (`3/3` stress/fuzz tests, `570/570` oracle vectors, `0` mismatches, `0` stubs) |

</details>

<details>
<summary><strong>Build from Source (Windows / macOS / Linux)</strong></summary>

```sh
cargo check --workspace
cargo test --workspace
cargo build --release -p cleargrid-cli
```

</details>

<details>
<summary><strong>Security & Clean-Room Guarantee</strong></summary>

- Specifications are authored strictly from public standards: ECMA-376, `[MS-XLS]`, `[MS-XLSB]`, ISO/IEC 26300, IEEE-754, and Unicode CLDR.
- Strict two-room separation between `analyst`/`firewall` (`spec/`, `contracts/`) and `builder` (`crates/`).
- Untrusted input protection: zip-bomb caps, XXE/DTD disabled, ZIP path traversal sanitization, and opt-in network/file functions (`WEBSERVICE`, `IMPORTTEXT`, `IMPORTCSV`).

</details>

<details>
<summary><strong>Roadmap</strong></summary>

See [ROADMAP.md](ROADMAP.md) for the live Phase 1, Phase 2, and Phase 3 checklist.

</details>

---

## Support

ClearGrid is licensed under `MIT OR Apache-2.0`. Optional sponsorship links are configured in [.github/FUNDING.yml](.github/FUNDING.yml).
