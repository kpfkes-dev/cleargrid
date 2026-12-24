#![forbid(unsafe_code)]

//! Headless model backing `cleargrid-desktop`: integrates `Workbook`, `CommandHistory`,
//! `CalcEngine`, `UdfRegistry`, `CoreFunctions`, `audit_workbook_risk`, `xray_trace_formula`,
//! `BridgeSession` PR diffs, and `.xlsx`/`.cgrid` file I/O.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use agent_bridge::{BridgeSession, PermissionMode, SandboxPolicy, UdfRegistry};
use auditing_views::{audit_workbook_risk, xray_trace_formula, RiskReport, RiskSheetInput};
use calc_graph::{CalcConfig, CalcEngine, CellKey, FunctionHandler};
use engine_core::{
    col_index_to_label, CellCoord, CellValue, Command, CommandHistory, DateSystem, Workbook,
};
use functions_core::{eval_with_core_functions, CoreFunctions};
use xlsx_io::{export_cgrid, import_cgrid, read_package, write_package, PackageKind, SheetModel, WorkbookPackage, ZipLimits};

struct CombinedHandler {
    core: CoreFunctions,
    udfs: UdfRegistry,
}

impl FunctionHandler for CombinedHandler {
    fn call(&self, name: &str, args: &[CellValue]) -> Option<CellValue> {
        self.udfs
            .call(name, args)
            .or_else(|| self.core.call(name, args))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    None,
    XRay,
    PrDiff,
}

#[derive(Debug, Clone)]
pub struct RecentEntry {
    pub name: String,
    pub path: PathBuf,
    pub subtitle: String,
}

pub struct DesktopModel {
    pub workbook: Workbook,
    pub history: CommandHistory,
    pub calc: CalcEngine,
    handler: CombinedHandler,
    pub bridge: BridgeSession,
    pub sheet_idx: usize,
    pub sheet_name: String,
    pub sheet_names: Vec<String>,
    pub active_file: Option<PathBuf>,
    pub recent_files: Vec<RecentEntry>,
    pub risk_report: RiskReport,
    pub raw_cells: BTreeMap<(u32, u32), String>,
    pub status_msg: String,
    pub panel_kind: PanelKind,
    pub panel_title: String,
    pub panel_lines: Vec<String>,
    pub active_branch: Option<String>,
}

impl DesktopModel {
    pub fn new() -> Self {
        let mut workbook = Workbook::new(DateSystem::Date1900);
        let sheet_name = "Sheet1".to_owned();
        let sheet_idx = workbook.add_sheet(&sheet_name).expect("add Sheet1");
        let mut calc = CalcEngine::new(CalcConfig::default());
        let _ = calc.add_sheet(&sheet_name);

        let mut udfs = UdfRegistry::new(SandboxPolicy::default());
        let _ = udfs.register_native("CG_PING", |_| CellValue::Text("pong".to_owned()));

        let mut model = Self {
            workbook,
            history: CommandHistory::new(),
            calc,
            handler: CombinedHandler {
                core: CoreFunctions,
                udfs,
            },
            bridge: BridgeSession::new(),
            sheet_idx,
            sheet_name: sheet_name.clone(),
            sheet_names: vec![sheet_name],
            active_file: None,
            recent_files: Vec::new(),
            risk_report: audit_workbook_risk(&[]),
            raw_cells: BTreeMap::new(),
            status_msg: "Ready".to_owned(),
            panel_kind: PanelKind::None,
            panel_title: String::new(),
            panel_lines: Vec::new(),
            active_branch: None,
        };

        let seed: &[(u32, u32, &str)] = &[
            (1, 1, "ClearGrid"),
            (1, 2, "Native Rust"),
            (1, 3, "Status"),
            (2, 1, "Rows"),
            (2, 2, "1048576"),
            (2, 3, "Virtualized"),
            (3, 1, "Cols"),
            (3, 2, "16384"),
            (3, 3, "Virtualized"),
            (4, 1, "Demo Formula"),
            (4, 2, "=SUM(10,20,30)"),
            (4, 3, "=ROUND(3.14159,2)"),
        ];
        for &(r, c, raw) in seed {
            model.apply_raw_no_history(r, c, raw);
        }
        model.recalculate_and_audit();
        model
    }

