# Specification: `engine-core`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.18.62 Cell Reference Syntax, §18.2.5 Named Ranges, §18.3.1.4 Cell Values), IEEE-754, ClearGrid `parity-invariants.md`.

## 1. Purpose
`engine-core` provides the headless, UI-agnostic spreadsheet data model and addressing primitives for ClearGrid:
- Sparse tiled worksheet grid covering `1..=1,048,576` rows and `1..=16,384` columns (`A` through `XFD`).
- Multi-sheet `Workbook` container preserving sheet order, hidden state, and ASCII case-insensitive sheet lookup.
- Canonical `CellValue` representation with exact IEEE-754 normalization rules and all 9 standard error codes.
- `A1` and `R1C1` cell/range address parsing and formatting (relative, absolute, mixed, single-cell, rectangular range, full-row, full-column).
- Sheet-qualified and 3D sheet range references (`Sheet1:Sheet3!A1:B2`) including quoted/escaped sheet names (`'Q1 ''26'!$A$1`).
- Workbook-scoped and sheet-scoped named ranges with ASCII case-insensitive resolution (sheet scope shadows workbook scope).
- Reversible event-sourced `Command` delta type for undo/redo and future agent/CRDT integration.

## 2. Grid Bounds
- `MAX_ROWS = 1_048_576` (1-based: `1..=1_048_576`, 0-based internal: `0..1_048_576`).
- `MAX_COLS = 16_384` (1-based: `1..=16_384`, 0-based internal: `0..16_384`, column `16_384` = `XFD`).
- Column index conversion uses bijective base-26 uppercase ASCII (`1 -> A`, `26 -> Z`, `27 -> AA`, `702 -> ZZ`, `703 -> AAA`, `16384 -> XFD`).
- Column parsing is ASCII case-insensitive (`xfd == XFD == Xfd`).
- Out-of-bounds coordinates (`row == 0`, `row > MAX_ROWS`, `col == 0`, `col > MAX_COLS`, or column `XFE`) MUST return an explicit bounds error (`#REF!` at formula evaluation boundaries).
- Sparse storage MUST use fixed-size tiles (e.g., `64 x 64` or `128 x 64`) allocated lazily so an empty workbook allocates zero tiles and setting `XFD1048576` allocates exactly one tile.

## 3. Error Set (Exact 9 Codes)
1. `#NULL!`
2. `#DIV/0!`
3. `#VALUE!`
4. `#REF!`
5. `#NAME?`
6. `#NUM!`
7. `#N/A`
8. `#SPILL!`
9. `#CALC!`

Parsing error codes is ASCII case-insensitive (`#div/0!` normalizes to `#DIV/0!`). Unknown strings starting with `#` are NOT valid error codes.

## 4. `CellValue` Semantics
Variants:
- `Empty`
- `Number(f64)`
- `Text(String)`
- `Bool(bool)`
- `Error(CellError)`
- `Array { rows: usize, cols: usize, values: Vec<CellValue> }` (supports nested list/array values; rectangular invariants enforced)
- `Image(InlineImageRef)` (opaque metadata handle: `id`, `alt_text`, `width_px`, `height_px`, `mime_type`)

### IEEE-754 Number Normalization Rules
- `-0.0` MUST be normalized to `+0.0` on construction and arithmetic normalization.
- `NaN` MUST convert to `CellValue::Error(CellError::Num)` (never stored inside `Number`).
- `+Infinity` / `-Infinity` MUST convert to `CellValue::Error(CellError::Num)` (division-by-zero specifically emits `#DIV/0!` in the evaluator).
- Subnormal/denormalized finite numbers (`value.is_subnormal()`) MUST flush to `+0.0`.
- Display/input rounding helper MUST round finite numbers to **15 significant decimal digits** while preserving the raw `f64` (up to 17-digit round-trip) for XML persistence.

