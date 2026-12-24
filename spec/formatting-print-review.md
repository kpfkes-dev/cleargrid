# Specification: `formatting-print-review`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.8.31 Number Formats, §18.3.1.63 Page Setup, §18.3.1.46 Header/Footer, §18.3.1.85 Sheet Protection), ClearGrid `parity-invariants.md`.

## 1. Purpose
`formatting-print-review` provides the headless number format engine, cell style & metric-compatible font fallback model, print pagination & header/footer expansion, and review/protection metadata (`notes`, `threaded comments`, `sheet/workbook protection`). It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Number Format Engine (`format_value`)
- **4-section split:** `positive;negative;zero;text` split strictly outside `"..."` quotes and `\` escapes.
  - 1 section: applies to all numbers (`negative` prepends `-`).
  - 2 sections: `positive/zero;negative` (`negative` uses magnitude without auto `-`).
  - 3 sections: `positive;negative;zero`.
  - 4 sections: `positive;negative;zero;text`.
- **Conditional sections:** Supports `[>N]`, `[>=N]`, `[<N]`, `[<=N]`, `[=N]`, `[<>N]` prefixes selecting the first matching numeric section.
- **Color tags:** Extracts `[Black]`, `[Red]`, `[Green]`, `[Blue]`, `[Yellow]`, `[Magenta]`, `[Cyan]`, `[White]` as metadata `FormattedCell.color` without emitting the tag text.
- **Numeric tokens:**
  - `General`: canonical decimal (normalizing `-0.0 -> +0.0`, 15 significant digits max).
  - Fixed decimals (`0.00`, `#.00`), thousands grouping (`#,##0`, `#,##0.00`), trailing comma scaling (`#,##0,` divides by `1_000`), percentage (`0%`, `0.00%` multiplies by `100`), scientific (`0.00E+00`).
  - Literal text `"..."`, escaped char `\c`, locale currency `[$€-407]` emits the symbol before `|`.
- **Date/Time & Elapsed tokens:**
  - 1900 date serial (`1 = 1900-01-01`, slot `60 = 1900-02-29`).
  - `yyyy`, `yy`, `mm`, `dd`, `hh`, `ss`, and elapsed `[h]:mm:ss` / `[mm]:ss`.
- **Text section:** `@` placeholder substitutes the cell text value.

## 3. Metric-Compatible Fallback Font Table
Maps common desktop font families (ASCII case-insensitive) to open-source metric-compatible fallbacks for consistent cross-OS line-wrapping and pagination:
- `Calibri` -> `Carlito`
- `Cambria` -> `Caladea`
- `Arial` -> `Liberation Sans`
- `Times New Roman` -> `Liberation Serif`
- `Courier New` -> `Liberation Mono`
- Unknown font names return themselves unchanged.

## 4. Print Layout & Header/Footer Expansion
- Expands `&P` (page number), `&N` (total pages), `&D` (date string), `&F` (workbook filename), `&A` (sheet name), and `&&` (literal `&`).
- Computes page count from `(total_rows, total_cols, rows_per_page, cols_per_page)` plus manual horizontal/vertical page breaks.

## 5. Review & Protection
- `CellProtection { locked: bool, hidden: bool }` (default `locked: true, hidden: false`).
- `SheetProtection { enabled: bool, allow_select_locked: bool, allow_select_unlocked: bool, allow_format_cells: bool, allow_sort: bool, allow_auto_filter: bool }`.
- Editing a cell is allowed iff `!sheet_protection.enabled || !cell_protection.locked`.
- Threaded comment model (`id`, `author`, `text`, `timestamp`, `replies`).
