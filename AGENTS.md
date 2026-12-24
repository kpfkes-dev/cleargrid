# ClearGrid — Ultimate Clean-Room Parity Spreadsheet Engine (Rust)

Native, zero-bloat spreadsheet engine and desktop app built via strict clean-room specification targeting maximum observable parity across ECMA-376 (.xlsx), [MS-XLS], [MS-XLSB], and ISO/IEC 26300 (.ods).

## Commands
- Check: `cargo check --workspace`
- Test all: `cargo test --workspace`
- Module conformance: `cargo test --test conformance_<module>`
- Oracle diff: `python tools/oracle_diff.py --module <module>` (or `python3` on macOS/Linux)

## Hard Clean-Room Rules
- Never decompile proprietary binaries or copy proprietary code, icons, copyrighted UI strings, themes, or trademarks.
- `builder` agents may ONLY read `AGENTS.md`, `spec/`, `contracts/`, `spec/diffs/`, `locales/`, and `tests/conformance/`.
- Cross-room communication happens strictly via files in `spec/`, `contracts/`, and `spec/diffs/`.
- Never alter `contracts/` or `tests/conformance/` inside `builder` to force a passing test.

## Execution Order (Phase 1 — 14 Parity Modules)
1. `engine-core`
2. `formula-parser`
3. `calc-graph`
4. `functions-core`
5. `i18n-locales`
6. `xlsx-io`
7. `legacy-formats`
8. `formatting-print-review`
9. `settings-engine`
10. `analytics-solver`
11. `auditing-views`
12. `ui-grid`
13. `tables-charts`
14. `parity-hardening`

## Checkpoint Execution (1 Step per Run, Raw Proof Always)
- Check `ROADMAP.md` first. Execute ONLY the next single unchecked item (`Bootstrap` first, then 1 module per turn).
- Do NOT ask routine design, crate selection, or implementation questions inside a step — decide sensibly and finish the step.
- After completing the step, STOP and output raw logs: `firewall` verdict, `cargo test --workspace` output, `oracle_diff.py` output, `git diff --stat`, and updated `ROADMAP.md` status. Wait for user `дальше`/`работай` before starting the next module.
- Whenever `analyst` or `oracle` discovers a missing standard Excel/ECMA-376 feature, function, quirk, or edge case not listed in this spec, add it automatically to `ROADMAP.md` (`[ ] gap: <name>`) and run `/clone-module` on it until `0 mismatches`.
- Stop and ask the user ONLY for: destructive/irreversible deletions, legal/IP ambiguity that `firewall` rejects twice, or missing external credentials.

## Performance & Footprint Budgets
- Release profile: `lto = "fat"`, `codegen-units = 1`, `opt-level = "z"` or `3` (benchmark both), `strip = true`, `panic = "abort"`.
- Zero Electron, Chromium, or embedded browser runtime. Pure native Rust UI + engine.
- **First-class OS builds (Windows, macOS, Linux):**
  - Windows (`x86_64`, `aarch64`): portable `.exe` + `.msi` installer
  - macOS (`aarch64` Apple Silicon + `x86_64` Intel universal binary): `.app` + `.dmg`
  - Linux (`x86_64`, `aarch64`): `.AppImage`, `.deb`, `.rpm`, and `.tar.gz`
  - Native shortcut mapping (`Ctrl` on Windows/Linux ↔ `Cmd` on macOS) and OS-native file dialogs, drag-and-drop, and HiDPI/Retina scaling.
  - Provide a `.github/workflows/release.yml` CI matrix building and verifying all 3 operating systems automatically.
- Targets: cold start `< 100ms`, idle RAM `< 40 MB` (core/CLI) / `< 100 MB` (GPU desktop UI via `egui`/`glow`), single stripped binary `< 25 MB` (target `< 15 MB`), 100k-row CSV open `< 500ms`, grid scroll `>= 60-120 FPS`.

## Definition of Done
- Every test in `tests/conformance/` passes (`cargo test --workspace`).
- `python tools/oracle_diff.py --module <module>` reports `0 mismatches`.
- Benchmarks and binary size checks pass `ROADMAP.md` targets.
- Zero stubs, panics, or silent fallbacks in core calculation or serialization paths.
