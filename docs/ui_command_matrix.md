# ClearGrid Studio — UI-to-Engine Command Matrix

**Audit rule:** Zero stubs, zero `queued:*`, zero `TODO`, zero `console.log("clicked")`, zero `href="#"`, zero external CDN requests.
Every interactive control across the 16 Stitch screens maps to a real Tauri v2 IPC command and Rust engine handler in `crates/cleargrid-studio/src/studio_state.rs`.

**Summary:** `109 / 109` controls wired · `0` stubs · `0` dead controls.

| # | UI Control | Screen / Tab | Tauri IPC Command | Rust Handler (`studio_state.rs` / `main.rs`) | Observable Effect | Test Coverage |
|---|---|---|---|---|---|---|
| 1 | AutoSave pill switch | Title Bar | `dispatch_command("file.toggle_autosave")` | `settings.autosave` toggle | Toggles pill state & toast | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 2 | Save QAT icon | Title Bar | `dispatch_command("file.save")` | `save_path()` (`xlsx-io`) | Saves `.xlsx` / `.cgrid` via `rfd` | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 3 | Undo QAT icon | Title Bar | `dispatch_command("home.undo")` | `undo_stack.pop()` + `recalc_all()` | Restores prior workbook snapshot | `undo_redo_restores_cleared_cells` |
| 4 | Redo QAT icon | Title Bar | `dispatch_command("home.redo")` | `redo_stack.pop()` + `recalc_all()` | Reapplies undone snapshot | `undo_redo_restores_cleared_cells` |
| 5 | Search commands (Ctrl+K) | Title Bar | `list_commands` | `commands_list::command_catalog()` | Opens searchable command palette | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 6 | RISK N badge | Title Bar | `get_xray_report` | `build_xray_report()` (`risk_xray.rs`) | Opens X-Ray & Risk Audit drawer | `pivot_table_and_pr_diff_and_xray_work` |
| 7 | Theme toggle (Light/Dark) | Title Bar / View | `dispatch_command("view.theme")` | `ThemeMode::parse` + `settings.theme` | Switches Light/Dark CSS tokens | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 8 | File Backstage button | Tab Strip | UI -> Backstage overlay | `get_snapshot` | Opens full-screen File Backstage | `e2e_browser_verify` |
| 9 | Blank Workbook template | Backstage Home/New | `dispatch_command("file.new_blank")` | `create_from_template` | Replaces workbook with clean sheet | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 10 | Monthly Budget template | Backstage Home/New | `dispatch_command("file.new_budget")` | `create_from_template` | Loads budget workbook + chart | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 11 | Task Tracker template | Backstage Home/New | `dispatch_command("file.new_tracker")` | `create_from_template` | Loads tracker with checkboxes | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 12 | Project Schedule template | Backstage Home/New | `dispatch_command("file.new_schedule")` | `create_from_template` | Loads schedule with formulas | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 13 | Recent / Pinned toggle & search | Backstage Home | UI filter over `snapshot.recentFiles` | `get_snapshot` | Filters recent workbook rows | `e2e_browser_verify` |
| 14 | Pin/Unpin recent file | Backstage Home | `dispatch_command("file.pin_recent")` | `recent_files[i].pinned` toggle | Toggles pin flag & count | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 15 | Open / Browse | Backstage Open | `dispatch_command("file.open")` | `open_path()` (`xlsx-io` / `cgrid` / CSV) | Opens workbook from disk | `xlsx_round_trip_preserves_formulas_comments_cf_charts_and_freeze` |
| 16 | Export `.xlsx` | Backstage Export/Save As | `dispatch_command("file.export_xlsx")` | `save_path()` (`write_package`) | Writes lossless ECMA-376 `.xlsx` | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 17 | Export `.cgrid` | Backstage Export/Save As | `dispatch_command("file.export_cgrid")` | `save_path()` (`export_cgrid`) | Writes diff-friendly `.cgrid` | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 18 | Export `.csv` | Backstage Export/Save As | `dispatch_command("file.export_csv")` | `save_path()` (UTF-8 CSV) | Exports active sheet CSV | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 19 | Export `.tsv` | Backstage Export/Save As | `dispatch_command("file.export_tsv")` | `save_path()` (TSV) | Exports active sheet TSV | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 20 | Print / Page Setup | Backstage Print | `dispatch_command("file.print")` + `page.*` | `settings.page_*` + `window.print()` | Saves print config & prints | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 21 | Options 12 categories | Backstage Options | `dispatch_command("settings.save")` | `settings-engine` (`CalcMode`, `RefStyle`) | Updates all engine/UI settings | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 22 | Language selector (9 locales) | Backstage Options | `dispatch_command("settings.language")` | `i18n_locales::locale_by_code` | Switches locale & `dir=rtl` for `ar` | `all_9_locales_including_arabic_rtl_work` |
| 23 | Reset Options | Backstage Options | `dispatch_command("settings.reset")` | Restores default `SettingsDto` | Resets preferences | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 24 | Paste | Home / Clipboard | `dispatch_command("home.paste")` | `shift_formula_refs` + paste | Pastes with Excel ref shifting | `copy_shifts_refs_and_cut_preserves_refs` |
| 25 | Paste Values | Paste Special Modal | `dispatch_command("home.paste_values")` | Copies displayed values | Pastes values without formulas | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 26 | Paste Formulas | Paste Special Modal | `dispatch_command("home.paste_formulas")` | Copies shifted formulas | Pastes raw/shifted formulas | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 27 | Paste Formatting | Paste Special Modal | `dispatch_command("home.paste_format")` | Copies `CellMeta` | Pastes styles only | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 28 | Paste Transposed | Paste Special Modal | `dispatch_command("home.paste_transpose")` | Swaps `(dr, dc)` | Transposes pasted range | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 29 | Cut | Home / Context Menu | `dispatch_command("home.cut")` | Stores `clip_is_cut=true` | Cuts without shifting refs | `copy_shifts_refs_and_cut_preserves_refs` |
| 30 | Copy | Home / Context Menu | `dispatch_command("home.copy")` | Stores `clip_is_cut=false` | Copies selection to buffer | `copy_shifts_refs_and_cut_preserves_refs` |
| 31 | Format Painter | Home / Clipboard | `dispatch_command("home.format_painter")` | `format_painter` clone/apply | Copies & applies cell meta | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 32 | Font Family dropdown | Home / Font / Mini-TB | `dispatch_command("home.font_family")` | `CellMeta.font_family` | Changes font family on selection | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 33 | Font Size dropdown | Home / Font | `dispatch_command("home.font_size")` | `CellMeta.font_size` | Changes font size (6–72pt) | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 34 | Increase / Decrease Font | Home / Font | `home.font_inc` / `home.font_dec` | `CellMeta.font_size ± 1` | Increments/decrements size | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 35 | Bold / Italic / Underline / Strike | Home / Font / Mini-TB | `home.bold` / `italic` / `underline` / `strike` | Toggles flags on selection | Updates typography styles | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 36 | Borders button | Home / Font / Mini-TB | `dispatch_command("home.border")` | `CellMeta.border` | Applies CSS border preset | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 37 | Fill Color picker | Home / Font / Mini-TB | `dispatch_command("home.bg_color")` | `CellMeta.bg_color` | Paints cell background | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 38 | Font Color picker | Home / Font / Mini-TB | `dispatch_command("home.fg_color")` | `CellMeta.fg_color` | Changes cell text color | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 39 | Vertical Alignment (T/M/B) | Home / Alignment | `dispatch_command("home.align_v")` | `CellMeta.v_align` | Sets vertical alignment | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 40 | Horizontal Alignment (L/C/R) | Home / Alignment / Mini-TB | `dispatch_command("home.align_h")` | `CellMeta.h_align` | Sets horizontal alignment | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 41 | Wrap Text | Home / Alignment | `dispatch_command("home.wrap")` | `CellMeta.wrap` toggle | Wraps long cell content | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 42 | Merge & Center | Home / Alignment | `dispatch_command("home.merge")` | `extra.merged` toggle | Merges/unmerges selection | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 43 | Number Format dropdown | Home / Number | `dispatch_command("home.num_fmt")` | `CellMeta.num_fmt` | Formats numeric output | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 44 | Currency / Percent / Comma | Home / Number / Mini-TB | `home.currency` / `percent` / `comma` | `CellMeta.num_fmt` presets | Applies `$`, `%`, `,` masks | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 45 | Increase / Decrease Decimal | Home / Number | `home.dec_inc` / `home.dec_dec` | Updates decimal precision | Adjusts formatted decimals | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 46 | Conditional Formatting modal | Home / Styles | `home.cond_fmt_add` / `home.cond_fmt_clear` | `cond_rules` + `cond_bar_fraction` | Renders Data Bars / Icon Sets | `demo_workbook_evaluates_formulas_and_cond_formats` |
| 47 | Format as Table | Home / Styles | `dispatch_command("home.format_table")` | Styles header + filter range | Creates emerald table + filter | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 48 | Cell Styles | Home / Styles | `dispatch_command("home.cell_style")` | Applies named style preset | Styles selected cells | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 49 | Insert / Delete Row / Col | Home / Cells / Context | `home.insert_row` / `delete_row` / `insert_col` / `delete_col` | Shifts `raw_cells` & `meta` | Inserts/deletes & recalcs | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 50 | Format Cells Modal (6 tabs) | Home / Cells / Context / Ctrl+1 | `dispatch_command("home.apply_format")` | Updates format/font/align/border/fill | Live sample preview + apply | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 51 | AutoSum | Home / Formulas | `dispatch_command("home.autosum")` | Inserts `=SUM(range)` | Adds formula & recalculates | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 52 | Fill Down / Fill Right | Home / Editing | `home.fill_down` / `home.fill_right` | Copies & shifts formulas | Fills range downward/right | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 53 | Clear All / Contents / Formats | Home / Editing / Delete | `home.clear_all` / `clear_contents` / `clear_formats` | Removes cells/meta + recalcs | Clears selection undoably | `undo_redo_restores_cleared_cells` |
| 54 | Find & Replace modal | Home / Editing / Ctrl+F | `find_in_workbook` / `replace_in_workbook` | Full workbook search/replace | Highlights matches & replaces | `e2e_browser_verify` |
| 55 | AutoFit Column double-click | Column Header | `dispatch_command("home.autofit_col")` | Measures max cell text len | Resizes column width | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 56 | PivotTable Insert & Fields Pane | Insert / Data | `insert.pivot` / `data.pivot_config` / `data.pivot_toggle` | `rebuild_pivot_sheet()` | Builds/updates Pivot Summary | `pivot_table_and_pr_diff_and_xray_work` |
| 57 | Insert Table | Insert | `dispatch_command("insert.table")` | Header style + AutoFilter | Formats table & arrows | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 58 | Bar / Line / Pie Chart | Insert | `insert.chart_bar` / `chart_line` / `chart_pie` | Adds `ChartSpecInternal` | Renders draggable SVG chart | `demo_workbook_evaluates_formulas_and_cond_formats` |
| 59 | Drag / Delete Chart | Floating Chart Card | `insert.chart_move` / `insert.chart_delete` | Updates/removes chart | Moves or removes chart | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 60 | Sparkline | Insert | `dispatch_command("insert.sparkline")` | `CellMeta.sparkline_range` | Renders inline SVG sparkline | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 61 | Checkbox | Insert / Grid | `insert.checkbox` / `cell.toggle_checkbox` | `CellMeta.checkbox` + recalc | Toggles boolean cell value | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 62 | Hyperlink modal | Insert | `dispatch_command("insert.link")` | `CellMeta.hyperlink` | Inserts styled link on cell | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 63 | Symbol Picker modal | Insert | `dispatch_command("insert.symbol")` | Appends selected Unicode sym | Inserts symbol into active cell | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 64 | New Sheet (`+`) | Insert / Sheet Bar | `dispatch_command("insert.sheet")` | Appends new `SheetExtra` | Creates & activates sheet | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 65 | Draw Tool / Ink Color / Clear | Draw | `draw.tool` / `draw.color` / `draw.stroke_add` / `draw.clear` | Stores SVG polyline strokes | Freehand ink annotation | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 66 | Page Orientation / Size / Margins | Page Layout | `page.orientation` / `page.size` / `page.margins` | `settings.page_*` | Updates page setup state | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 67 | Print Area / Scale | Page Layout | `page.print_area` / `page.scale` | `settings.print_area` / `page_scale` | Sets print bounds & scale | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 68 | Insert Function modal (`fx`) | Formulas / Formula Bar | `search_functions` + `formulas.insert_fn` | `functions-core` (505 funcs) | Live search + inserts `=FN()` | `demo_workbook_evaluates_formulas_and_cond_formats` |
| 69 | Function Category shortcuts | Formulas | `search_functions(category)` | Filters `FUNCTION_CATALOG` | Opens `fx` modal filtered | `e2e_browser_verify` |
| 70 | Name Manager modal | Formulas | `formulas.define_name` / `formulas.delete_name` | `named_ranges` Vec | Adds/removes named ranges | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 71 | Trace Precedents / Dependents / Clear | Formulas | `formulas.trace_precedents` / `dependents` / `remove_arrows` | `extract_cell_refs` | Highlights traced cells | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 72 | X-Ray Debugger drawer | Formulas / Context / F9 | `get_xray_report` | `xray_trace_formula` + `evaluate_formula_steps` | Step-by-step formula trace | `pivot_table_and_pr_diff_and_xray_work` |
| 73 | Recalc Heatmap tab | Formulas / X-Ray | `dispatch_command("formulas.heatmap")` | `eval_us` profiler | Shows slowest & volatile cells | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 74 | Calculate Now / Show Formulas | Formulas | `formulas.recalc` / `formulas.show_formulas` | `recalc_all()` / display toggle | Recomputes or shows raw `=...` | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 75 | Import From CSV | Data | `dispatch_command("data.import_csv")` | `parse_delimited()` | Imports CSV/TSV into sheet | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 76 | Sort A→Z / Sort Z→A | Data / Context Menu | `data.sort_asc` / `data.sort_desc` | Sorts table rows numerically/alpha | Reorders rows & recalcs | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 77 | AutoFilter Toggle / Popover / Clear | Data / Grid Header | `data.filter_toggle` / `filter_apply` / `filter_clear` | `filter_hidden` + `hidden_rows` | Hides non-matching rows | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 78 | Text to Columns | Data | `dispatch_command("data.text_to_columns")` | Splits delimited cells | Expands across columns | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 79 | Remove Duplicates | Data | `dispatch_command("data.dedupe")` | Deduplicates table rows | Removes duplicate rows | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 80 | Goal Seek modal | Data | `dispatch_command("data.goal_seek")` | `analytics_solver::goal_seek` | Solves changing cell value | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 81 | Subtotal | Data | `dispatch_command("data.subtotal")` | Inserts `=SUM(...)` subtotal row | Adds bold total row | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 82 | Agent PR-Diff drawer | Review / Automate | `review.pr_accept_all` / `reject_all` / `accept_cell` / `reject_cell` / `pr_create_demo` | `agent-bridge` sandbox diffs | Applies/rejects PR cell diffs | `pivot_table_and_pr_diff_and_xray_work` |
| 83 | Risk Audit | Review | `dispatch_command("review.risk_audit")` | `audit_workbook_risk` | Computes risk score & findings | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 84 | Comment Add / Delete / Toggle | Review / Insert / Context | `review.comment_add` / `comment_delete` / `comments_toggle` | `CellMeta.comment` | Shows amber triangle & note | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 85 | Protect / Unprotect Sheet | Review | `dispatch_command("review.protect_toggle")` | `SheetExtra.protected` | Blocks edits when protected | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 86 | View Modes (Normal / Break / Layout) | View / Status Bar | `dispatch_command("view.mode")` | `settings.view_mode` | Switches active view mode | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 87 | Gridlines / Headings / Formula Bar / Ruler | View | `view.gridlines` / `headings` / `formula_bar` / `ruler` | `settings.show_*` toggles | Toggles grid chrome visibility | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 88 | Freeze Top Row / First Col / Selection / Unfreeze | View | `view.freeze_top_row` / `freeze_first_col` / `freeze_panes` / `unfreeze` | `freeze_rows` / `freeze_cols` | Renders blue freeze divider | `xlsx_round_trip_preserves_formulas_comments_cf_charts_and_freeze` |
| 89 | Zoom slider & 100% | View / Status Bar | `dispatch_command("view.zoom")` | `state.zoom` (50–200%) | Scales grid cells | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 90 | Automate Record / Replay / Clear | Automate | `automate.record_toggle` / `replay` / `clear` | `settings.recorded_steps` | Logs & replays commands | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 91 | Help / Shortcuts & About modal | Help | UI modal over `snapshot.fnCount` | `get_snapshot` | Shows shortcuts & clean-room info | `e2e_browser_verify` |
| 92 | Name Box jump | Formula Bar | `dispatch_command("cell.select")` | Parses A1 reference | Moves selection to cell | `e2e_browser_verify` |
| 93 | Formula Bar commit / cancel | Formula Bar | `dispatch_command("cell.set")` | Evaluates & stores formula | Updates cell & recalculates | `e2e_browser_verify` |
| 94 | Direct typing / F2 inline editor | Grid | `dispatch_command("cell.set")` | Commits on Enter/Tab/Blur | Cancels cleanly on Esc | `e2e_browser_verify` |
| 95 | Sheet Nav (`<` `>` `≡`) | Sheet Bar | `dispatch_command("sheet.select")` | Switches `active_sheet` | Navigates & lists all sheets | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 96 | Sheet Rename (double-click) | Sheet Bar | `dispatch_command("sheet.rename")` | Renames sheet & cache key | Updates tab name | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 97 | Sheet Delete / Move | Sheet API | `sheet.delete` / `sheet.move` | Updates `sheets_order` | Reorders/removes sheets | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 98 | Right-click Context Menu + Mini-TB | Grid | `home.*`, `data.*`, `review.*`, `formulas.*` | Dispatches live commands | Opens positioned menu | `e2e_browser_verify` |
| 99 | Calculation Mode | Formulas / Options | `dispatch_command("formulas.calc_mode")` | `CalcMode::from_xml` | Switches auto/manual recalc | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 100 | Header / Footer | Insert / Print | `dispatch_command("insert.header_footer")` | `settings.header_text/footer_text` | Persists print headers/footers | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 101 | Set Column Width / Row Height | Grid API | `home.set_col_width` / `home.set_row_height` | `col_widths` / `row_heights` | Resizes exact column/row | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 102 | Indent Increase / Decrease | Home / Alignment | `home.indent_inc` / `home.indent_dec` | `CellMeta.indent` | Adjusts indentation level | `all_catalog_commands_are_wired_with_zero_unknowns` |
| 103 | Unknown command guard | IPC Security | `dispatch_command(unknown)` | Strict `Err("Unknown command")` | Never returns `queued:*` | `unknown_command_errors_strictly` |
| 104 | Live Selection Stats | Status Bar | `snapshot.stats` | `compute_stats()` | Displays Avg / Count / Sum | `demo_workbook_evaluates_formulas_and_cond_formats` |
| 105 | Horizontal Scroll Sync | Sheet Bar | DOM `scrollLeft` sync | Pure CSS/JS scroll track | Mirrors grid horizontal scroll | `e2e_browser_verify` |
| 106 | Find Jump to Cell | Find Modal / X-Ray | `dispatch_command("cell.select")` | Cross-sheet jump | Selects finding or match | `e2e_browser_verify` |
| 107 | Contextual PivotTable Analyze Tab | Tab Strip | Visible when `pivot.open == true` | `snapshot.pivot.open` | Opens Pivot fields tab | `pivot_table_and_pr_diff_and_xray_work` |
| 108 | Workbook Stats link | Review | Backstage `info` page | `snapshot.sheets` summary | Shows sheet/formula/error counts | `e2e_browser_verify` |
| 109 | Brand App Icon & Wordmark | Title Bar / Exe / Taskbar | `icons/icon.ico` + `icons.js` | `tauri.conf.json` + `docs/assets/` | Renders original emerald squircle | `build_release` |
