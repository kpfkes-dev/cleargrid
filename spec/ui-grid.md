# Spec: `ui-grid`

Clean-room specification for the headless virtualized spreadsheet grid engine, selection model, formula bar state machine, autofill, Flash Fill, checkboxes, and Command Palette.

## Clean-Room Sources
- Public virtual-scroll viewport math, standard spreadsheet keyboard navigation (`F2`, `F4`, `Shift+Space`, `Ctrl+Space`), and pattern-based string/sequence completion.
- Zero proprietary source code, UI copy, icons, or trademarks.
- `#![forbid(unsafe_code)]`, zero stubs, zero Electron/Chromium dependencies.

## Scope & Honest Boundary
- This crate provides the **deterministic, zero-UI-dependency grid core** ready to drive a native GPU frontend (`wgpu` / `winit`).
- Native OS window creation, GPU text/glyph rasterization, IME, and HiDPI swapchain rendering are tracked separately as `[ ] gap: ui-grid-gpu-window`.

## Core Capabilities

1. **Virtualized Axis Layout (`AxisLayout`)**
   - Supports up to `1,048,576` rows or `16,384` columns with default size and sparse per-index overrides (including `0` for hidden tracks).
   - `visible_range(scroll_px, viewport_px)` returns `(first_1idx, last_1idx)` overlapping the viewport.
   - `hit_test(offset_px)` returns the 1-indexed track containing `offset_px` (skipping hidden tracks).
   - `offset_of(index_1idx)` returns pixel start coordinate.

2. **Selection Model (`Selection`)**
   - Stores `anchor: (row, col)` and `active: (row, col)`, clamped to `[1, 1_048_576] x [1, 16_384]`.
   - `bounds()` returns normalized `(min_row, min_col, max_row, max_col)`.
   - `select_entire_row(row)` (`Shift+Space`) and `select_entire_col(col)` (`Ctrl+Space`).

3. **Formula Bar & `F4` Cycle (`FormulaBar`, `cycle_ref_abs`)**
   - Modes: `Ready`, `Enter`, `Edit`, `Point`.
   - `cycle_ref_abs(token)`: cycles A1 reference absoluteness:
     - `A1` -> `$A$1` -> `A$1` -> `$A1` -> `A1`.
     - Preserves non-reference tokens unchanged.

4. **Autofill Series (`autofill_numeric`, `autofill_text_num`)**
   - Arithmetic linear step extrapolation from numeric samples (`[10, 20]`, count 3 -> `[30, 40, 50]`).
   - Trailing integer pattern extrapolation (`["Item 1", "Item 2"]`, count 2 -> `["Item 3", "Item 4"]`).

5. **Flash Fill (`flash_fill_infer_apply`)**
   - Infers basic deterministic transformation from `(example_in, example_out)` and applies to `target_in`:
     - Exact uppercase / lowercase transform.
     - First whitespace-delimited token.
     - Last whitespace-delimited token.
     - Common prefix/suffix extraction when `example_out` is a strict slice of `example_in`.

6. **Command Palette (`CommandRegistry`)**
   - Case-insensitive prefix-first, substring-second fuzzy search over ribbon command IDs and labels.

7. **Checkbox Cell Toggle (`toggle_checkbox`)**
   - Pure boolean toggle helper.
