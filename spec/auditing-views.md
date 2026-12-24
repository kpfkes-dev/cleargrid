# Spec: `auditing-views`

Clean-room specification for spreadsheet formula auditing, error checking flags, watch windows, view/freeze panes, and status bar aggregates.

## Clean-Room Sources
- Standard spreadsheet auditing semantics (dependency graph tracing, formula display toggle, background error flags, freeze panes, zoom bounds, selection aggregates).
- Zero proprietary source code, UI copy, or trademarks.
- `#![forbid(unsafe_code)]`, zero stubs, zero panics.

## Core Capabilities

1. **Precedents & Dependents (`DependencyAudit`)**
   - Stores directed edges `(dependent_cell -> precedent_cell)`.
   - `direct_precedents(cell)` / `direct_dependents(cell)`: sorted, deduplicated direct neighbors.
   - `all_precedents(cell)` / `all_dependents(cell)`: cycle-safe transitive BFS closure (excludes origin cell unless reachable through another node, actually always excludes origin cell to keep trace clean).

2. **Show Formulas (`display_cell_content`)**
   - If `show_formulas == true` and the cell has a formula string (non-empty), returns the raw formula text.
   - Otherwise returns the formatted/value display string.

3. **Watch Window (`WatchWindow`)**
   - Add/remove watched cell keys (`sheet!ref`).
   - Return ordered list of watched entries with current formula and evaluated value snapshots.

4. **Error & Lint Flags (`AuditFlag`, `check_cell_flags`)**
   - `FormulaError`: evaluated value is one of the 9 spreadsheet error codes (`#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`).
   - `NumberStoredAsText`: cell value is text that parses cleanly as a finite base-10 number (excluding empty/whitespace-only strings).
   - `UnlockedFormula`: formula cell is marked unlocked while sheet protection is enabled.
   - `OmittedAdjacentNumber`: optional lint flag helper when adjacent numeric cell exists (kept simple & deterministic via explicit context).

5. **Views & Freeze Panes (`FreezePane`, `clamp_zoom`, `CustomView`)**
   - `clamp_zoom(percent)`: clamps zoom percentage to `[10, 400]`.
   - `FreezePane { rows, cols }`: classifies any 1-indexed `(row, col)` cell into quadrant:
     - `TopLeft` (`row <= rows && col <= cols`)
     - `TopRight` (`row <= rows && col > cols`)
     - `BottomLeft` (`row > rows && col <= cols`)
     - `BottomRight` (`row > rows && col > cols`)
   - `CustomView`: named view state storing `zoom`, `show_formulas`, `freeze`, and `show_gridlines`.

6. **Status Bar Aggregates (`compute_status_aggregates`)**
   - Over a slice of `(kind, value)` entries (`empty`, `number`, `text`, `bool`, `error`):
     - `count`: number of non-empty entries (`number | text | bool | error`).
     - `numerical_count`: number of `number` entries.
     - `sum`, `average`, `min`, `max`: computed over finite `number` entries only (`None` if `numerical_count == 0`).
