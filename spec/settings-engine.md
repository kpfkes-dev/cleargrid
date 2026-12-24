# Specification: `settings-engine`

Status: Draft for `firewall` review
References: ECMA-376 Part 1 (§18.2.2 `calcPr`, §18.2.28 `workbookPr`), ClearGrid `parity-invariants.md`.

## 1. Purpose
`settings-engine` manages persistent application configuration (`AppSettings`), per-workbook calculation/display flags (`WorkbookSettings`), OOXML `calcPr`/`workbookPr` serialization and parsing, OS-native shortcut mapping (`Ctrl` on Windows/Linux ↔ `Cmd` on macOS), and autosave/crash-recovery policy. It has zero UI dependencies and `#![forbid(unsafe_code)]`.

## 2. Workbook Settings (`WorkbookSettings`)
- `calc_mode`: `Automatic` (default), `AutomaticExceptTables`, `Manual`.
- `iterative`: `bool` (default `false`), `max_iter`: `1..=32_767` (default `100`), `max_change`: `f64 > 0` (default `0.001`).
- `ref_style`: `A1` (default) or `R1C1`.
- `date_system`: `Date1900` (default) or `Date1904` (from `engine-core`).
- `precision_as_displayed`: `bool` (default `false`).
- Round-trips cleanly into ECMA-376 `<workbookPr date1904="..."/>` and `<calcPr calcMode="..." iterate="..." iterateCount="..." iterateDelta="..." refMode="..."/>`.

## 3. Application Settings (`AppSettings`)
- `locale`: string (default `"en"`).
- `theme`: `System` (default), `Light`, `Dark`.
- `default_font`: string (default `"Carlito"`).
- `default_font_size`: clamped to `6..=72` pt (default `11`).
- `default_sheet_count`: clamped to `1..=255` (default `1`).
- `autosave_enabled`: `bool` (default `true`).
- `autosave_interval_secs`: clamped to `10..=3600` (default `60`).
- Serializes/deserializes cleanly via deterministic `to_kv` / `from_kv` persistence (no external dependencies).

## 4. OS-Native Shortcut Mapping
- Preserves all muscle-memory parity actions (`EditCell = F2`, `ToggleAbsRef = F4`, `RecalcNow = F9`, `AutoSum = Alt+=`, `FillDown = Ctrl+D`, `FillRight = Ctrl+R`, `CreateTable = Ctrl+T`, `ToggleFilter = Ctrl+Shift+L`, `InsertDate = Ctrl+;`, `InsertTime = Ctrl+Shift+;`, `ToggleFormulas = Ctrl+~`, `SelectCol = Ctrl+Space`, `SelectRow = Shift+Space`, `CommandPalette = Ctrl+K`).
- Maps `Ctrl+` to `Cmd+` when targeting `Platform::MacOs`, keeping `Ctrl+` on `Platform::Windows` and `Platform::Linux`.