### Empty/Error Invariant
- Storing `CellValue::Empty` into a sparse tile removes the occupied entry (and drops the tile if it becomes completely empty).
- Error values are never coerced into `0`, `false`, or `""` by `engine-core`.

## 5. Date Serial Configuration
- Workbook tracks `date_system: DateSystem` (`Date1900` default, or `Date1904`).
- In `Date1900`, serial `1` = `1900-01-01` and legacy slot `60` = `1900-02-29` is preserved as valid serial `60`.
- In `Date1904`, serial `0` = `1904-01-01`.

## 6. Sheet Names & Escaping
- Sheet names are 1..=31 Unicode scalar values, non-empty, and MUST NOT contain `\ / ? * [ ] :`.
- Lookup is ASCII case-insensitive (`sheet1` matches `Sheet1`).
- Duplicate sheet names (ASCII case-insensitive) MUST be rejected.
- Formatting a sheet name for A1/R1C1 references wraps the name in single quotes `'...'` and doubles internal single quotes (`'` -> `''`) whenever the name contains spaces, punctuation, starts with a digit, matches a valid cell address (e.g., `A1`, `RC`, `R1C1`), matches boolean literals `TRUE`/`FALSE`, or is non-ASCII/quoted.
- Parsing a quoted sheet prefix unescapes `''` back to `'`.

## 7. A1 & R1C1 Addressing
### A1 Cell Reference
- Grammar: optional `[SheetName!]` or `[Sheet1:Sheet3!]`, optional `$` + ASCII letters (`A..=XFD`), optional `$` + digits (`1..=1048576`).
- Supports relative (`A1`), absolute (`$A$1`), column-absolute (`$A1`), row-absolute (`A$1`).
- Rejects leading zeros in row numbers (`A0`, `A01`).
- Range form `start:end` normalizes coordinate order (`B5:A2` -> canonical bounds `A2:B5`) while preserving anchor metadata when needed.
- Full-row (`1:5`, `$1:$5`) and full-column (`A:C`, `$A:$C`) references are supported.

### R1C1 Cell Reference
- Relative to a 1-based anchor `(origin_row, origin_col)`.
- `R<n>C<m>` = absolute row `n`, absolute col `m`.
- `R[<d>]C[<e>]` = relative offset from anchor (`d`, `e` signed integers; `R` or `C` alone means offset `0`).
- Mixed forms (`R1C[2]`, `R[-1]C3`) are supported.
- Resolved coordinates outside `1..=MAX_ROWS` or `1..=MAX_COLS` MUST return a bounds error (`#REF!`).

### 3D Sheet Ranges
- `Sheet1:Sheet3!A1:B2` selects all sheets inclusively between `Sheet1` and `Sheet3` in current workbook tab order (reversed order `Sheet3:Sheet1` resolves to the same sheet span `[Sheet1..=Sheet3]`).
- If either endpoint sheet does not exist, resolution fails with `#REF!`.

## 8. Named Ranges
- Names are ASCII case-insensitive, 1..=255 characters, must start with an ASCII letter, `_`, or `\`, and contain only letters, digits, `_`, `.`, or `\`.
- Names MUST NOT be valid cell addresses (`A1`, `XFD1048576`, `R1C1`, `C`, `R`) or boolean literals (`TRUE`, `FALSE`).
- Resolution order from an active sheet `S`:
  1. Sheet-scoped name defined on `S` (exact ASCII case-insensitive match).
  2. Workbook-scoped name (global).
  3. Otherwise unresolved (`#NAME?` at formula evaluation boundaries).

## 9. Event-Sourced Command Log
- `Command` represents atomic mutations (`SetCell`, `SetRange`, `AddSheet`, `RenameSheet`, `RemoveSheet`, `DefineName`, `RemoveName`, `Batch`).
- Applying a `Command` returns an inverse `Command` (delta) so Undo/Redo and transactional AI agent passes restore exact prior state.
- Core crate MUST have `#![forbid(unsafe_code)]` and zero UI crate dependencies.
