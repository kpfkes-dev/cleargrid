# ClearGrid UI Coverage Checklist (Clean-Room, v1.2.0)

Complete structural checklist of screens, ribbon tabs, dialogs, panels, and grid interactions based on public spreadsheet documentation (ECMA-376, ISO/IEC 26300, WCAG 2.x). No proprietary screenshots or assets used.

Legend: `[x]` implemented & verified | `[ ]` planned next

## 1. Top-Level Screens & Shell
- [x] Start Screen (`Home` / `New` / `Open` / `Options`, templates `Blank Workbook / Budget / Task Tracker / Schedule`, `Recent / Pinned`, search, `Pin`)
- [x] Main Window Shell (Title/QAT bar, Ribbon tabs, Ribbon strip, Formula bar, Grid, Sheet tabs, Status bar)
- [x] Light and Dark themes (`theme::Tokens`) with WCAG 2.x AA contrast tests (`>= 4.5:1` text, `>= 3.0:1` icons), white worksheet canvas in Dark mode, and light custom window/popup shadows with 1px `tokens.border`
- [x] Vector icon set (`icons.rs`) drawn in code with theme colors (zero external assets)
- [x] Full `i18n-locales` wiring across 9 languages (`en`, `de`, `fr`, `es`, `uk`, `ru`, `ar`, `ja`, `zh`) with key-parity tests and no hardcoded Cyrillic in UI code
- [x] Offscreen snapshot mode (`--snapshot <out.png>`)
- [x] Localhost JSON-lines control channel (`--control <port>`)

## 2. Title / Quick Access Bar
- [x] Single unified top bar (`AutoSave`, `Save`, `Undo`, `Redo`, workbook name, `Command Search (Ctrl+K)`, theme toggle, clickable `RISK <score>` badge)
- [x] Single row of ribbon tabs directly beneath the title bar (no duplicate menu bar)

## 3. Ribbon Tabs (11 Tabs, all checked by `RibbonOverflow` at 960px)
- [x] `File` (New, Open, Save, Start Screen)
- [x] `Home` (Clipboard + Format Painter, Font, Alignment + VAlign + Merge & Center, Number + `,` thousands, Styles, Cells, Editing)
- [x] `Insert` (PivotTable pane, Table, Chart Builder, Sparkline, Checkbox, Hyperlink, Header/Footer, Symbol, Function, Comment)
- [x] `Page Layout` (Orientation, Page Size, Margins, Print Area, Scale, Print Preview, Print Gridlines, Print Headers)
- [x] `Formulas` (Insert Function 505 fn, AutoSum, Name Manager, Trace Precedents/Dependents/Clear, X-Ray, Heatmap, Recalc, Show fx)
- [x] `Data` (From CSV, Sort A-Z, Sort Z-A, Filter, Text to Columns, Dedupe, Data Validation, Goal Seek/Solver, Group, Subtotal)
- [x] `Review` (Comments/Notes, PR Diff, Accept, Reject, Risk Audit, Protect Sheet)
- [x] `View` (Normal/Break/Layout, Gridlines, Headings, Formula Bar, Ruler, Freeze Panes split, Theme, Zoom +/-)
- [x] `Draw` (Select, freehand Pen ink overlay, Clear Ink)
- [x] `Automate` (Record actions toggle, Run Audit script, Command Console)
- [x] `Help` (Keyboard Shortcuts `F1`, Parity Summary, About ClearGrid)

## 4. Dialogs & Floating Windows
- [x] Format Cells dialog (`Ctrl+1`): Bold, Italic, Underline, Text Color, Fill Color, Borders, Alignment, Number Format (General / Number / Currency / Percent / Date / Text)
- [x] Find & Replace dialog (`Ctrl+F` / `Ctrl+H`): Query, Replacement, Match Case, Find Next, Replace, Replace All, live match count
- [x] Conditional Formatting rule editor dialog
- [x] Data Validation rule editor dialog
- [x] Two-pane `Options` modal backed by `settings-engine` (12 localized categories, theme, default font/size, calc mode, iterative, autosave, all 9 `i18n-locales` languages, plugin/VBA security)
- [x] Insert Function dialog (`Shift+F3` / `fx`): searchable catalog of all 505 `functions-core` functions, category tabs, syntax hint
- [x] Name Manager dialog: add/delete defined names
- [x] Goal Seek / Solver dialog (backed by `analytics-solver::goal_seek`)
- [x] Text to Columns dialog (delimiter selector + live 3-row preview)
- [x] Chart builder / properties dialog (live Bar / Line / Pie rendered via `egui::Painter`)
- [x] Print Preview / Page Setup dialog (orientation, paper size, margins, scale, header/footer, white page preview)
- [x] PivotTable field list side pane (auto-picks first numeric column, live Sum/Count/Avg, writes to first empty columns right of the used range)
- [x] Comment / Note editor dialog (amber corner indicator on grid)
- [x] Help / Shortcuts / Parity / About dialog (`F1`)

## 5. Bottom Drawers & Auditing Panels
- [x] X-Ray Formula Debugger drawer (`Ctrl+D`): formula, result, step-by-step evaluation, error origin highlight
- [x] Recalc Heatmap drawer (`formulas.heatmap`): top evaluated cells by duration, dependents, depth, eval count, volatile flag
- [x] Agent PR-Diff review drawer (`Ctrl+B`): changes list, conflicts, new errors, clickable `Accept` / `Reject` buttons, keyboard `[A]`/`[R]`/`[Esc]`
- [x] Risk Audit drawer (click `RISK` badge): score breakdown, finding severities, cells/locations

## 6. Interactive Grid, Density & Sheet Tabs
- [x] Dense desktop proportions: `DEFAULT_ROW_H = 20`, `DEFAULT_COL_W = 74`, `ROW_HEADER_W = 36`, proportional `12.0` formula bar font
- [x] Virtualized 1,048,576 x 16,384 grid with smooth scroll, thin visual vertical/horizontal scrollbars, and zoom (`50%-200%`)
- [x] Single-cell and multi-cell range drag / `Shift+Arrow` selection
- [x] Multi-cell range `home.copy` / `home.cut` / `home.paste` (TSV)
- [x] Real `data.sort_asc`, `data.sort_desc`, `data.dedupe`, and `formulas.heatmap` handlers (no silent `queued:*` fallback; unknown commands return `DispatchResult::UnknownCommand`)
- [x] Formula bar editing (`Enter` commits & moves down, `Esc` cancels) with `X` / `OK` / `fx` buttons
- [x] Per-cell visual styling rendering (`CellStyle`: bold, italic, underline, bg fill, fg color, borders, alignment, number format)
- [x] Command Search palette (`Ctrl+K`) with flat borderless rows and native OS font
- [x] Localized right-click cell mini-toolbar + vertical context menu
- [x] Column width & row height mouse drag resizing on headers
- [x] Fill handle (bottom-right square of active cell) drag-fill for numbers/text-numbers
- [x] Flat active sheet tab docked directly to the grid above, `+` add button, double-click inline rename
- [x] Status bar with live `Avg / Sum / Count` selection aggregates, `Normal / Break / Layout` view toggles, and zoom slider (`50%-200%`)
- [x] In-cell floating edit box (double-click / `F2`, `Enter`/`Tab`/`Esc`)
- [x] Freeze pane split rendering (pinned row 1 / column A divider)
- [x] Drag-and-drop file open from OS onto egui viewport
