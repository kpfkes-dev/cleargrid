<p align="left">
  <img src="assets/logo.svg" alt="ClearGrid" height="48">
</p>

Native, cross-platform Rust spreadsheet engine and desktop application built via strict clean-room specification targeting maximum observable parity across `.xlsx`, `.xls`, `.xlsb`, and `.ods`.

English | Русский (pending) | Українська (pending)

![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)
![Rust](https://img.shields.io/badge/rust-1.85%2B-orange?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey?style=flat-square)
![Parity](https://img.shields.io/badge/phase%201%20parity-13%2F14%20modules-informational?style=flat-square)

---

## Benchmarks

Real benchmark charts will be generated and embedded here once Phase 1 `parity-hardening` runs:

- Cold start target: `< 100 ms` (Pending Phase 1 benchmark)
- Idle RAM target: `< 40 MB` (Pending Phase 1 benchmark)
- Stripped binary size target: `< 25 MB` (target `< 15 MB`) (Pending Phase 1 benchmark)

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
| 14 | `parity-hardening` | Pending |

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
