# ClearGrid UI Coverage Checklist (Clean-Room, v1.1)

Complete structural checklist of screens, ribbon tabs, dialogs, panels, and grid interactions based on public spreadsheet documentation (ECMA-376, ISO/IEC 26300, WCAG 2.x). No proprietary screenshots or assets used.

Legend: `[x]` implemented & visually verified | `[ ]` planned next

## 1. Top-Level Screens & Shell
- [x] Start Screen (`Главная` / `Создать` / `Открыть` / `Параметры`, шаблоны `Пустая книга / Бюджет / Трекер задач / Календарь`, `Недавние / Избранное`, поиск, `Pin`)
- [x] Main Window Shell (Menu bar, Ribbon tabs, Ribbon strip, Formula bar, Grid, Sheet tabs, Status bar)
- [x] Light and Dark themes (`theme::Tokens`) with WCAG 2.x AA contrast tests (`>= 4.5:1` text, `>= 3.0:1` icons) and white worksheet canvas in Dark mode
- [x] Vector icon set (`icons.rs`) drawn in code with theme colors (zero external assets)
- [x] Offscreen snapshot mode (`--snapshot <out.png>`)
- [x] Localhost JSON-lines control channel (`--control <port>`)

## 2. Menu Bar & Quick Access
- [x] Quick Access `Save` icon button (`Ctrl+S`), `AutoSave` toggle, and `Command Search` palette (`Ctrl+K`)
- [x] `File` menu (Start Screen, New, Open, Save)
- [x] `Edit` menu (Undo, Redo, Find & Replace, Format Cells, Clear)
- [x] `Formulas` menu (Recalculate `F9`, X-Ray Trace `Ctrl+D`)
- [x] `Review` menu (Agent PR Diff `Ctrl+B`, Risk Audit)
- [x] `View` menu (Toggle Theme, Zoom In/Out/Reset)
- [x] Active filename & clickable `RISK <score>` badge

## 3. Ribbon Tabs (11 Tabs, all checked by `RibbonOverflow` at 960px)
- [x] `File` (New, Open, Save, Start Screen, Export `.cgrid`/`.xlsx` trigger)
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
- [x] Two-pane `Параметры` Options modal backed by `settings-engine` (12 categories, theme, default font/size, calc mode, iterative, autosave, locale, plugin/VBA security)
- [x] Insert Function dialog (`Shift+F3` / `fx`): searchable catalog of all 505 `functions-core` functions, category tabs, syntax hint
- [x] Name Manager dialog: add/delete defined names
- [x] Goal Seek / Solver dialog (backed by `analytics-solver::goal_seek`)
- [x] Text to Columns dialog (delimiter selector + live 3-row preview)
- [x] Chart builder / properties dialog (live Bar / Line / Pie rendered via `egui::Painter`)
- [x] Print Preview / Page Setup dialog (orientation, paper size, margins, scale, header/footer, white page preview)
- [x] PivotTable field list side pane (live Sum/Count/Avg + write to columns E:F)
- [x] Comment / Note editor dialog (amber corner indicator on grid)
- [x] Help / Shortcuts / Parity / About dialog (`F1`)

## 5. Bottom Drawers & Auditing Panels
- [x] X-Ray Formula Debugger drawer (`Ctrl+D`): formula, result, step-by-step evaluation, error origin highlight
- [x] Agent PR-Diff review drawer (`Ctrl+B`): changes list, conflicts, new errors, clickable `Accept` / `Reject` buttons, keyboard `[A]`/`[R]`/`[Esc]`
- [x] Risk Audit drawer (click `RISK` badge): score breakdown, finding severities, cells/locations

## 6. Interactive Grid & Sheet Tabs
- [x] Virtualized 1,048,576 × 16,384 grid with smooth scroll and zoom (`50%–200%`)
- [x] Single-cell selection & keyboard arrow navigation
- [x] Formula bar editing (`Enter` commits & moves down, `Esc` cancels) with `X` / `OK` / `fx` buttons
- [x] Per-cell visual styling rendering (`CellStyle`: bold, italic, underline, bg fill, fg color, borders, alignment, number format)
- [x] Command Search palette (`Ctrl+K`) — flat borderless rows, native OS font (`Segoe UI`)
- [x] Right-click cell mini-toolbar (`font`, `size`, `B/I`, `fill`, `text color`, `align`, `borders`, `%`, `000`) + full vertical context menu
- [x] Column width & row height mouse drag resizing on headers
- [x] Fill handle (bottom-right square of active cell) drag-fill for numbers/text-numbers
- [x] Sheet tabs bar with `+` button to add sheets
- [x] Sheet tab double-click inline rename
- [x] Status bar with live `Avg / Sum / Count` selection aggregates, `Normal / Break / Layout` view toggles, and zoom slider (`50%–200%`)
- [x] Multi-cell range drag selection & `Shift+Arrow` selection
- [x] In-cell floating edit box (double-click / `F2`, `Enter`/`Tab`/`Esc`)
- [x] Freeze pane split rendering (pinned row 1 / column A divider)
- [x] Clipboard OS integration (`Ctrl+C`/`Ctrl+X`/`Ctrl+V` with TSV)
- [x] Drag-and-drop file open from OS onto egui viewport
