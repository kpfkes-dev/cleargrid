#![forbid(unsafe_code)]

//! Unified ClearGrid command catalog & dispatcher shared by UI (`cleargrid-desktop`),
//! CLI (`cleargrid-cli`), and MCP/JSON-RPC (`agent-bridge`).

use std::fmt;

/// Ribbon / menu category owning a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandCategory {
    File,
    Home,
    Insert,
    PageLayout,
    Data,
    Formulas,
    Review,
    View,
    Draw,
    Automate,
    Help,
}

impl CommandCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Home => "home",
            Self::Insert => "insert",
            Self::PageLayout => "page",
            Self::Data => "data",
            Self::Formulas => "formulas",
            Self::Review => "review",
            Self::View => "view",
            Self::Draw => "draw",
            Self::Automate => "automate",
            Self::Help => "help",
        }
    }
}

impl fmt::Display for CommandCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Metadata describing one canonical command in the unified catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: &'static str,
    pub category: CommandCategory,
    pub label: &'static str,
    pub shortcut: &'static str,
    pub description: &'static str,
}

/// Canonical command catalog covering `file.*`, `home.*`, `insert.*`, `data.*`,
/// `formulas.*`, `review.*`, and `view.*`.
pub const COMMAND_CATALOG: &[CommandSpec] = &[
    // File
    CommandSpec { id: "file.new", category: CommandCategory::File, label: "New", shortcut: "Ctrl+N", description: "Create a blank workbook" },
    CommandSpec { id: "file.open", category: CommandCategory::File, label: "Open", shortcut: "Ctrl+O", description: "Open an .xlsx or .cgrid workbook" },
    CommandSpec { id: "file.save", category: CommandCategory::File, label: "Save", shortcut: "Ctrl+S", description: "Save the active workbook" },
    CommandSpec { id: "file.start", category: CommandCategory::File, label: "Start", shortcut: "", description: "Show the start screen" },
    CommandSpec { id: "file.autosave", category: CommandCategory::File, label: "AutoSave", shortcut: "", description: "Toggle automatic workbook saving" },
    CommandSpec { id: "file.search", category: CommandCategory::File, label: "Command Search", shortcut: "Ctrl+K", description: "Open unified command search palette" },
    // Home
    CommandSpec { id: "home.undo", category: CommandCategory::Home, label: "Undo", shortcut: "Ctrl+Z", description: "Undo last edit" },
    CommandSpec { id: "home.redo", category: CommandCategory::Home, label: "Redo", shortcut: "Ctrl+Y", description: "Redo last undone edit" },
    CommandSpec { id: "home.cut", category: CommandCategory::Home, label: "Cut", shortcut: "Ctrl+X", description: "Cut selected cells" },
    CommandSpec { id: "home.copy", category: CommandCategory::Home, label: "Copy", shortcut: "Ctrl+C", description: "Copy selected cells" },
    CommandSpec { id: "home.paste", category: CommandCategory::Home, label: "Paste", shortcut: "Ctrl+V", description: "Paste clipboard into selection" },
    CommandSpec { id: "home.format_painter", category: CommandCategory::Home, label: "Format Painter", shortcut: "", description: "Copy active cell style to next clicked cell" },
    CommandSpec { id: "home.merge_center", category: CommandCategory::Home, label: "Merge & Center", shortcut: "", description: "Toggle merge and center on active selection" },
    CommandSpec { id: "home.cond_format", category: CommandCategory::Home, label: "Conditional Formatting", shortcut: "", description: "Open conditional formatting rules dialog" },
    CommandSpec { id: "home.cell_style", category: CommandCategory::Home, label: "Cell Style", shortcut: "", description: "Cycle cell visual style preset" },
    CommandSpec { id: "home.table_style", category: CommandCategory::Home, label: "Format as Table", shortcut: "Ctrl+T", description: "Apply structured table styling to selection" },
    CommandSpec { id: "home.bold", category: CommandCategory::Home, label: "Bold", shortcut: "Ctrl+B", description: "Toggle bold formatting" },
    CommandSpec { id: "home.italic", category: CommandCategory::Home, label: "Italic", shortcut: "Ctrl+I", description: "Toggle italic formatting" },
    CommandSpec { id: "home.underline", category: CommandCategory::Home, label: "Underline", shortcut: "Ctrl+U", description: "Toggle underline formatting" },
    CommandSpec { id: "home.format_cells", category: CommandCategory::Home, label: "Format Cells", shortcut: "Ctrl+1", description: "Open Format Cells dialog" },
    CommandSpec { id: "home.find", category: CommandCategory::Home, label: "Find", shortcut: "Ctrl+F", description: "Open Find dialog" },
    CommandSpec { id: "home.replace", category: CommandCategory::Home, label: "Replace", shortcut: "Ctrl+H", description: "Open Find & Replace dialog" },
    CommandSpec { id: "home.insert_row", category: CommandCategory::Home, label: "Insert Row", shortcut: "", description: "Insert a blank row above selection" },
    CommandSpec { id: "home.delete_row", category: CommandCategory::Home, label: "Delete Row", shortcut: "", description: "Delete the active row" },
    CommandSpec { id: "home.clear", category: CommandCategory::Home, label: "Clear", shortcut: "Del", description: "Clear contents of selection" },
    CommandSpec { id: "home.autosum", category: CommandCategory::Home, label: "AutoSum", shortcut: "Alt+=", description: "Insert SUM formula for adjacent range" },
    CommandSpec { id: "home.sheet_add", category: CommandCategory::Home, label: "Add Sheet", shortcut: "", description: "Append a new worksheet" },
    // Insert
    CommandSpec { id: "insert.table", category: CommandCategory::Insert, label: "Table", shortcut: "Ctrl+T", description: "Convert selection to a structured table" },
    CommandSpec { id: "insert.chart", category: CommandCategory::Insert, label: "Chart", shortcut: "", description: "Insert a chart from selection" },
    CommandSpec { id: "insert.pivot", category: CommandCategory::Insert, label: "Pivot", shortcut: "", description: "Create a pivot summary" },
    CommandSpec { id: "insert.function", category: CommandCategory::Insert, label: "Function", shortcut: "Shift+F3", description: "Insert a formula function" },
    CommandSpec { id: "insert.comment", category: CommandCategory::Insert, label: "Comment", shortcut: "Shift+F2", description: "Add note/comment to active cell" },
    CommandSpec { id: "insert.sparkline", category: CommandCategory::Insert, label: "Sparkline", shortcut: "", description: "Insert inline sparkline from selection" },
    CommandSpec { id: "insert.checkbox", category: CommandCategory::Insert, label: "Checkbox", shortcut: "", description: "Toggle interactive checkbox in active cell" },
    CommandSpec { id: "insert.link", category: CommandCategory::Insert, label: "Link", shortcut: "Ctrl+L", description: "Attach hyperlink style/URL to active cell" },
    CommandSpec { id: "insert.header_footer", category: CommandCategory::Insert, label: "Header/Footer", shortcut: "", description: "Configure print header and footer text" },
    CommandSpec { id: "insert.symbol", category: CommandCategory::Insert, label: "Symbol", shortcut: "", description: "Insert common math/currency symbol into active cell" },
    // Page Layout
    CommandSpec { id: "page.orientation", category: CommandCategory::PageLayout, label: "Orientation", shortcut: "", description: "Toggle portrait/landscape print orientation" },
    CommandSpec { id: "page.size", category: CommandCategory::PageLayout, label: "Page Size", shortcut: "", description: "Cycle print page size (A4/Letter)" },
    CommandSpec { id: "page.margins", category: CommandCategory::PageLayout, label: "Margins", shortcut: "", description: "Cycle print margins (Normal/Narrow/Wide)" },
    CommandSpec { id: "page.print_area", category: CommandCategory::PageLayout, label: "Print Area", shortcut: "", description: "Set or clear print area from selection" },
    CommandSpec { id: "page.scale", category: CommandCategory::PageLayout, label: "Scale", shortcut: "", description: "Cycle print scaling (100/85/75%)" },
    CommandSpec { id: "page.setup", category: CommandCategory::PageLayout, label: "Print Preview", shortcut: "Ctrl+P", description: "Open Print Preview & Page Setup dialog" },
    CommandSpec { id: "page.print_grid", category: CommandCategory::PageLayout, label: "Print Grid", shortcut: "", description: "Toggle printing gridlines" },
    CommandSpec { id: "page.print_headers", category: CommandCategory::PageLayout, label: "Print Heads", shortcut: "", description: "Toggle printing row/column headers" },
    // Data
    CommandSpec { id: "data.from_csv", category: CommandCategory::Data, label: "From CSV", shortcut: "", description: "Import rows from a CSV/TSV file" },
    CommandSpec { id: "data.sort_asc", category: CommandCategory::Data, label: "Sort A-Z", shortcut: "", description: "Sort selection ascending" },
    CommandSpec { id: "data.sort_desc", category: CommandCategory::Data, label: "Sort Z-A", shortcut: "", description: "Sort selection descending" },
    CommandSpec { id: "data.filter", category: CommandCategory::Data, label: "Filter", shortcut: "Ctrl+Shift+L", description: "Toggle AutoFilter on header row" },
    CommandSpec { id: "data.text_to_cols", category: CommandCategory::Data, label: "Text to Cols", shortcut: "", description: "Split active column into multiple columns by delimiter" },
    CommandSpec { id: "data.validation", category: CommandCategory::Data, label: "Validate", shortcut: "", description: "Configure data validation rules" },
    CommandSpec { id: "data.dedupe", category: CommandCategory::Data, label: "Dedupe", shortcut: "", description: "Remove duplicate rows" },
    CommandSpec { id: "data.goal_seek", category: CommandCategory::Data, label: "Goal Seek", shortcut: "", description: "Run Goal Seek / Solver dialog" },
    CommandSpec { id: "data.group", category: CommandCategory::Data, label: "Group", shortcut: "", description: "Group selected rows with outline bracket" },
    CommandSpec { id: "data.subtotal", category: CommandCategory::Data, label: "Subtotal", shortcut: "", description: "Insert SUM subtotal row below selection" },
    // Formulas
    CommandSpec { id: "formulas.insert_fn", category: CommandCategory::Formulas, label: "Insert Function", shortcut: "Shift+F3", description: "Open searchable catalog of 500+ functions" },
    CommandSpec { id: "formulas.name_manager", category: CommandCategory::Formulas, label: "Name Manager", shortcut: "Ctrl+F3", description: "Create, edit, and delete defined names" },
    CommandSpec { id: "formulas.trace_precedents", category: CommandCategory::Formulas, label: "Precedents", shortcut: "", description: "Highlight cells referenced by active formula" },
    CommandSpec { id: "formulas.trace_dependents", category: CommandCategory::Formulas, label: "Dependents", shortcut: "", description: "Highlight cells that depend on active cell" },
    CommandSpec { id: "formulas.trace_clear", category: CommandCategory::Formulas, label: "Clear Trace", shortcut: "", description: "Remove precedent/dependent highlights" },
    CommandSpec { id: "formulas.recalc", category: CommandCategory::Formulas, label: "Recalc", shortcut: "F9", description: "Recalculate workbook formulas" },
    CommandSpec { id: "formulas.xray", category: CommandCategory::Formulas, label: "X-Ray", shortcut: "Ctrl+D", description: "Toggle X-Ray formula trace drawer" },
    CommandSpec { id: "formulas.heatmap", category: CommandCategory::Formulas, label: "Heatmap", shortcut: "", description: "Show recalculation cost heatmap" },
    CommandSpec { id: "formulas.show", category: CommandCategory::Formulas, label: "Show fx", shortcut: "Ctrl+~", description: "Toggle displaying formulas in cells" },
    // Review
    CommandSpec { id: "review.pr_diff", category: CommandCategory::Review, label: "PR Diff", shortcut: "Ctrl+Shift+B", description: "Toggle Agent Sandbox PR-diff drawer" },
    CommandSpec { id: "review.accept", category: CommandCategory::Review, label: "Accept", shortcut: "", description: "Accept active agent sandbox branch" },
    CommandSpec { id: "review.reject", category: CommandCategory::Review, label: "Reject", shortcut: "", description: "Reject active agent sandbox branch" },
    CommandSpec { id: "review.risk", category: CommandCategory::Review, label: "Risk Audit", shortcut: "", description: "Run workbook risk audit" },
    CommandSpec { id: "review.protect", category: CommandCategory::Review, label: "Protect", shortcut: "", description: "Toggle sheet protection" },
    // View
    CommandSpec { id: "view.theme_toggle", category: CommandCategory::View, label: "Theme", shortcut: "", description: "Switch between Light and Dark themes" },
    CommandSpec { id: "view.zoom_in", category: CommandCategory::View, label: "Zoom +", shortcut: "Ctrl+=", description: "Increase grid zoom by 10%" },
    CommandSpec { id: "view.zoom_out", category: CommandCategory::View, label: "Zoom -", shortcut: "Ctrl+-", description: "Decrease grid zoom by 10%" },
    CommandSpec { id: "view.zoom_reset", category: CommandCategory::View, label: "100%", shortcut: "Ctrl+0", description: "Reset zoom to 100%" },
    CommandSpec { id: "view.gridlines", category: CommandCategory::View, label: "Gridlines", shortcut: "", description: "Toggle worksheet gridlines" },
    CommandSpec { id: "view.headers", category: CommandCategory::View, label: "Headers", shortcut: "", description: "Toggle row and column headers" },
    CommandSpec { id: "view.formula_bar", category: CommandCategory::View, label: "Formula Bar", shortcut: "", description: "Toggle formula bar visibility" },
    CommandSpec { id: "view.ruler", category: CommandCategory::View, label: "Ruler", shortcut: "", description: "Toggle page layout ruler" },
    CommandSpec { id: "view.freeze", category: CommandCategory::View, label: "Freeze", shortcut: "", description: "Freeze top row and first column" },
    // Draw
    CommandSpec { id: "draw.pen", category: CommandCategory::Draw, label: "Pen", shortcut: "", description: "Toggle freehand ink drawing pen" },
    CommandSpec { id: "draw.eraser", category: CommandCategory::Draw, label: "Eraser", shortcut: "", description: "Clear ink annotations on sheet" },
    CommandSpec { id: "draw.select", category: CommandCategory::Draw, label: "Select", shortcut: "", description: "Exit drawing mode back to cell selection" },
    // Automate
    CommandSpec { id: "automate.record", category: CommandCategory::Automate, label: "Record", shortcut: "", description: "Toggle recording session actions" },
    CommandSpec { id: "automate.run_script", category: CommandCategory::Automate, label: "Run Script", shortcut: "", description: "Recalculate and audit workbook via automation" },
    CommandSpec { id: "automate.open_console", category: CommandCategory::Automate, label: "Command Log", shortcut: "", description: "Open agent/command search palette" },
    // Help
    CommandSpec { id: "help.shortcuts", category: CommandCategory::Help, label: "Shortcuts", shortcut: "F1", description: "Show keyboard shortcuts reference" },
    CommandSpec { id: "help.parity", category: CommandCategory::Help, label: "Parity Info", shortcut: "", description: "Show ECMA-376 function parity summary" },
    CommandSpec { id: "help.about", category: CommandCategory::Help, label: "About", shortcut: "", description: "About ClearGrid native spreadsheet engine" },
    CommandSpec { id: "view.mode_normal", category: CommandCategory::View, label: "Normal View", shortcut: "", description: "Switch to Normal worksheet view" },
    CommandSpec { id: "view.mode_break", category: CommandCategory::View, label: "Page Break", shortcut: "", description: "Switch to Page Break preview" },
    CommandSpec { id: "view.mode_layout", category: CommandCategory::View, label: "Page Layout", shortcut: "", description: "Switch to Page Layout view" },
];

