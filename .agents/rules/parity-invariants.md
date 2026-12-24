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
