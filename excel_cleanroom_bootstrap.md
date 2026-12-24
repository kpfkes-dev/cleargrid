# ClearGrid: Final Clean-Room Spec & One-File Antigravity Runner (v5.2 — Final Locked Edition)

> **How to use (1 file, 1 word):** Drop this file into an empty folder in **Google Antigravity** and type: **`работай`** (or **`go`**).
>
> **Mandatory Execution Mode — Step-by-Step With Raw Proof Logs:**
> - **NEVER try to build all 14 modules in one pass.** Execute **strictly ONE step per run** using `ROADMAP.md` as persistent state:
>   - Run 1 (empty folder): Initialize **Git + private GitHub repo `cleargrid`** (Section 3.0), execute **Section 3 (Bootstrap)**, run `cargo check --workspace`, make initial commit, and push to private `origin`.
>   - Each next run (`работай` / `дальше` / `continue`): Pick the **first unchecked `[ ]` module** in `ROADMAP.md` and run `/clone-module <module>` end-to-end (`analyst -> firewall -> red tests -> builder -> oracle`).
> - **NEVER ask routine design or coding questions** during a step — pick clean, sensible defaults and log major architectural choices in `docs/adr/`.
> - **ALWAYS stop after completing that single step/module** and print a **Raw Evidence Report** before waiting for `дальше`:
>   1. `firewall` verdict (`PASS` / `FAIL`)
>   2. Raw stdout tail of `cargo test --workspace` (exact pass/fail counts)
>   3. Raw stdout of `python3 tools/oracle_diff.py --module <module>` (`0 mismatches` or `spec/diffs/blocked.md` if circuit breaker hit after 5 tries)
>   4. Raw output of `git status -s`, `git log --oneline -n 5`, and `git diff --stat` (plus binary size/timing when applicable)
>   5. Updated `ROADMAP.md` progress line (e.g., `Completed: 2/14 — Next: calc-graph`)
> - **Never claim a step passed without pasting the fresh raw command output.**
---

## 1. Mission & Three-Phase Architecture

**Goal:** Build **ClearGrid** (neutral placeholder name; never use trademarked vendor names in branding), a native, cross-platform (**Windows, macOS, and Linux** as first-class native targets) spreadsheet engine and desktop application in **Rust** aiming for **maximum legally clean, verifiable parity** with modern `.xlsx` spreadsheets:

1. **Phase 1 — Maximum Clean-Room Parity (14 Modules, 0 Oracle Mismatches):**
   Match every observable standard behavior from public **ECMA-376 / ISO/IEC 29500 (`.xlsx`)**, **`[MS-XLS]` (`.xls` BIFF8)**, **`[MS-XLSB]` (`.xlsb`)**, **ISO/IEC 26300 (`.ods`)**, **IEEE-754**, and **Unicode CLDR** specifications — including calculation, all standard formula categories, localized formulas & UI, formatting, printing/PDF, settings, auditing, Goal Seek/Solver, Analysis ToolPak, sparklines, slicers, tables, pivot basics, and charts.
   *Rule:* Zero experimental deviations during Phase 1.

2. **Phase 2 — Beyond Parity (Unlocked Only After Phase 1 = 100%):**
   Add features that surpass legacy spreadsheets (interactive formula debugger, Git-diffable `.cgrid` format, multi-million-row SQL/Parquet analytics, safe WASM/Python custom functions, optional free-API AI formula helper).

3. **Phase 3 — Separate Engines & Legal-Boundary Track (Documented in Section 6):**
   Full engineering playbooks for the massive standalone engines (`VBA/.xlsm`, `Power Query M`, `Power Pivot DAX`, `Real-Time CRDT Sync`, `Cross-Platform Extension Bridge`) and exact rules for achieving **1-to-1 workflow/muscle-memory parity** without infringing copyright, trademarks, or trade dress.

### 1.1 Killer Feature & Core UI/UX Blueprint

**Product Pitch:** *A native, blazing-fast Rust spreadsheet (`< 100ms` cold start, `< 40 MB` idle RAM, `< 25 MB` single binary) with maximum `.xlsx`/formula parity and built-in MCP AI-agent support from day one.*

- **Killer Features (Why Users Switch):**
  1. **Agent-Native by Default (`agent-bridge`):** Any external AI agent (Google Antigravity, Cursor, Codex, Claude Code) reads, audits, evaluates, and edits workbooks via built-in MCP + JSON CLI with `read_only` safety and one-click `Ctrl+Z` rollback of entire agent passes.
  2. **Visual Formula Debugger (Phase 2):** Step-by-step sub-expression evaluator, implicit coercion badges, and live precedent/dependent arrows directly on the grid.
  3. **Git-Diffable Format (`.cgrid`, Phase 2):** Lossless diff-friendly export alongside `.xlsx` for clean pull requests and cell/formula diffs.
  4. **Zero-Freeze Scale (Phase 1 + 2):** GPU-accelerated virtualized grid (`60–120 FPS` at 1M rows), streaming CSV/Parquet loading, and native SQL query pane (Phase 2).

- **Complete UI/UX Experience (Familiar Muscle Memory, Original Design):**
  1. **Grid & Navigation:** GPU virtualized canvas, freeze/split panes, side-by-side window comparison, row/column outlining, sheet tab bar (drag reorder, color, hide/unhide), View Modes (`Normal`, `Page Break Preview`, `Page Layout`), zoom.
  2. **Command Bar & Palette:** Clean ribbon-style tabbed toolbar with original neutral vector icons + keyboard-first **Command Palette (`Ctrl+K` / `Cmd+K`)** for instant access to any action, function, or cell.
  3. **Formula Bar:** Syntax highlighting, color-coded live range references on the canvas, point-and-click reference insertion, and locale-aware argument hints (`SUM`/`СУММ`, `VLOOKUP`/`ВПР`).
  4. **Everyday Editing:** Drag autofill handle, multi-range selection, inline editing, **In-Cell Checkboxes**, basic **Form Controls**, **Flash Fill**, **Paste Special** (All, Values, Formulas, Formats, Transpose, Add/Sub/Mul/Div), regex Find & Replace, atomic Undo/Redo.
  5. **Visuals & Analysis:** Sparklines (line, column, win/loss), slicers & timelines, conditional formatting (color scales, data bars, icon sets, `priority`/`stopIfTrue`/`dxf`), native charts, live status bar aggregates (Average, Count, Numerical Count, Min, Max, Sum).
  6. **Themes, HiDPI & Global Scripts:** Light/Dark/System themes, crisp HiDPI/Retina rendering, OS-native shortcuts (`Ctrl` on Windows/Linux ↔ `Cmd` on macOS), **all-language UI** with full **RTL mirroring** and **CJK/IME** input shaping via HarfBuzz/BiDi.

### 1.2 Competitive Victory Targets (How ClearGrid Outperforms Existing Clones)