/// Result of dispatching a unified command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchResult {
    Ok(String),
    UnknownCommand(String),
    Error(String),
}

impl DispatchResult {
    pub fn to_json(&self) -> String {
        match self {
            Self::Ok(msg) => format!("{{\"ok\":true,\"message\":\"{}\"}}", esc_json(msg)),
            Self::UnknownCommand(id) => format!(
                "{{\"ok\":false,\"error\":\"UNKNOWN_COMMAND\",\"id\":\"{}\"}}",
                esc_json(id)
            ),
            Self::Error(msg) => {
                format!("{{\"ok\":false,\"error\":\"{}\"}}", esc_json(msg))
            }
        }
    }
}

/// Target implemented by UI, CLI, and MCP hosts to execute catalog commands.
pub trait CommandHandler {
    fn execute(&mut self, id: &str, arg: &str) -> DispatchResult;
}

/// Returns all canonical commands.
pub const fn all_commands() -> &'static [CommandSpec] {
    COMMAND_CATALOG
}

/// Looks up a command specification by its canonical ID (case-sensitive).
pub fn lookup_command(id: &str) -> Option<&'static CommandSpec> {
    COMMAND_CATALOG.iter().find(|c| c.id == id)
}

/// Lists commands belonging to one category.
pub fn commands_in(category: CommandCategory) -> Vec<&'static CommandSpec> {
    COMMAND_CATALOG
        .iter()
        .filter(|c| c.category == category)
        .collect()
}