    pub fn reset_blank(&mut self) {
        let mut fresh = Self::new();
        fresh.recent_files = self.recent_files.clone();
        fresh.status_msg = "New workbook".to_owned();
        *self = fresh;
    }

    pub fn add_sheet(&mut self) {
        let n = self.sheet_names.len() + 1;
        let name = format!("Sheet{n}");
        if let Ok(idx) = self.workbook.add_sheet(&name) {
            let _ = self.calc.add_sheet(&name);
            self.sheet_names.push(name.clone());
            self.sheet_idx = idx;
            self.sheet_name = name;
            self.status_msg = format!("Added {}", self.sheet_name);
        }
    }

    pub fn select_sheet(&mut self, idx: usize) {
        if let Some(name) = self.sheet_names.get(idx).cloned() {
            self.sheet_idx = idx;
            self.sheet_name = name;
            self.status_msg = format!("Sheet: {}", self.sheet_name);
        }
    }

    pub fn selection_stats(&self, r0: u32, c0: u32, r1: u32, c1: u32) -> (usize, usize, f64) {
        let mut count = 0usize;
        let mut num_count = 0usize;
        let mut sum = 0.0f64;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if let Some(raw) = self.raw_cells.get(&(r, c)) {
                    if !raw.is_empty() {
                        count += 1;
                        let disp = self.display_of(r, c);
                        if let Ok(n) = disp.parse::<f64>() {
                            if n.is_finite() {
                                sum += n;
                                num_count += 1;
                            }
                        }
                    }
                }
            }
        }
        (count, num_count, sum)
    }

    pub fn record_recent(&mut self, path: &Path) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workbook")
            .to_owned();
        let subtitle = path
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .to_owned();
        self.recent_files.retain(|e| e.path != path);
        self.recent_files.insert(
            0,
            RecentEntry {
                name,
                path: path.to_path_buf(),
                subtitle,
            },
        );
        self.recent_files.truncate(8);
    }

    fn key(&self, r: u32, c: u32) -> CellKey {
        CellKey::new(self.sheet_idx, CellCoord::new(r, c).expect("valid coord"))
    }

    fn parse_literal(raw: &str) -> CellValue {
        if raw.is_empty() {
            CellValue::Empty
        } else if let Ok(n) = raw.trim().parse::<f64>() {
            CellValue::number(n)
        } else if raw.eq_ignore_ascii_case("TRUE") {
            CellValue::Bool(true)
        } else if raw.eq_ignore_ascii_case("FALSE") {
            CellValue::Bool(false)
        } else {
            CellValue::Text(raw.to_owned())
        }
    }

    fn apply_raw_no_history(&mut self, r: u32, c: u32, raw: &str) {
        let coord = CellCoord::new(r, c).expect("valid coord");
        let k = self.key(r, c);
        if raw.is_empty() {
            self.raw_cells.remove(&(r, c));
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, CellValue::Empty);
            }
            self.calc.set_value(k, CellValue::Empty);
        } else if raw.starts_with('=') {
            self.raw_cells.insert((r, c), raw.to_owned());
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, CellValue::Text(raw.to_owned()));
            }
            let _ = self.calc.set_formula(k, raw);
        } else {
            let val = Self::parse_literal(raw);
            self.raw_cells.insert((r, c), raw.to_owned());
            if let Some(sh) = self.workbook.sheet_mut(self.sheet_idx) {
                sh.set(coord, val.clone());
            }
            self.calc.set_value(k, val);
        }
    }

    pub fn set_cell_raw(&mut self, r: u32, c: u32, raw: &str) {
        let coord = CellCoord::new(r, c).expect("valid coord");
        let val = if raw.is_empty() {
            CellValue::Empty
        } else if raw.starts_with('=') {
            CellValue::Text(raw.to_owned())
        } else {
            Self::parse_literal(raw)
        };
        let cmd = Command::SetCell {
            sheet: self.sheet_idx,
            coord,
            value: val,
        };
        let _ = self.history.commit(&mut self.workbook, cmd, "edit cell", "user");
        self.apply_raw_no_history(r, c, raw);
        self.recalculate_and_audit();
    }

    pub fn undo(&mut self) {
        match self.history.undo(&mut self.workbook) {
            Ok(Some(_)) => {
                self.sync_calc_from_workbook();
                self.status_msg = format!("Undo -> #{}", self.history.head().0);
            }
            Ok(None) => self.status_msg = "Nothing to undo".to_owned(),
            Err(e) => self.status_msg = format!("Undo err: {e}"),
        }
    }

    pub fn redo(&mut self) {
        match self.history.redo_latest(&mut self.workbook) {
            Ok(Some(_)) => {
                self.sync_calc_from_workbook();
                self.status_msg = format!("Redo -> #{}", self.history.head().0);
            }
            Ok(None) => self.status_msg = "Nothing to redo".to_owned(),
            Err(e) => self.status_msg = format!("Redo err: {e}"),
        }
    }

    fn sync_calc_from_workbook(&mut self) {
        let prev_keys: Vec<(u32, u32)> = self.raw_cells.keys().copied().collect();
        for (r, c) in prev_keys {
            let coord = CellCoord::new(r, c).expect("valid coord");
            let v = self
                .workbook
                .sheet(self.sheet_idx)
                .map(|s| s.get(coord))
                .unwrap_or(CellValue::Empty);
            let raw = match v {
                CellValue::Empty => String::new(),
                CellValue::Text(s) => s,
                CellValue::Number(n) => format_num(n),
                CellValue::Bool(true) => "TRUE".to_owned(),
                CellValue::Bool(false) => "FALSE".to_owned(),
                CellValue::Error(e) => e.as_str().to_owned(),
                _ => String::new(),
            };
            self.apply_raw_no_history(r, c, &raw);
        }
        self.recalculate_and_audit();
    }

    pub fn recalculate_and_audit(&mut self) {
        self.calc.recalculate_with_handler(&self.handler);
        let mut audit_cells = Vec::with_capacity(self.raw_cells.len());
        for (&(r, c), raw) in &self.raw_cells {
            let ref_s = format!(
                "{}{}",
                col_index_to_label(c).unwrap_or_default(),
                r
            );
            audit_cells.push((ref_s, raw.clone()));
        }
        let sh = RiskSheetInput {
            name: self.sheet_name.clone(),
            hidden: false,
            cells: audit_cells,
        };
        self.risk_report = audit_workbook_risk(&[sh]);
    }

    pub fn recalculate_volatile(&mut self) {
        let _ = self.calc.recalculate_volatile();
        self.recalculate_and_audit();
        self.status_msg = "Recalculated".to_owned();
    }

    pub fn raw_of(&self, r: u32, c: u32) -> &str {
        self.raw_cells.get(&(r, c)).map(String::as_str).unwrap_or("")
    }

    pub fn display_of(&self, r: u32, c: u32) -> String {
        let Some(raw) = self.raw_cells.get(&(r, c)) else {
            return String::new();
        };
        if !raw.starts_with('=') {
            return raw.clone();
        }
        let v = self.calc.get_value(self.key(r, c));
        format_cell_value(&v)
    }

    pub fn close_panel(&mut self) {
        self.panel_kind = PanelKind::None;
        self.panel_title.clear();
        self.panel_lines.clear();
    }

    pub fn toggle_xray(&mut self, r: u32, c: u32) {
        if self.panel_kind == PanelKind::XRay {
            self.close_panel();
            return;
        }
        let raw = self.raw_of(r, c).to_owned();
        let addr = format!("{}{}", col_index_to_label(c).unwrap_or_default(), r);
        self.panel_kind = PanelKind::XRay;
        self.panel_title = format!("X-Ray Trace: {addr}");
        if raw.is_empty() {
            self.panel_lines = vec!["Cell is empty.".to_owned()];
            return;
        }
        let cells_snap: BTreeMap<String, String> = self
            .raw_cells
            .iter()
            .map(|(&(rr, cc), v)| {
                let k = format!("{}{}", col_index_to_label(cc).unwrap_or_default(), rr);
                let disp = if v.starts_with('=') {
                    format_cell_value(&self.calc.get_value(self.key(rr, cc)))
                } else {
                    v.clone()
                };
                (k, disp)
            })
            .collect();
        let trace = xray_trace_formula(
            &raw,
            |rf| cells_snap.get(&rf.to_ascii_uppercase()).cloned(),
            |expr| format_cell_value(&eval_with_core_functions(expr)),
        );
        let mut lines = vec![
            format!("Formula: {}", trace.formula),
            format!("Result : {}", trace.final_value),
            format!("Steps  : {}", trace.steps.len()),
        ];
        if let Some(origin) = trace.error_origin {
            lines.push(format!("ERROR @ {}: {}", origin.expression, origin.value));
        }
        for (idx, step) in trace.steps.iter().take(6).enumerate() {
            lines.push(format!("  {}. {} => {}", idx + 1, step.expression, step.value));
        }
        self.panel_lines = lines;
    }

    pub fn toggle_pr_diff(&mut self) {
        if self.panel_kind == PanelKind::PrDiff {
            self.close_panel();
            return;
        }
        let branches = self.bridge.list_branches();
        if branches.is_empty() {
            self.bridge.set_mode(PermissionMode::ReadWrite);
            let _ = self.bridge.create_branch("agent-preview");
            let _ = self.bridge.branch_set_cell("agent-preview", "B4", "=SUM(10,20,30,40)");
        }
        let active_br = self
            .bridge
            .list_branches()
            .into_iter()
            .next()
            .unwrap_or_default();
        self.active_branch = Some(active_br.clone());
        self.panel_kind = PanelKind::PrDiff;
        self.panel_title = format!("Agent PR Diff [{active_br}]");
        match self.bridge.diff_branch(&active_br) {
            Ok(diff) => {
                let mut lines = vec![
                    format!(
                        "Changes: {} | Conflicts: {} | New errors: {}",
                        diff.changes.len(),
                        diff.conflicts.len(),
                        diff.new_errors.len()
                    ),
                ];
                for ch in diff.changes.iter().take(6) {
                    let before = ch.before.as_deref().unwrap_or("<empty>");
                    let after = ch.after.as_deref().unwrap_or("<cleared>");
                    lines.push(format!("  {}: {} -> {}", ch.cell_ref, before, after));
                }
                if !diff.conflicts.is_empty() {
                    lines.push(format!("Conflicts: {}", diff.conflicts.join(", ")));
                }
                lines.push("Shortcuts: [A] Accept  [R] Reject  [Esc] Close".to_owned());
                self.panel_lines = lines;
            }
            Err(e) => {
                self.panel_lines = vec![format!("PR diff error: {}", e.as_str())];
            }
        }
    }

    pub fn accept_active_branch(&mut self) {
        let Some(br) = self.active_branch.clone() else {
            self.status_msg = "No active branch".to_owned();
            return;
        };
        let preview_changes = self
            .bridge
            .diff_branch(&br)
            .map(|d| d.changes)
            .unwrap_or_default();
        match self.bridge.accept_branch(&br) {
            Ok(_) => {
                for ch in preview_changes {
                    if let Ok(a1) = engine_core::parse_a1_ref(&ch.cell_ref) {
                        let raw = ch.after.unwrap_or_default();
                        self.set_cell_raw(a1.coord.row, a1.coord.col, &raw);
                    }
                }
                self.active_branch = None;
                self.close_panel();
                self.status_msg = format!("Accepted branch '{br}'");
            }
            Err(e) => {
                self.status_msg = format!("Accept failed: {}", e.as_str());
            }
        }
    }

    pub fn reject_active_branch(&mut self) {
        let Some(br) = self.active_branch.clone() else {
            self.status_msg = "No active branch".to_owned();
            return;
        };
        match self.bridge.reject_branch(&br) {
            Ok(()) => {
                self.active_branch = None;
                self.close_panel();
                self.status_msg = format!("Rejected branch '{br}'");
            }
            Err(e) => {
                self.status_msg = format!("Reject failed: {}", e.as_str());
            }
        }
    }

    pub fn open_file(&mut self, path: &Path) -> Result<(), String> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let pkg = match ext.as_str() {
            "cgrid" => {
                let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
                import_cgrid(&text).map_err(|e| format!("{e:?}"))?
            }
            "xlsx" | "xltx" => {
                let bytes = fs::read(path).map_err(|e| e.to_string())?;
                read_package(&bytes, &ZipLimits::default()).map_err(|e| format!("{e:?}"))?
            }
            other => return Err(format!("unsupported extension: .{other}")),
        };
        self.load_package(pkg);
        self.active_file = Some(path.to_path_buf());
        self.record_recent(path);
        self.status_msg = format!(
            "Opened {} ({} cells, risk {})",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
            self.raw_cells.len(),
            self.risk_report.risk_score
        );
        Ok(())
    }

    fn load_package(&mut self, pkg: WorkbookPackage) {
        self.workbook = Workbook::new(pkg.date_system);
        self.calc = CalcEngine::new(CalcConfig::default());
        self.history = CommandHistory::new();
        self.raw_cells.clear();
        let name = pkg
            .sheets
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Sheet1".to_owned());
        self.sheet_name = name.clone();
        self.sheet_names = vec![name.clone()];
        self.sheet_idx = self.workbook.add_sheet(&name).expect("add sheet");
        let _ = self.calc.add_sheet(&name);

        if let Some(sh) = pkg.sheets.first() {
            for (&coord, entry) in &sh.cells {
                let raw = if let Some(f) = &entry.formula {
                    if f.starts_with('=') { f.clone() } else { format!("={f}") }
                } else {
                    format_cell_value(&entry.value)
                };
                self.apply_raw_no_history(coord.row, coord.col, &raw);
            }
        }
        self.recalculate_and_audit();
    }

    pub fn save_file(&mut self, path: &Path) -> Result<(), String> {
        let mut sh = SheetModel::new(&self.sheet_name);
        for (&(r, c), raw) in &self.raw_cells {
            let coord = CellCoord::new(r, c).expect("valid coord");
            if raw.starts_with('=') {
                let val = self.calc.get_value(self.key(r, c));
                sh.set_cell(coord, val, Some(raw.clone()));
            } else {
                sh.set_cell(coord, Self::parse_literal(raw), None);
            }
        }
        let mut pkg = WorkbookPackage::new(PackageKind::Xlsx, self.workbook.date_system);
        pkg.sheets.push(sh);

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("cgrid")
            .to_ascii_lowercase();
        let bytes = match ext.as_str() {
            "xlsx" | "xltx" => write_package(&pkg).map_err(|e| format!("{e:?}"))?,
            _ => export_cgrid(&pkg).into_bytes(),
        };
        fs::write(path, bytes).map_err(|e| e.to_string())?;
        self.active_file = Some(path.to_path_buf());
        self.record_recent(path);
        self.status_msg = format!(
            "Saved {}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
        );
        Ok(())
    }
}

fn format_num(n: f64) -> String {
    let v = if n == 0.0 { 0.0 } else { n };
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn format_cell_value(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => format_num(*n),
        CellValue::Text(s) => s.clone(),
        CellValue::Bool(true) => "TRUE".to_owned(),
        CellValue::Bool(false) => "FALSE".to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Empty => String::new(),
        CellValue::Array { .. } => "#SPILL!".to_owned(),
        CellValue::Image(img) => img.alt_text.clone(),
    }
}
