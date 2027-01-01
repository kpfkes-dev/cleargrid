# Contributing to ClearGrid

Thank you for helping build ClearGrid, a clean-room, memory-safe (`#![forbid(unsafe_code)]`) spreadsheet engine and desktop studio written in Rust.

## Non-Goals (Scope Boundary)

ClearGrid is **not** trying to replace Microsoft Excel 1-for-1. Pull requests aimed at the following are out of scope and will be closed:

- **VBA / macro execution** (security risk, massive legacy surface; read-only inspection only if ever needed)
- **Cloud real-time multi-user collaboration** (ClearGrid is offline-first and git-native)
- **Pixel-perfect PDF / print layout & Office pagination parity**
- **New features in `cleargrid-desktop` (`egui`)** (frozen/archived reference client)

ClearGrid focuses on four workflows: **`.cgrid` PR-diff in CI**, **Risk X-Ray auditing**, **SQL / Apache Arrow Parquet queries**, and **low-token MCP (`stdio`) editing for AI agents**.

## Ground Rules

- **Clean-room only:** Do not copy proprietary code, icons, themes, screenshots, or UI strings from Microsoft Excel or other closed-source spreadsheet suites. Base behavior on public specifications (ECMA-376, `[MS-XLSX]`, ISO/IEC 26300, IEEE-754, CLDR) or black-box observations.
- **No `unsafe`:** The workspace enforces `#![forbid(unsafe_code)]`.
- **Single UI target (`cleargrid-studio`):** `cleargrid-desktop` (`egui`) is **frozen/archived**. Do not add new features or UI parity work to `cleargrid-desktop`; keep fixes focused on core crates, `cleargrid-cli`, and `cleargrid-studio`.
- **Small, focused PRs:** One bug fix, feature, or locale update per pull request.
- **No third-party binaries in git:** Keep downloaded `.xlsx` corpora and scratch files under `tmp/` (gitignored).

## Local Setup & Verification

```powershell
# Run the full workspace test suite (locked, offline)
cargo test --workspace --locked --offline

# Test optional Apache Arrow Parquet support
cargo test -p legacy-formats -p cleargrid-cli --features parquet --locked --offline

# Verify Studio i18n key parity (9 locales, 718 keys)
node scripts/check_i18n_parity.mjs

# Build ClearGrid Studio (Tauri v2 + WebView2, offline)
cargo build --release -p cleargrid-studio --offline

# Legacy egui desktop client (frozen/archived — compile checks only, no new features)
cargo build --release -p cleargrid-desktop --offline
```

## How You Can Help

1. **Bug reports:** Open a Bug Report issue with exact steps, expected vs. actual behavior, and your OS/version. Include screenshots for visual/grid issues.
2. **Translations (Good First Issue `#9`):** All 9 locales (`en`, `ru`, `uk`, `de`, `fr`, `es`, `ar` RTL, `ja`, `zh`) are at full `730/730` key parity verified by `node scripts/check_i18n_parity.mjs`. Native speaker polish and proofreading PRs are welcome in `crates/cleargrid-studio/ui/i18n.js` and `locales/*.json`.
3. **Edge-case parity (Good First Issue `#2`):** If you find a formula, border, chart, or `.xlsx` round-trip mismatch against ECMA-376 (see [`docs/real_xlsx_corpus_100_report.md`](docs/real_xlsx_corpus_100_report.md) for the remaining diffs in `041`, `044`, `038`, and `051`), add a regression test in `crates/xlsx-io/tests/`, `crates/functions-core/tests/`, or `crates/cleargrid-studio/src/main.rs`.
4. **Formatting & UI polish (Good First Issue `#13`):** Studio number rounding parity (Excel half-away-from-zero), `<canvas>` grid rendering (`crates/cleargrid-studio/ui/modules/canvas_*.js`), keyboard navigation edge cases, and accessibility improvements.
5. **Linux packaging (Good First Issue `#8`):** AppStream metadata (`.appdata.xml`) for `.github/workflows/linux-appimage.yml`.