/// Dispatches a command ID through the catalog guard to `handler`.
/// Rejects unknown IDs consistently across UI, CLI, and MCP.
pub fn dispatch_command<H: CommandHandler>(handler: &mut H, id: &str, arg: &str) -> DispatchResult {
    if lookup_command(id).is_none() {
        return DispatchResult::UnknownCommand(id.to_owned());
    }
    handler.execute(id, arg)
}

/// Serializes the full command catalog as JSON.
pub fn catalog_to_json() -> String {
    let items: Vec<String> = COMMAND_CATALOG
        .iter()
        .map(|c| {
            format!(
                "{{\"id\":\"{}\",\"category\":\"{}\",\"label\":\"{}\",\"shortcut\":\"{}\",\"description\":\"{}\"}}",
                esc_json(c.id),
                c.category.as_str(),
                esc_json(c.label),
                esc_json(c.shortcut),
                esc_json(c.description),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn esc_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_ids_are_unique_and_prefixed() {
        let mut seen = BTreeSet::new();
        for c in COMMAND_CATALOG {
            assert!(
                seen.insert(c.id),
                "duplicate command id: {}",
                c.id
            );
            let prefix = format!("{}.", c.category.as_str());
            assert!(
                c.id.starts_with(&prefix),
                "command {} must start with {prefix}",
                c.id
            );
            assert!(!c.label.is_empty());
        }
        assert!(commands_in(CommandCategory::Home).len() >= 5);
        assert!(commands_in(CommandCategory::Insert).len() >= 3);
        assert!(commands_in(CommandCategory::Data).len() >= 3);
        assert!(commands_in(CommandCategory::Formulas).len() >= 3);
        assert!(commands_in(CommandCategory::Review).len() >= 3);
        assert!(commands_in(CommandCategory::View).len() >= 3);
    }

    struct DummyHandler;
    impl CommandHandler for DummyHandler {
        fn execute(&mut self, id: &str, arg: &str) -> DispatchResult {
            DispatchResult::Ok(format!("{id}:{arg}"))
        }
    }

    #[test]
    fn dispatcher_rejects_unknown_and_forwards_known() {
        let mut h = DummyHandler;
        assert_eq!(
            dispatch_command(&mut h, "home.autosum", "B2:B10"),
            DispatchResult::Ok("home.autosum:B2:B10".to_owned())
        );
        assert_eq!(
            dispatch_command(&mut h, "home.nonexistent", ""),
            DispatchResult::UnknownCommand("home.nonexistent".to_owned())
        );
    }
}
