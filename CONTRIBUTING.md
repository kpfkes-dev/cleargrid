# Contributing to ClearGrid

Thank you for helping build ClearGrid, a clean-room, memory-safe (`#![forbid(unsafe_code)]`) spreadsheet engine and desktop studio written in Rust.

## Ground Rules

- **Clean-room only:** Do not copy proprietary code, icons, themes, screenshots, or UI strings from Microsoft Excel or other closed-source spreadsheet suites. Base behavior on public specifications (ECMA-376, `[MS-XLSX]`, ISO/IEC 26300, IEEE-754, CLDR) or black-box observations.
- **No `unsafe`:** The workspace enforces `#![forbid(unsafe_code)]`.
- **Small, focused PRs:** One bug fix, feature, or locale update per pull request.

## Local Setup & Verification

```powershell
# Run the full workspace test suite
cargo test --workspace --locked

# Build ClearGrid Studio (Tauri v2 + WebView2, offline)
cargo build --release -p cleargrid-studio --offline

# Build the native egui fallback desktop client
cargo build --release -p cleargrid-desktop --offline
```

## How You Can Help

1. **Bug reports:** Open a Bug Report issue with exact steps, expected vs. actual behavior, and your OS/version. Include screenshots for visual/grid issues.
2. **Translations (Good First Issue):** All 9 locales (`en`, `ru`, `uk`, `de`, `fr`, `es`, `ar` RTL, `ja`, `zh`) are at full `591/591` key parity verified by `node scripts/check_i18n_parity.mjs`. Native speaker polish and proofreading PRs are welcome in `crates/cleargrid-studio/ui/i18n.js` and `locales/*.json`.
3. **Edge-case parity:** If you find a formula, border, chart, or `.xlsx` round-trip mismatch against ECMA-376, add a regression test in `tests/conformance/` or `crates/cleargrid-studio/src/main.rs`.
4. **Performance & UI polish:** Virtualized column windowing, keyboard navigation edge cases, and accessibility improvements.