Benchmark every release directly against the documented public gaps of existing open-source Rust spreadsheets (e.g., GridCraft's ~158 MB idle RAM, single-threaded recalc, ~30% chart readiness, partial localization, missing `.xltx` templates, unproven `.xlsx` round-trip, inability to save encrypted files, and unverified builds). ClearGrid must win on **all 10 user-visible axes**:

| # | Axis | Target Standard in ClearGrid (Must Beat Baseline) | How Builder Achieves It |
|---|---|---|---|
| 1 | **Idle RAM** | `< 40 MB` empty workbook (vs ~158 MB in competing Rust clones) | Share font buffers once, lazy glyph atlas loading, compact tiled sparse storage, zero full-DOM bloat |
| 2 | **Multi-Threaded Recalc** | Parallel DAG level evaluation across all CPU cores + `LAMBDA` memoization | `rayon` wave-parallel scheduler over topological levels; target `>= 5–10×` faster on 50k+ complex formulas |
| 3 | **Large File Scale (100 MB+)** | Open & navigate **100 MB+ `.xlsx`** and **1M-row CSV** smoothly without OOM | Streaming XML/ZIP parser (`quick-xml`), string interning, zero full-file DOM allocation |
| 4 | **Lossless `.xlsx` Round-Trip** | Zero dropped XML parts, zero Excel repair prompts, preserve `xl/metadata.xml` (`cm` dynamic-array flags even on scalar returns) | Byte-preserving passthrough archive + explicit round-trip corpus test gate |
| 5 | **Production Charts** | Full chart XML option retention, dual axes, trendlines, data tables, legends, vector SVG/PDF export | Complete chart model + round-trip diff assertions |
| 6 | **Table & Shape Stability** | Auto-expand tables on adjacent edit, atomic formula rewrite on table/col rename, safe header delete, editable lines/arrows/text-boxes | Event-sourced `Command` atomic updates + regression tests |
| 7 | **Templates & Encryption** | Native **`.xltx` / `.xltm`** open/save + **ECMA-376 Agile Encryption (AES-256)** open & save + full `.xls`/`.xlsb`/`.ods` | Integrated codecs in `xlsx-io` and `legacy-formats` |
| 8 | **Complete Localization** | **100% UI key parity** across bundled languages (never ~43% partial) + full RTL/CJK shaping + localized formulas | Automated CI check failing on missing translation keys vs `locales/en.json` |
| 9 | **Memory Safety** | `#![forbid(unsafe_code)]` across workspace crates | Pure safe Rust by default; zero raw-pointer shortcuts |
| 10 | **Verified Reproducible Builds** | Zero "Unverified build" warnings: CI-built signed artifacts + **SLSA provenance** + SHA-256 manifests | `.github/workflows/release.yml` attestation on every tag |

### 1.3 Unfair Killer Features (Beyond Both Excel & GridCraft)

Because competing Rust clones already expose basic MCP endpoints, ClearGrid separates itself permanently in **Phase 2** with **5 signature capabilities absent from both Excel and GridCraft** (designed into the `Command` log and headless core from day one):

1. **Agent Sandbox Branches & PR-Style Diff Review (`Accept / Reject`):**
   External AI agents edit an isolated **draft branch** of the workbook rather than mutating live user data blindly. Changed values, formulas, and styles highlight green/red directly on the grid so the user can accept or reject edits cell-by-cell or all at once.
2. **X-Ray Formula Debugger & Recalc Heatmap:**
   Clicking any formula expands an interactive sub-expression evaluation tree with live intermediate values, highlights implicit type coercions (text <-> number), and overlays a **millisecond recalc heatmap** pinpointing slow formulas across the sheet.
3. **Non-Linear Time-Travel History:**
   Built directly on the event-sourced `Command` log: inspect a timeline of every human and AI edit and selectively revert a specific edit from hours ago without wiping unrelated subsequent work.
4. **Native `SQL` Sheet Over Million-Row CSV / Parquet:**
   Add a first-class `SQL` tab beside regular worksheets to run fast `JOIN`, `GROUP BY`, and window queries over live sheet ranges and streaming CSV/Parquet files — zero Power Query boilerplate, zero OOM crashes.
5. **Instant Workbook Risk X-Ray (1-Second Audit on Open):**
   Automatically flag hidden dangers in third-party workbooks: hardcoded magic constants inside formulas (e.g., `=B2*1.18`), truncated `SUM` ranges, broken formula consistency inside a column, hidden sheets, and suspicious external links.

---

## 2. Legal Clean-Room & IP Hygiene Policy

- **Public Specs Only (Dirty Room):** `analyst` uses **only** public specifications (ECMA-376, `[MS-XLS]`, `[MS-XLSB]`, `[MS-VBAL]`, `[MS-OVBA]`, ISO/IEC 26300, IEEE-754, Unicode CLDR) and black-box input/output observations from synthetic fixtures or headless **LibreOffice Calc**.
- **Zero Proprietary Code or Assets:** Never decompile or disassemble proprietary binaries. Never copy source code, icons, artwork, sound effects, trademarked theme palettes, or copyrighted localization files.
- **No Trademark Infringement:** Keep crate names, CLI flags, docs, and UI labels original (`cleargrid`). Use interoperability statements factually (e.g., "supports `.xlsx`, `.xls`, `.xlsb`, `.ods`").
- **Hard Two-Room Wall:** `builder` (Clean Room) reads **only** `AGENTS.md`, `spec/`, `contracts/`, `spec/diffs/`, `locales/`, and `tests/conformance/`.
- **Firewall Gate:** Every module spec must receive `PASS` from `firewall` before `builder` edits `crates/`.
- **Original UI Strings & Icons:** All translations in `locales/*.json` and vector icons must be freshly authored/open-licensed (e.g., MIT/Lucide-style neutral icons).

---

## 3. Auto-Bootstrap Manifest (What Antigravity Must Create First)

### 3.0 Git & Private GitHub Repository Setup (Run 1 — Before Any Feature Code)

1. **Initialize Local Git:**
   - Run `git init -b main` (if `.git` does not exist yet).
   - Create `.gitignore` ignoring `/target`, `*.log`, `.env*`, `.DS_Store`, `Thumbs.db`, `tmp/`, and temporary oracle artifacts.
2. **Create Dedicated Private GitHub Repo (`cleargrid`):**
   - Check `gh auth status`.
   - If authenticated and no `origin` remote exists: create a **PRIVATE** repository named `cleargrid` and link it:
     `gh repo create cleargrid --private --source=. --remote=origin`
   - **NEVER create a public repository by default.**
   - If `gh` is not installed or not authenticated: finish local `git init` and Bootstrap safely, print the exact command for the user to log in (`gh auth login`) or provide their private remote URL, and continue with local commits until linked.
3. **Git & GitHub Working Rules:**
   - Branch per module: `feat/<module>` (or isolated git worktree `workspace="branch"`).
   - Clean-room commit separation (strictly separate commits, conventional format):
     - `spec(<module>): add behavioral spec and contract` (`analyst` + `firewall`)
     - `test(<module>): add conformance tests from contract`
     - `feat(<module>): implement clean-room module` (`builder`)
   - Merge to `main` and `git push origin main` ONLY after `cargo test --workspace` passes and `oracle_diff.py` reports `0 mismatches`.
   - **Hard Safety:** Never force-push `main`, never rewrite pushed history, never commit secrets/tokens/API keys, and never make the repository public without explicit user command.

### 3.0b Professional GitHub `README.md` & Funding Presentation

Create and maintain a flagship-grade `README.md` (plus `.github/FUNDING.yml`) following strict engineering aesthetics:

1. **Zero Emojis:** Do NOT use emojis anywhere in `README.md`, badges, headings, tables, or docs. Keep typography clean, restrained, and crisp (like Servo, Zed, or ripgrep).
2. **Hero Header & Badges:** Minimal SVG wordmark/logo in `assets/logo.svg`, concise 1-line tagline, language switcher links (`English | Русский | Українська`), and clean flat shields badges (CI build, License `MIT/Apache-2.0`, Rust version, platforms `Windows | macOS | Linux`, and live parity counter from `ROADMAP.md`).
3. **Real Benchmark Charts & Demo GIFs (`assets/`):**
   - Generate clean dark/light SVG benchmark charts (`assets/bench-startup.svg`, `assets/bench-memory.svg`, `assets/bench-size.svg`) strictly from **real measured benchmark runs** (never invent fake numbers; use clean `"Pending Phase 1 benchmark"` labels until measured).
   - Once `ui-grid` renders, capture and embed a crisp animated demo GIF (`assets/demo.gif`) showing 1M-row scrolling, formula recalculation, and live MCP agent editing with `Ctrl+Z` rollback.
4. **Collapsible GitHub Toggles (`<details><summary>`):** Organize deep sections (Architecture Diagram, Full 14-Module Parity Matrix, Supported Functions List, Build from Source for Windows/macOS/Linux, MCP Agent Setup for Antigravity/Cursor/Codex/Claude Code, Security & Clean-Room Guarantee, Roadmap) inside clean expandable toggles so the top of the README stays razor-sharp.
5. **Support / Sponsor Block (`.github/FUNDING.yml`):** Include a restrained, optional **Support** section with clean badges/links for **Buy Me a Coffee** and **GitHub Sponsors** (using explicit placeholder URLs documented in `.github/FUNDING.yml` for the user to swap in their own handle before going public).

On first run, Antigravity must create the full workspace layout below before implementing feature code:

```text
cleargrid/
├── EXCEL_CLEANROOM_BOOTSTRAP.md     # This master spec (keep untouched)
├── AGENTS.md                        # Root rules (always_on in Antigravity)
├── ROADMAP.md                       # Live Phase 1 (14 modules), Phase 2 & Phase 3 checklist
├── Cargo.toml                       # Rust workspace manifest
├── .agents/
│   ├── rules/
│   │   ├── clean-room-boundary.md   # Hard two-room isolation & IP hygiene
│   │   └── parity-invariants.md     # Errors, IEEE-754, dates, locales, shortcuts
│   ├── agents/
│   │   ├── analyst.md               # Dirty Room: specs + contracts + fixtures
│   │   ├── firewall.md              # Gatekeeper: audits purity & testability
│   │   ├── builder.md               # Clean Room: pure Rust implementation
│   │   └── oracle.md                # Differential verifier: oracle vs clone
│   └── skills/
│       └── clone-module/
│           └── SKILL.md             # Reusable module execution loop
├── spec/                            # Vetted behavioral specs (no code snippets)
│   └── diffs/                       # Oracle mismatch logs per module
├── contracts/                       # JSON schemas, function maps, test vectors
├── locales/                         # Original UI & formula localization packs
├── tests/
│   ├── fixtures/                    # Synthetic .xlsx/.xls/.xlsb/.ods/.csv fixtures
│   └── conformance/                 # Independent black-box acceptance tests
├── tools/
│   └── oracle_diff.py               # Differential oracle runner (Python 3)
└── crates/
    ├── engine-core/                 # Sparse grid, types, A1/R1C1, 3D refs, named ranges
    ├── formula-parser/              # Lexer, AST, precedence, structured refs, `@`
    ├── calc-graph/                  # DAG, recalc, cycles, volatility, spill
    ├── functions-core/              # All standard ECMA-376 function categories
    ├── i18n-locales/                # Multi-language UI, localized formulas & separators
    ├── xlsx-io/                     # Lossless ECMA-376 .xlsx zip/XML round-trip
    ├── legacy-formats/              # [MS-XLS] .xls, [MS-XLSB] .xlsb, .ods, XML 2003, CSV wizard
    ├── formatting-print-review/     # Number formats, styles, print/PDF, comments, protection
    ├── settings-engine/             # App & workbook calculation/display/keybind options
    ├── analytics-solver/            # Goal Seek, Data Tables, Scenarios, Solver, ToolPak
    ├── auditing-views/              # Formula audit, error flags, watch window, view modes
    ├── ui-grid/                     # Native GPU grid, ribbon UX, formula bar, shortcuts, clipboard
    ├── tables-charts/               # Tables, filters, validation, condfmt, pivot, slicers, charts, sparklines
    ├── agent-bridge/                # Native MCP server + JSON-RPC API for any AI agent
    └── cleargrid-cli/               # Headless CLI runner for oracle_diff.py
```

### 3.1 `AGENTS.md` (write verbatim)

```markdown
# ClearGrid — Ultimate Clean-Room Parity Spreadsheet Engine (Rust)

Native, zero-bloat spreadsheet engine and desktop app built via strict clean-room specification targeting maximum observable parity across ECMA-376 (.xlsx), [MS-XLS], [MS-XLSB], and ISO/IEC 26300 (.ods).

## Commands
- Check: `cargo check --workspace`
- Test all: `cargo test --workspace`
- Module conformance: `cargo test --test conformance_<module>`
- Oracle diff: `python3 tools/oracle_diff.py --module <module>`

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
- Targets: cold start `< 100ms`, idle RAM `< 40 MB`, single stripped binary `< 25 MB` (target `< 15 MB`), 100k-row CSV open `< 500ms`, grid scroll `>= 60-120 FPS`.

## Definition of Done
- Every test in `tests/conformance/` passes (`cargo test --workspace`).
- `python3 tools/oracle_diff.py --module <module>` reports `0 mismatches`.
- Benchmarks and binary size checks pass `ROADMAP.md` targets.
- Zero stubs, panics, or silent fallbacks in core calculation or serialization paths.
```

### 3.2 `.agents/rules/clean-room-boundary.md`

```markdown
---
trigger: always_on
description: "Enforce clean-room legal hygiene and strict analyst/builder isolation."
---
# Clean-Room Boundary
1. Use only public specs (ECMA-376, [MS-XLS], [MS-XLSB], ISO/IEC 26300, IEEE-754, CLDR) and black-box observations.
2. Reject any spec in `spec/` containing copied proprietary source code or copyrighted UI copy.
3. Keep branding, crate names, icons, and themes original (`cleargrid`); match workflow/muscle memory cleanly.
4. Author all locale files in `locales/` freshly from scratch or public CLDR data.
5. Update `ROADMAP.md` (`[ ]` -> `[/]` -> `[x]`) only after fresh verified tool output.
```

### 3.3 `.agents/rules/parity-invariants.md`

```markdown
---
trigger: always_on
description: "Non-negotiable calculation, type, error, locale, shortcut, and round-trip parity invariants."
---
# Spreadsheet Parity Invariants
1. **Exact Error Set (9 codes):** `#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`.
2. **Error Precedence:** Propagate first evaluation error strictly; never coerce errors into `0` or `""`.
3. **Number Semantics (Exact Excel IEEE-754 Quirks):** Normalize `-0.0` to `+0.0`; forbid `Infinity`/`-Infinity`/`NaN` (emit `#DIV/0!` or `#NUM!`); flush denormalized underflows to `0.0`; truncate user input & display to **15 significant digits** while persisting up to **17-digit** binary approximation inside `.xlsx` XML; use explicit oracle epsilon (`1e-9` relative default, exact integers for dates/counts/indices).
4. **Date Serials:** Support 1900 date system (serial `1` = `1900-01-01`, preserving legacy slot `60` = `1900-02-29`) and workbook `date1904` flag.
5. **Canonical Storage vs Localized Display:** Always store canonical English ECMA-376 formulas with `,` args and `.` decimals internally and in `.xlsx`. Translate strictly at the `i18n-locales` boundary.
6. **Lossless Round-Trip (ECMA-376 5th Edition):** Target Parts 1 (ML Reference), 2 (OPC), 3 (MCE), and 4 (Transitional). Store raw formula text separately from cached evaluated values; pass through unknown OOXML parts unchanged.
7. **Dynamic Arrays & Spill:** Emit `#SPILL!` when spill targets are occupied; track spill bounds dynamically.
8. **Muscle-Memory Parity:** Preserve standard spreadsheet keyboard navigation (`F2`, `F4`, `F9`, `Ctrl+Arrow`, `Ctrl+Shift+Arrow`, `Alt+=`, `Ctrl+D`, `Ctrl+R`, `Ctrl+T`, `Ctrl+Shift+L`, `Ctrl+;`, `Ctrl+Shift+;`, `Ctrl+~`, `Ctrl+Space`, `Shift+Space`).
```

### 3.4 `.agents/agents/{analyst,firewall,builder,oracle}.md`

- **`analyst.md`**: Dirty Room Analyst. Writes only to `spec/<module>.md`, `contracts/<module>.json`, `locales/`, and `tests/fixtures/<module>/`. Never touches `crates/`. Includes at least **40 concrete input -> expected output edge-case vectors** per calculation/parsing/format module.
- **`firewall.md`**: Read-only IP & completeness gatekeeper. Outputs strictly `PASS` or `FAIL` with bullet fixes. Fails on copied proprietary code/UI strings, ambiguous error precedence/coercion/locale rules, or untestable requirements.
- **`builder.md`**: Clean Room Builder. Reads only `AGENTS.md`, `spec/`, `contracts/`, `spec/diffs/`, `locales/`, and `tests/conformance/`. Writes panic-free Rust with zero `todo!()` in core paths. Never alters `contracts/` or `tests/conformance/`.
- **`oracle.md`**: Differential Verifier. Runs `python3 tools/oracle_diff.py --module <module>` (plus optional `--libreoffice` cross-check using `soffice --headless --convert-to xlsx`), compares type, exact error code, numeric delta, formatted display string, and round-trip preservation, and logs mismatches to `spec/diffs/<module>.md` (`cell | input | oracle | clone | delta`).

### 3.5 `.agents/skills/clone-module/SKILL.md`

```markdown
---
name: clone-module
description: Execute the full clean-room loop (spec -> firewall -> tests -> build -> oracle) for one ClearGrid module.
---
# Clean-Room Module Workflow
For target module `<module>`:
1. Run `analyst` -> `spec/<module>.md`, `contracts/<module>.json`, synthetic fixtures.
2. Run `firewall` -> stop until `PASS`.
3. Create failing `tests/conformance/conformance_<module>.rs` from `contracts/<module>.json`.
4. Run `builder` in isolated git worktree (`workspace="branch"`) until `cargo test --workspace` passes.
5. Run `oracle` -> `python3 tools/oracle_diff.py --module <module>`.
6. Loop `spec/diffs/<module>.md` back to `builder` until `0 mismatches`.
7. Mark `<module>` `[x]` in `ROADMAP.md` with exact test/oracle counts.
```

### 3.6 `tools/oracle_diff.py` (Starter Contract)

Executable Python 3 script supporting:
- `--module <name>`, `--engine-bin <path>` (default `cargo run -q -p cleargrid-cli --`), and `--libreoffice`.
- Reads `contracts/<module>.json` (`id`, `locale`, `sheet_cells`, `formula`, `format_code`, `expected_type`, `expected_value`, `expected_display`, `epsilon`).
- Pipes JSON fixtures to `cleargrid-cli`, compares type/error/numeric delta/bool/raw string/formatted display string.
- When `--libreoffice` is enabled and `soffice` is on `PATH`, recalculates synthetic `.xlsx` fixtures via headless LibreOffice Calc for independent verification.
- Writes `spec/diffs/<module>.md` and exits `0` iff `mismatches == 0`.

---

## 4. Phase 1 Maximum Parity Matrix (14 Modules)

| # | Module | Maximum Clean-Room Scope | Key Oracle Verification Targets |
|---|---|---|---|
| 1 | `engine-core` | Sparse tiled grid (`1,048,576 x 16,384` `XFD`), sheets, `CellValue` (incl. **inline images** & **nested list/array values**), A1/R1C1 addressing, relative/absolute/mixed refs, 3D sheet ranges (`Sheet1:Sheet3!A1:B2`), workbook/sheet-scoped named ranges. | Escaped sheet names, max bounds, all 9 error codes, ASCII case-insensitivity. |
| 2 | `formula-parser` | Lexer + AST parser, complete precedence (`:`, ` `, `,`, unary `-`/`+`, `%`, `^`, `*`/`/`, `+`/`-`, `&`, comparisons), implicit intersection `@`, array literals `{1,2;3,4}`, structured refs (`Table[Col]`, `[@Col]`, `[#This Row]`, `[#Totals]`, `[#All]`). | `-2^2 = 4`, string escaping `""`, union/intersection ranges, `#NAME?` vs syntax error. |
| 3 | `calc-graph` | Dependency DAG, topological eval, incremental dirty invalidation, circular reference detection + iterative mode (`max_iter`, `max_change`), volatile functions (`NOW`, `TODAY`, `RAND*`, `OFFSET`, `INDIRECT`, `INFO`, `CELL`). | Diamond eval-once, dynamic ref rewiring, 1,000+ depth chains without stack overflow. |
| 4 | `functions-core` | Full ECMA-376 & modern catalog: **Math/Trig**, **Stats**, **Logical**, **Lookup/Ref** (`VLOOKUP`/`HLOOKUP`/`INDEX`/`MATCH`/`XLOOKUP` with `search_algorithm`/`XMATCH`/`OFFSET`/`INDIRECT`/`FORMULATEXT`), **Text & Regex** (`TEXTJOIN`, `TEXTSPLIT`, `TEXTBEFORE`/`TEXTAFTER` incl. negative `instance_num`, `NUMBERVALUE`, `TEXT`, `VALUE`, `ARRAYTOTEXT`, `UNICODE`, PCRE2 regex **`REGEXTEST`**, **`REGEXEXTRACT`**, **`REGEXREPLACE`**), **Date/Time** (`DATEDIF`, `DAYS360`, `EOMONTH`, `NETWORKDAYS*`, `WORKDAY*`, `ISOWEEKNUM`, `YEARFRAC`), **Financial** (`NPV`/`XNPV`/`IRR`/`XIRR`/`MIRR`/`PMT`/`PPMT`/`IPMT`/`PV`/`FV`/`RATE`/`NPER`/`SLN`/`DDB`), **Info** (`IS*`, `ERROR.TYPE`, `CELL`), **Database** (`DAVERAGE`, `DCOUNT`, `DCOUNTA`, `DGET`, `DMAX`, `DMIN`, `DPRODUCT`, `DSTDEV`, `DSTDEVP`, `DSUM`, `DVAR`, `DVARP`), **Engineering** (`DEC2HEX`/`BIN2DEC`/`CONVERT`/`IM*`, `BESSELI/J/K/Y`, `BITAND`, `BITOR`, `BITXOR`, `BITLSHIFT`, `BITRSHIFT`), **Compatibility Aliases** (`CONCATENATE`, `BETADIST`, `NORMDIST`, `STDEV`, `VAR`, `PERCENTILE`, `QUARTILE`, `RANK`, `FLOOR`, `FORECAST`, `MODE`, etc. for legacy `.xlsx`/`.xls` files), **Web/XML/Import** (`WEBSERVICE` behind opt-in sandboxed network permission, `FILTERXML` XPath 1.0, `ENCODEURL`, **`IMPORTTEXT`**, **`IMPORTCSV`** behind opt-in local file/network permission), **Subtotals** (`SUBTOTAL`/`AGGREGATE` codes `1..11` & `101..111`), **Dynamic Arrays & Functional** (`FILTER`, `SORT`, `SORTBY`, `UNIQUE`, `SEQUENCE`, `TAKE`, `DROP`, `CHOOSECOLS`, `CHOOSEROWS`, `VSTACK`, `HSTACK`, `TOCOL`, `TOROW`, `WRAPROWS`, `WRAPCOLS`, `LET`, `LAMBDA`, `MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`, **`GROUPBY`**, **`PIVOTBY`**, **`FLATTEN(array, [pad_value], [levels])`**). | Target **478+ functions** minimum parity floor (HyperFormula 4.0 benchmark). Explicit regression tests for known clone traps: `AREAS((A1:A5,C1:C5))` union refs, `INDIRECT("R3C1", FALSE)` R1C1 mode, `SHEET(ref)`/`SHEETS(ref)`, `COUNT(FILTER(...))`/`COUNT(MODE.MULT(...))`, variadic `IMPRODUCT("2","3","4")`, `GROWTH` array literals, `PRICEMAT` (`settlement == issue`), wildcards (`*`, `?`, `~`), coercion, 1900 slot `60`, `#SPILL!`. |
| 5 | `i18n-locales` | **All-language global support** via extensible original UI packs (`locales/*.json` generated for every major world language/script via clean original translations + **Unicode CLDR** public locale rules), bidirectional **localized function names** for all standard spreadsheet locales (`SUM` ↔ `СУММ`, `IF` ↔ `ЕСЛИ`, `VLOOKUP` ↔ `ВПР`, `XLOOKUP` ↔ `ПРОСМОТРX`, `REGEXTEST` ↔ `РЕГТЕСТ`, `REGEXEXTRACT` ↔ `РЕГИЗВЛЕЧЬ`, `REGEXREPLACE` ↔ `РЕГЗАМЕНИТЬ`, etc.), **full RTL layout mirroring** (Arabic, Hebrew, Persian, Urdu), **CJK/IME composition & vertical/complex script shaping** (HarfBuzz + BiDi algorithm), locale decimal/list/thousands separators, calendars/date/month/weekday parsing, and currency symbols. | `.xlsx` always stores canonical English tokens; live locale switch updates formula bar & display without breaking recalc. |
| 6 | `xlsx-io` | Lossless ECMA-376 `.xlsx`/`.xltx` template ZIP/XML read/write (preserving `xl/metadata.xml` `cm` dynamic-array flags even on scalar returns) (`workbook.xml`, `sharedStrings.xml`, `styles.xml`, `sheet*.xml`, `tables/*`, `comments*`, `threadedComments*`, `charts/*`, `drawings/*`, `theme*.xml`, shapes/images anchor passthrough), **ECMA-376 Agile Encryption (AES-256 / SHA-512)** open-password read/write, and **XML Maps** (`xmlMaps.xml`). | Round-trip preserves formulas, cached values, merges, rich text, hyperlinks, named ranges, outlines, hidden rows/cols/sheets, unknown XML parts, and encrypted `.xlsx` reopen verification. |
| 7 | `legacy-formats` | Spec-clean parsers/exporters from public docs: **`[MS-XLS]`** `.xls` (BIFF8) reader, **`[MS-XLSB]`** `.xlsb` binary OOXML reader/writer, **ISO/IEC 26300** `.ods` reader/writer, SpreadsheetML 2003 XML reader, and interactive **CSV/TSV/Fixed-Width Import Wizard** (UTF-8/UTF-16/Windows-1251/Latin-1 auto-detect, delimiter & column-type preview). | Identical cell values/types extracted from equivalent `.xlsx`, `.xls`, `.xlsb`, `.ods`, and `.csv` fixtures. |
| 8 | `formatting-print-review` | Complete **number format engine** (4-section `pos;neg;zero;text`, conditions `[>100]`, colors `[Red]`, elapsed `[h]:mm:ss`, fractions `# ?/?`, scientific, padding `*_`, locale `[$€-407]`), cell styling (fonts, fills, gradients, borders, alignment/wrap/shrink/indent/rotation, rich text runs), **print & PDF/A export** (page size, margins, scaling/fit-to-pages, print area, repeat rows/cols, manual breaks, headers/footers `&P`/`&N`/`&D`/`&F`), **review** (notes, threaded comments, sheet/workbook protection & locked-cell flags). | Format string output matches oracle across negative/zero/text/date/elapsed edge cases; print page breaks match configured print area; includes metric-compatible fallback font table (`Carlito`/`Caladea`/`Liberation`) to minimize Windows vs macOS vs Linux column-width/wrap drift. |
| 9 | `settings-engine` | Persistent app JSON config + per-workbook flags: calc mode (`Automatic`, `AutomaticExceptTables`, `Manual`), iterative calc, `A1`/`R1C1`, `1900`/`1904` date system, precision-as-displayed, default font/size/sheet count, autosave & crash-recovery journal, live UI language/locale switch, customizable keybind maps, light/dark/system themes. | Workbook-level flags round-trip inside `calcPr`/`workbookPr`; app settings persist safely across restarts. |
| 10 | `analytics-solver` | **Goal Seek**, **1- and 2-variable Data Tables**, **Scenario Manager**, **Solver** (linear Simplex + bounded nonlinear optimization), **Analysis ToolPak** core (Descriptive Statistics, Histogram, Correlation, Covariance, Linear Regression, ANOVA Single-Factor, Moving Average, Exponential Smoothing, Rank & Percentile, FFT basics). | Goal Seek converges within tolerance; regression/ANOVA/Simplex outputs match reference math vectors within `1e-7`. |
| 11 | `auditing-views` | **Formula Auditing** (Trace Precedents, Trace Dependents, Remove Arrows, Show Formulas mode `Ctrl+~`, Evaluate Formula step-by-step dialog, Watch Window), **Background Error Checking** flags (number stored as text, inconsistent formula, omitted adjacent cells, unlocked formula, circular ref), **View Modes** (Normal, Page Break Preview, Page Layout, Custom Views, Zoom, Split View, New Window side-by-side), **Status Bar live aggregates** (Average, Count, Numerical Count, Min, Max, Sum), automatic Outlining/Subtotals. | Precedent/dependent graph matches `calc-graph` edges exactly; status bar aggregates match selected range instantaneously. |
| 12 | `ui-grid` | Native GPU-accelerated virtualized grid (60–120 FPS at 1M rows), ribbon-style tabbed toolbar (original neutral design/icons), formula bar with syntax & color-coded range highlighting, point-and-click ref insertion, inline edit, autofill handle (linear/series/date/formula shift), multi-range select, atomic Undo/Redo, TSV/HTML/internal clipboard (Paste Special: All, Values, Formulas, Formats, Transpose, Add/Subtract/Multiply/Divide), freeze panes, sheet tabs (drag/color/hide), Find & Replace (regex/wildcards/formulas/values), Text-to-Columns, Remove Duplicates, **Flash Fill** (local Programming-by-Example string pattern synthesizer), **In-Cell Checkboxes** (native boolean toggle rendering), basic **Form Controls** (checkbox/dropdown/button/slider linked to cell refs), full keyboard shortcuts, accessibility tree (UIA/ATK). | Zero UI freeze on large paste/recalc (background worker); full keyboard-only workflow parity. |
| 13 | `tables-charts` | Structured Tables (`ListObject` header/totals, auto-expand, calculated columns, **name tables at creation**), AutoFilter (checklist, text/number/date/color filters, multi-col sort), Data Validation (list/numeric/date/length/custom formula, alerts), Conditional Formatting (highlight, top/bottom, color scales, data bars, icon sets, formula rules, **`priority`**, **`stopIfTrue`**, and **`dxf`** differential styles), **Pivot Tables** (row/col/value/filter fields, aggregations, date/numeric grouping, calculated fields, refresh), **Slicers & Timelines**, **Sparklines** (line, column, win/loss), **Charts** (column, bar, line, area, pie, doughnut, scatter, bubble, combo, secondary axis, trendlines, labels/legends, `.xlsx` chart XML persistence), Shapes/TextBoxes/Images anchor editing. | Filter hides rows without mutating indices; `SUBTOTAL`/`AGGREGATE` react dynamically; pivot refresh & chart XML survive round-trip. |
| 14 | `parity-hardening` | Stress & fuzz suite: 100k+ row sheets, deep dependency graphs, complex financial/dynamic-array workbooks, multi-locale round-trip matrix, malformed XML/BIFF8 fuzzing, cold-start/RAM/recalc benchmarks. | 0 panics on fuzz corpus; startup < 150ms; 0 oracle mismatches across all Phase 1 suites. |

---

## 5. Phase 2 — Beyond Parity (Unlocked After Phase 1 = 100%)

1. **Git-Friendly Diffable Format (`.cgrid`):** Lossless folder/JSON/Parquet representation alongside `.xlsx` for clean diffs and PR reviews.
2. **Ultra-Scale Local Analytics:** Built-in SQL query pane over sheets/tables, SIMD multi-threaded recalc, streaming multi-million-row CSV/Parquet loader.
3. **Modern Safe Scripting:** Sandboxed custom functions via WASM / isolated Python bridge with deterministic caching.
4. **Productivity & Comfort UX:** Command palette (`Ctrl+K`), fuzzy global search across sheets/formulas/comments, side-by-side workbook diff view, optional free-API/local AI formula helper (offline-first, zero telemetry).

---

## 6. Phase 3 — Separate Engines & Legal-Boundary Track (How to Reach True 1-to-1)

Everything outside Phase 1 falls into two buckets: **massive standalone engines** (requiring separate repositories or sub-projects) and **legal boundaries** (where you replicate *behavior/muscle memory*, never copyrighted artwork). Here is the exact playbook for each:

### 6.1 VBA & `.xlsm` Macro Compatibility
- **Why separate:** Full VBA is an independent language runtime, compiler, bytecode VM, and massive object model.
- **How to achieve it cleanly:**
  1. Spec the language grammar strictly from public **`[MS-VBAL]`** (VBA Language Spec) and container format from **`[MS-OVBA]`** (Compound File Binary VBA storage).
  2. Build an independent crate `cleargrid-vba` (lexer -> AST -> bytecode VM) in Rust with a typed host object model (`Application`, `Workbook`, `Worksheet`, `Range`, `Cells`, `Chart`).
  3. **Security rule:** Sandbox file I/O, network, and OS calls behind explicit per-workbook permissions (never emulate unrestricted Win32 shell execution silently).
  4. **Verification oracle:** Run synthetic `.xlsm` macro fixtures (loops, `Range.Value`, `Offset`, `Find`, events `Workbook_Open`/`Worksheet_Change`) and assert final cell states match expected outputs.

### 6.1b Office Scripts (Modern TypeScript Automation)
- **Why separate:** Modern spreadsheet automation adds a sandboxed TypeScript/JS object model alongside legacy VBA.
- **How to achieve it cleanly:** Expose the same typed host object model used by `cleargrid-vba` (`Workbook`, `Worksheet`, `Range`, `Table`, `Chart`) to a lightweight embedded JS/TS runtime (e.g., QuickJS/Deno-core) behind strict per-script permissions, keeping scripts cross-platform and deterministic.

### 6.2 Power Query (M Language) & ETL Pipeline
- **Why separate:** Power Query is a complete lazy functional ETL engine with dozens of external connectors.
- **How to achieve it cleanly:**
  1. Implement an independent crate `cleargrid-etl` using the public **Power Query M Language Specification** (immutable tables, lazy evaluation, `let ... in ...` steps).
  2. Start with local/open connectors first: `CSV`, `JSON`, `XLSX`, `Folder`, `SQLite/PostgreSQL`, `HTTP/REST`.
  3. Store transformation steps as inspectable DAG nodes with instant step-by-step preview and push results cleanly back into `tables-charts` structured tables.

### 6.3 Power Pivot / Data Model (DAX)
- **Why separate:** In-memory columnar OLAP database + filter-context evaluation language.
- **How to achieve it cleanly:**
  1. Use an Apache Arrow-style columnar store with dictionary encoding for millions of rows in minimal RAM.
  2. Spec relationships (1-to-many star schema) and implement core DAX (`CALCULATE`, `FILTER`, `ALL`, `RELATED`, `SUMX`, time intelligence `TOTALYTD`/`SAMEPERIODLASTYEAR`) in a separate `cleargrid-olap` crate.
  3. Connect it directly to `Pivot Tables` in `tables-charts` as an alternative data source.

### 6.4 Real-Time Multi-User Collaboration (No Vendor Cloud)
- **Why separate:** Requires distributed conflict resolution and network transport.
- **How to achieve it cleanly:**
  1. Keep ClearGrid offline-first; add an optional self-hosted sync daemon (`cleargrid-sync`).
  2. Model cell edits, formatting, and sheet structural ops as **CRDTs** (e.g., Loro/Yjs-style fractional indices for rows/cols + LWW/operation logs per cell) over WebSockets.
  3. Broadcast live cursors/selections separately via ephemeral presence messages so offline edits merge cleanly upon reconnect.

### 6.5 COM / ActiveX / OLE & Enterprise Add-ins
- **Why separate:** Windows-only legacy binary ABI incompatible with clean cross-platform architecture.
- **How to achieve it cleanly:**
  1. Do **not** embed COM/ActiveX into the Rust core.
  2. Expose a clean, versioned **JSON-RPC / gRPC / WASM Plugin API** (`cleargrid-plugin-sdk`) so modern extensions work identically on Windows, Linux, and macOS.
  3. Only if legacy Windows enterprise interop is ever mandatory, build an *optional separate* Windows adapter binary translating external automation calls into the plugin API.

### 6.6 Pixel-Identical UI, Icons, Branding & Language Packs (Legal Boundary)
- **Why you must NOT copy 1:1 verbatim:** Copyright and trade dress protect specific artwork, icons, logos, exact proprietary UI phrasing, and product names — clean-room engineering does **not** override trademark or copyright on visual assets.
- **How to achieve 1-to-1 usability & muscle memory legally:**
  1. Match **functional layout hierarchy** (tabbed command bar, formula bar, grid canvas, bottom sheet tabs, live status bar aggregates) and **exact keyboard shortcuts**.
  2. Use **100% original neutral vector icons**, an original color system (light/dark/high-contrast), and original naming (`cleargrid`).
  3. Author **original UI localization packs** in `locales/*.json` (while still supporting exact standard **formula names** and **separators** for interoperability).


### 6.7 Complete Remainder Inventory (Cloud, Legacy & Enterprise Tails)

Every remaining feature found outside the local spreadsheet core is accounted for explicitly below, with its clean-room implementation or replacement strategy:

1. **Linked Data Types (Stocks, Geography, Currency):**
   - *Why outside Phase 1:* Original data streams rely on proprietary Microsoft/Bing/Wolfram cloud services.
   - *How to achieve parity:* Implement a generic typed entity cell model (`CellValue::Entity { schema, fields }`, supporting dot access like `=A1.Price`) backed by pluggable **open/free APIs** (e.g., public REST endpoints) configured by the user, offline-cached cleanly inside the workbook.
2. **In-Sheet Python (`=PY(...)`):**
   - *Why outside Phase 1:* Original runs inside a closed Microsoft cloud container.
   - *How to achieve parity:* Deliver as a **local sandboxed Python subprocess bridge** (in Phase 2) with Arrow/JSON frame transfer, deterministic execution limits, and zero cloud dependency.
3. **Corporate DRM / Sensitivity Labels (Microsoft Purview / AIP):**
   - *Why outside Phase 1:* Tied to Microsoft Entra/Purview tenant infrastructure.
   - *How to achieve parity:* Use open **ECMA-376 Agile Encryption (AES-256)** (already included in Phase 1 `xlsx-io`) plus optional local GPG/age-encrypted vault wrappers.
4. **Copilot, Analyze Data & `@mentions` Notifications:**
   - *Why outside Phase 1:* Cloud-hosted proprietary AI/notification stack.
   - *How to achieve parity:* Replace with optional local/free-API formula & insights assistant (Phase 2) and standard threaded comments (Phase 1 `formatting-print-review`); connect optional webhook notifications if running `cleargrid-sync` (Phase 3).
5. **Legacy Excel 4.0 Macro Sheets (XLM):**
   - *Why outside Phase 1:* Deprecated 1990s macro sheet format rarely used except in legacy files.
   - *How to achieve parity:* Preserve XML/BIFF8 macro sheet parts losslessly on round-trip (`xlsx-io`/`legacy-formats`); optionally add a read-only XLM disassembler/auditor inside `cleargrid-vba` (Phase 3) for safe migration.
6. **RTD (Real-Time Data) Servers & DDE (Dynamic Data Exchange):**
   - *Why outside Phase 1:* Windows-only legacy IPC mechanisms.
   - *How to achieve parity:* Replace with a clean cross-platform streaming feed API (WebSocket / gRPC / SSE push updates into `calc-graph` volatile cells) in Phase 3.
7. **OLAP/SSAS Cube Functions (`CUBEVALUE`, `CUBEMEMBER`, `CUBESET`, ...):**
   - *Why outside Phase 1:* Requires an external Microsoft Analysis Services / MDX server.
   - *How to achieve parity:* Map Cube functions cleanly onto the Phase 3 **`cleargrid-olap`** columnar engine (or open XMLA-compatible endpoints) once built.
8. **SmartArt & 3D Maps / Power Map:**
   - *Why outside Phase 1:* Proprietary diagram layout templates and cloud tile rendering.
   - *How to achieve parity:* Preserve SmartArt/3D-Map XML parts untouched during `.xlsx` round-trips; build clean original SVG diagram templates (flow/hierarchy/cycle) and open-tile map layers as optional Phase 3 visual plugins.
9. **Cross-OS Printer Driver & Sub-Pixel Font Metric Drift:**
   - *Why outside Phase 1:* Proprietary fonts (e.g., Calibri/Cambria) and OS print rasterizers differ subtly between Windows and Linux.
   - *How to achieve parity:* Ship metric-compatible open-source font fallbacks (`Carlito`, `Caladea`, `Liberation`) inside `formatting-print-review` and use deterministic HarfBuzz/Skia PDF layout rendering so print pagination matches consistently across OSes.

---


---

## 8. Native Universal AI-Agent Integration (`crates/agent-bridge`)

Design ClearGrid from day one as an **agent-native spreadsheet platform** where any external AI agent (Google Antigravity, Cursor, Codex, Claude Code, custom scripts, or free/local LLM backends) can operate workbooks directly and safely:

1. **Built-in MCP Server (stdio + optional local HTTP/SSE):**
   Expose clean, minimal, typed Model Context Protocol tools with bounded outputs:
   - `workbook_open`, `workbook_info`, `sheet_list`
   - `range_read` (values, formulas, types, formats — paginated)
   - `range_write` (atomic transactional batch edits, always undoable!)
   - `formula_evaluate` (dry-run expression eval against live workbook without mutating)
   - `formula_audit` (precedents, dependents, error scan, circular ref report)
   - `table_query` (filter/aggregate/SQL-like read)
   - `diff_preview` (human-readable cell-by-cell diff before committing edits)
2. **CLI & JSON-RPC Parity:** Every MCP tool maps 1-to-1 to a `cleargrid-cli` subcommand returning structured JSON, so shell agents and CI pipelines work without MCP overhead.
3. **Safety & Permission Scopes:** Default to `read_only` until explicitly started with `--allow-write`. Wrap every agent mutation in a named Undo transaction (`AgentEdit:<agent_name>`) so the user can review or revert an entire agent pass in one click (`Ctrl+Z`).
4. **Zero Vendor Lock-In:** No hardcoded paid API keys or mandatory cloud telemetry. Support pluggable OpenAI-compatible/local endpoints only when the user configures an optional in-app AI formula helper.

---

## 9. Extensible Future-Proof Architecture

Keep the repository clean and easy to evolve for years without rewrites:

1. **Headless Core First (`UI-Agnostic`):** `engine-core`, `formula-parser`, `calc-graph`, `functions-core`, `i18n-locales`, `xlsx-io`, and `legacy-formats` must have **zero UI crate dependencies** so they compile to native desktop, CLI, server, and WASM cleanly.
2. **Event-Sourced Command Log:** Route all mutations (UI edits, autofill, paste, Undo/Redo, AI agent writes, future CRDT sync) through a single typed `Command` enum with reversible deltas.
3. **Strict Trait Boundaries & Plugin SDK:** Define stable versioned traits for:
   - `FunctionRegistry` (add custom Rust/WASM/Python functions cleanly),
   - `FormatCodec` (add future file formats without touching core),
   - `DataConnector` (power future ETL/Power Query/live feeds),
   - `RendererBackend` (decouple grid logic from GPU backend).
4. **Architecture Decision Records (`docs/adr/`):** Whenever `builder` makes a non-trivial structural choice (tile size, GPU toolkit, XML crate, regex crate, concurrency model), record a 10-line ADR in `docs/adr/NNN-<topic>.md` explaining the choice, trade-off, and benchmark evidence.
5. **Automated Gap-Discovery Loop:** After finishing the 14 listed Phase 1 modules, `oracle` must run a full sweep against public ECMA-376/function inventories, append any newly discovered missing edge cases to `ROADMAP.md`, and keep looping `analyst -> firewall -> builder -> oracle` autonomously until zero known gaps remain.

---

## 7. Execution Protocol (Antigravity Runbook)

1. **Bootstrap:** Create every file/folder in Section 3 (`AGENTS.md`, `.agents/**`, `Cargo.toml`, `ROADMAP.md`, `tools/oracle_diff.py`, `locales/en.json`, `locales/ru.json`, and crate skeletons under `crates/`). Verify `cargo check --workspace` passes.
2. **Phase 1 Sequential Core:** Run `/clone-module` in order: `engine-core` -> `formula-parser` -> `calc-graph`. Advance only after `firewall: PASS`, `cargo test` green, and `oracle_diff.py` exit `0`.
3. **Phase 1 Parallel Wave:** Once `calc-graph` is green, fan out independent modules/sub-categories (`functions-core` categories, `i18n-locales`, `xlsx-io`, `legacy-formats`, `formatting-print-review`, `settings-engine`, `analytics-solver`, `auditing-views`) using `/run-workflow` or `/swarm` with isolated git worktrees (`workspace="branch"`).
4. **Integration, Agent Bridge & Hardening:** Run `ui-grid` -> `tables-charts` -> `agent-bridge` -> `parity-hardening`, then execute the automated gap-discovery sweep (Section 9.5) and fix any discovered gaps autonomously without asking routine questions.
5. **Post-Parity Transition:** Only when all 14 Phase 1 modules report `0` oracle mismatches and `0` skipped tests, ask the user whether to start **Phase 2 (Beyond Parity)** or spin up a **Phase 3 separate engine** (`cleargrid-vba`, `cleargrid-etl`, `cleargrid-olap`, or `cleargrid-sync`).

---

## 10. Operational Guardrails, Security & Release Readiness

These 6 rules prevent autonomous-agent loops, security bugs, and distribution blockers:

1. **Two-Tier Oracle Policy:** Use headless **LibreOffice Calc** for high-volume baseline checks, and maintain targeted saved reference `.xlsx` fixtures (verified cached values) for the ~3–4% edge cases where Calc diverges from ECMA-376/Excel behavior. Never silently copy Calc bugs into ClearGrid.
2. **Circuit Breaker (Quota Protection):** In autonomous `/clone-module` runs, cap retries at **5 `builder -> oracle` iterations per mismatch**. If still failing after 5 tries, log the exact minimal repro to `spec/diffs/blocked.md`, preserve working commits, and continue to the next unblocked module rather than burning infinite tokens.
3. **Anti-Cheating, Live Corpus & 1-Bug-to-10-Tests Rule:**
   - Reject any hardcoded test-vector branching in `crates/`.
   - Require randomized **property-based tests** and fuzz corpora (e.g., `SUM(range) == SUM(reversed(range))`, `load(save(wb)) == wb`, parser no-panic fuzzing) alongside fixed JSON fixtures.
   - **Real-World `.xlsx` Corpus Gate:** Run an automated differential round-trip (`open -> recalc -> save -> reopen -> compare every cell`) over a real-world open `.xlsx` corpus (formulas, pivots, charts, dates, formatting, styles) to uncover unscripted real-life glitches.
   - **1-Bug = 10 New Random Tests:** Whenever `oracle` uncovers a mismatch, `builder` must fix the *general rule* and `analyst` must add at least **10 randomized regression tests of the same failure class** before closing the diff.
4. **Untrusted File Security & Sandboxing:** Treat every `.xlsx`/`.xls`/`.xlsb`/`.ods`/`.csv` input as untrusted:
   - Enforce decompression ratio & max uncompressed size limits (**zip-bomb protection**).
   - Disable XML external entities & DTD resolution (**XXE protection**).
   - Sanitize internal ZIP entry paths against **path traversal** (`../`).
   - Block `WEBSERVICE`, `IMPORTTEXT`, remote images, and external workbook link refreshes by default behind explicit user opt-in (**SSRF protection**).
5. **Release Signing, Trust & Updates:** Configure `.github/workflows/release.yml` with hooks for **Windows code signing** (SmartScreen), **macOS signing & notarization** (Gatekeeper), SHA-256 checksum manifests for every artifact, and an optional opt-in updater checking signed GitHub Releases.
6. **License & Clean-Room Audit Trail:** License the repository under **MIT OR Apache-2.0** (add `LICENSE-MIT` and `LICENSE-APACHE` during Bootstrap). Keep `analyst`/`firewall` commits (`spec/`, `contracts/`) cleanly separated from `builder` commits (`crates/`) in Git history to preserve an auditable independent clean-room paper trail.
