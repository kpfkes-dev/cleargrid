#![forbid(unsafe_code)]

//! Isolated Agent Sandbox Branches & PR-style diff review (`Accept / Reject / Partial Accept`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{BridgeError, BridgeSession, EditDelta};

const ERROR_CODES: &[&str] = &[
    "#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!",
];

/// An isolated sandbox branch holding staged cell mutations without touching main workbook state.
#[derive(Debug, Clone)]
pub(crate) struct SandboxBranch {
    /// Snapshot of main cells when the branch was created (used for conflict detection).
    pub(crate) base: BTreeMap<String, String>,
    /// Staged edits relative to `base`: `Some(val)` = set, `None` = clear.
    pub(crate) edits: BTreeMap<String, Option<String>>,
}

/// Structural diff entry for a single cell in a sandbox branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellDiff {
    pub cell_ref: String,
    pub base: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub is_formula_change: bool,
    pub new_error: Option<String>,
    pub conflict: bool,
}

/// PR-style diff report comparing a sandbox branch against current main workbook state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchDiff {
    pub branch: String,
    pub changes: Vec<CellDiff>,
    pub new_errors: Vec<(String, String)>,
    pub conflicts: Vec<String>,
    pub affected_dependents: Vec<String>,
}

impl BranchDiff {
    /// Serializes the PR-style diff into compact JSON for MCP / UI consumption.
    pub fn to_json(&self) -> String {
        let changes_json = self
            .changes
            .iter()
            .map(|c| {
                let base = opt_json_str(c.base.as_deref());
                let before = opt_json_str(c.before.as_deref());
                let after = opt_json_str(c.after.as_deref());
                let new_err = opt_json_str(c.new_error.as_deref());
                format!(
                    "{{\"ref\":\"{}\",\"base\":{base},\"before\":{before},\"after\":{after},\"formula_change\":{},\"new_error\":{new_err},\"conflict\":{}}}",
                    json_escape(&c.cell_ref),
                    c.is_formula_change,
                    c.conflict
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let errs_json = self
            .new_errors
            .iter()
            .map(|(r, e)| format!("{{\"ref\":\"{}\",\"error\":\"{}\"}}", json_escape(r), json_escape(e)))
            .collect::<Vec<_>>()
            .join(",");
        let conflicts_json = self
            .conflicts
            .iter()
            .map(|r| format!("\"{}\"", json_escape(r)))
            .collect::<Vec<_>>()
            .join(",");
        let deps_json = self
            .affected_dependents
            .iter()
            .map(|r| format!("\"{}\"", json_escape(r)))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"branch\":\"{}\",\"changes\":[{changes_json}],\"new_errors\":[{errs_json}],\"conflicts\":[{conflicts_json}],\"affected_dependents\":[{deps_json}]}}",
            json_escape(&self.branch)
        )
    }
}

impl BridgeSession {
    fn validate_branch_name(name: &str) -> Result<(), BridgeError> {
        if name.is_empty()
            || name.len() > 64
            || name.bytes().any(|b| b < 0x20 || b == 0x7F)
        {
            return Err(BridgeError::InvalidParams);
        }
        Ok(())
    }

    /// Creates a new isolated sandbox branch snapshotting current main state.
    pub fn create_branch(&mut self, name: &str) -> Result<(), BridgeError> {
        Self::validate_branch_name(name)?;
        if self.branches.contains_key(name) {
            return Err(BridgeError::BranchExists);
        }
        self.branches.insert(
            name.to_owned(),
            SandboxBranch {
                base: self.cells.clone(),
                edits: BTreeMap::new(),
            },
        );
        Ok(())
    }

    /// Lists all active sandbox branch names.
    pub fn list_branches(&self) -> Vec<String> {
        self.branches.keys().cloned().collect()
    }

    /// Stages a cell write inside a sandbox branch without altering main workbook state.
    pub fn branch_set_cell(
        &mut self,
        branch: &str,
        cell_ref: &str,
        value: &str,
    ) -> Result<(), BridgeError> {
        Self::validate_ref(cell_ref)?;
        let br = self
            .branches
            .get_mut(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        br.edits.insert(cell_ref.to_owned(), Some(value.to_owned()));
        Ok(())
    }

    /// Stages a cell clear inside a sandbox branch without altering main workbook state.
    pub fn branch_clear_cell(&mut self, branch: &str, cell_ref: &str) -> Result<(), BridgeError> {
        Self::validate_ref(cell_ref)?;
        let br = self
            .branches
            .get_mut(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        br.edits.insert(cell_ref.to_owned(), None);
        Ok(())
    }

    /// Reads a cell as seen inside `branch` (staged value if present, else main value).
    pub fn branch_get_cell(&self, branch: &str, cell_ref: &str) -> Result<&str, BridgeError> {
        let br = self
            .branches
            .get(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        if let Some(staged) = br.edits.get(cell_ref) {
            Ok(staged.as_deref().unwrap_or(""))
        } else {
            Ok(self.cells.get(cell_ref).map(String::as_str).unwrap_or(""))
        }
    }

    /// Computes a PR-style structural diff for `branch` against current main workbook state.
    pub fn diff_branch(&self, branch: &str) -> Result<BranchDiff, BridgeError> {
        let br = self
            .branches
            .get(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        let mut changes = Vec::new();
        let mut new_errors = Vec::new();
        let mut conflicts = Vec::new();
        let mut changed_refs = BTreeSet::new();

        for (cell_ref, after_opt) in &br.edits {
            let base = br.base.get(cell_ref).cloned();
            let before = self.cells.get(cell_ref).cloned();
            let after = after_opt.clone();
            if after == before {
                continue;
            }
            let conflict = before != base;
            if conflict {
                conflicts.push(cell_ref.clone());
            }
            let is_formula_change = before.as_deref().is_some_and(|s| s.starts_with('='))
                || after.as_deref().is_some_and(|s| s.starts_with('='));
            let old_err = before.as_deref().and_then(detect_error_in_cell);
            let cur_err = after.as_deref().and_then(detect_error_in_cell);
            let new_error = match (old_err, cur_err) {
                (None, Some(e)) => {
                    new_errors.push((cell_ref.clone(), e.to_owned()));
                    Some(e.to_owned())
                }
                (Some(o), Some(e)) if o != e => {
                    new_errors.push((cell_ref.clone(), e.to_owned()));
                    Some(e.to_owned())
                }
                _ => None,
            };
            changed_refs.insert(cell_ref.to_ascii_uppercase());
            changes.push(CellDiff {
                cell_ref: cell_ref.clone(),
                base,
                before,
                after,
                is_formula_change,
                new_error,
                conflict,
            });
        }

        let affected_dependents = find_affected_dependents(&self.cells, &br.edits, &changed_refs);

        Ok(BranchDiff {
            branch: branch.to_owned(),
            changes,
            new_errors,
            conflicts,
            affected_dependents,
        })
    }

    /// Atomically merges all changes in `branch` into main as a SINGLE Undo/Redo record.
    /// Fails with `BridgeError::Conflict` if any modified cell diverged in main since branch creation.
    pub fn accept_branch(&mut self, branch: &str) -> Result<usize, BridgeError> {
        self.require_write()?;
        let br = self
            .branches
            .get(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        for cell_ref in br.edits.keys() {
            if self.cells.get(cell_ref) != br.base.get(cell_ref) {
                return Err(BridgeError::Conflict);
            }
        }
        let br = self.branches.remove(branch).ok_or(BridgeError::BranchNotFound)?;
        let mut batch = Vec::with_capacity(br.edits.len());
        for (cell_ref, after) in br.edits {
            let before = match &after {
                Some(v) => self.cells.insert(cell_ref.clone(), v.clone()),
                None => self.cells.remove(&cell_ref),
            };
            if before != after {
                batch.push(EditDelta {
                    cell_ref,
                    before,
                    after,
                });
            }
        }
        let count = batch.len();
        if !batch.is_empty() {
            self.undo_stack.push(batch);
            self.redo_stack.clear();
        }
        Ok(count)
    }

    /// Partially accepts only the specified cell refs from `branch` as a SINGLE Undo/Redo record.
    pub fn accept_branch_cells(
        &mut self,
        branch: &str,
        cell_refs: &[&str],
    ) -> Result<usize, BridgeError> {
        self.require_write()?;
        let br = self
            .branches
            .get(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        let selected: BTreeSet<String> = cell_refs.iter().map(|s| (*s).to_owned()).collect();
        for cell_ref in &selected {
            if br.edits.contains_key(cell_ref)
                && self.cells.get(cell_ref) != br.base.get(cell_ref)
            {
                return Err(BridgeError::Conflict);
            }
        }
        let br = self
            .branches
            .get_mut(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        let mut batch = Vec::new();
        for cell_ref in &selected {
            if let Some(after) = br.edits.remove(cell_ref) {
                let before = match &after {
                    Some(v) => self.cells.insert(cell_ref.clone(), v.clone()),
                    None => self.cells.remove(cell_ref),
                };
                if before != after {
                    batch.push(EditDelta {
                        cell_ref: cell_ref.clone(),
                        before,
                        after,
                    });
                }
            }
        }
        if br.edits.is_empty() {
            self.branches.remove(branch);
        }
        let count = batch.len();
        if !batch.is_empty() {
            self.undo_stack.push(batch);
            self.redo_stack.clear();
        }
        Ok(count)
    }

    /// Partially accepts all staged edits inside an A1 cell or range (e.g. `"A1:B3"`).
    pub fn accept_branch_range(&mut self, branch: &str, range: &str) -> Result<usize, BridgeError> {
        let (r1, c1, r2, c2) = parse_a1_range(range).ok_or(BridgeError::InvalidParams)?;
        let br = self
            .branches
            .get(branch)
            .ok_or(BridgeError::BranchNotFound)?;
        let matched: Vec<String> = br
            .edits
            .keys()
            .filter(|k| {
                parse_a1_cell(k).is_some_and(|(r, c)| r >= r1 && r <= r2 && c >= c1 && c <= c2)
            })
            .cloned()
            .collect();
        let refs: Vec<&str> = matched.iter().map(String::as_str).collect();
        self.accept_branch_cells(branch, &refs)
    }

    /// Cleanly discards a sandbox branch without affecting main workbook state or undo history.
    pub fn reject_branch(&mut self, branch: &str) -> Result<(), BridgeError> {
        self.branches
            .remove(branch)
            .map(|_| ())
            .ok_or(BridgeError::BranchNotFound)
    }
}

fn detect_error_in_cell(val: &str) -> Option<&'static str> {
    let trimmed = val.trim();
    let upper = trimmed.to_ascii_uppercase();
    for &code in ERROR_CODES {
        if upper.contains(code) {
            return Some(code);
        }
    }
    if upper.starts_with('=') {
        let compact: String = upper.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("/0") && !compact.contains("/0.") {
            return Some("#DIV/0!");
        }
    }
    None
}

fn find_affected_dependents(
    main_cells: &BTreeMap<String, String>,
    branch_edits: &BTreeMap<String, Option<String>>,
    changed_refs: &BTreeSet<String>,
) -> Vec<String> {
    // Combine formula view (branch overrides main).
    let mut formulas: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in main_cells {
        if v.starts_with('=') {
            formulas.insert(k.to_ascii_uppercase(), v.clone());
        }
    }
    for (k, opt_v) in branch_edits {
        let ku = k.to_ascii_uppercase();
        match opt_v {
            Some(v) if v.starts_with('=') => {
                formulas.insert(ku, v.clone());
            }
            _ => {
                formulas.remove(&ku);
            }
        }
    }

    // Build reverse dependency edges: target_ref -> formula cells that reference it.
    let mut rev: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (cell, expr) in &formulas {
        for dep in extract_a1_refs(expr) {
            rev.entry(dep).or_default().insert(cell.clone());
        }
    }

    // BFS from changed_refs.
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    for r in changed_refs {
        queue.push_back(r.clone());
    }
    while let Some(cur) = queue.pop_front() {
        if let Some(deps) = rev.get(&cur) {
            for d in deps {
                if !changed_refs.contains(d) && visited.insert(d.clone()) {
                    queue.push_back(d.clone());
                }
            }
        }
    }
    visited.into_iter().collect()
}

fn extract_a1_refs(formula: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if !in_str && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'$') {
            let start = i;
            if bytes[i] == b'$' {
                i += 1;
            }
            let col_start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            let col_end = i;
            if col_end > col_start && col_end - col_start <= 3 {
                if i < bytes.len() && bytes[i] == b'$' {
                    i += 1;
                }
                let row_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let row_end = i;
                let prev_ok = start == 0
                    || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
                let next_ok =
                    i >= bytes.len() || !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'(');
                if row_end > row_start && prev_ok && next_ok {
                    let clean: String = formula[col_start..row_end]
                        .chars()
                        .filter(|c| *c != '$')
                        .collect::<String>()
                        .to_ascii_uppercase();
                    refs.push(clean);
                }
            }
            continue;
        }
        i += 1;
    }
    refs
}

fn parse_a1_cell(s: &str) -> Option<(u32, u32)> {
    let clean: String = s.trim().chars().filter(|c| *c != '$').collect();
    let split = clean.find(|c: char| c.is_ascii_digit())?;
    let col_s = &clean[..split];
    let row_s = &clean[split..];
    if col_s.is_empty() || row_s.is_empty() || !col_s.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut col = 0u32;
    for b in col_s.bytes() {
        col = col
            .checked_mul(26)?
            .checked_add(u32::from(b.to_ascii_uppercase() - b'A') + 1)?;
    }
    let row = row_s.parse::<u32>().ok()?;
    if row == 0 || col == 0 {
        return None;
    }
    Some((row, col))
}

fn parse_a1_range(s: &str) -> Option<(u32, u32, u32, u32)> {
    let trimmed = s.trim();
    if let Some((a, b)) = trimmed.split_once(':') {
        let (r1, c1) = parse_a1_cell(a)?;
        let (r2, c2) = parse_a1_cell(b)?;
        Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
    } else {
        let (r, c) = parse_a1_cell(trimmed)?;
        Some((r, c, r, c))
    }
}

fn opt_json_str(v: Option<&str>) -> String {
    match v {
        Some(s) => format!("\"{}\"", json_escape(s)),
        None => "null".to_owned(),
    }
}

fn json_escape(val: &str) -> String {
    let mut esc = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\r' => esc.push_str("\\r"),
            '\t' => esc.push_str("\\t"),
            c => esc.push(c),
        }
    }
    esc
}
