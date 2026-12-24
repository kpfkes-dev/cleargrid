#![forbid(unsafe_code)]

//! ClearGrid `ui-grid`: headless virtualized grid layout, selection, formula bar, F4 cycle, autofill, Flash Fill, Command Palette, checkbox toggle.

use std::collections::BTreeMap;

pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

/// Sparse virtualized row/column axis layout supporting 1M+ tracks with O(overrides) math.
#[derive(Debug, Clone)]
pub struct AxisLayout {
    count: u32,
    default_size: u32,
    overrides: BTreeMap<u32, u32>,
}

impl AxisLayout {
    pub fn new(count: u32, default_size: u32) -> Self {
        Self {
            count,
            default_size,
            overrides: BTreeMap::new(),
        }
    }

    /// Sets a custom pixel size for 1-indexed `index` (`0` hides the track).
    pub fn set_size(&mut self, index: u32, size: u32) {
        if index == 0 || index > self.count {
            return;
        }
        if size == self.default_size {
            self.overrides.remove(&index);
        } else {
            self.overrides.insert(index, size);
        }
    }

    pub fn size_of(&self, index: u32) -> u32 {
        self.overrides.get(&index).copied().unwrap_or(self.default_size)
    }

    /// Returns pixel start offset of 1-indexed `index`.
    pub fn offset_of(&self, index: u32) -> u64 {
        if index <= 1 {
            return 0;
        }
        let target = index.min(self.count + 1);
        let mut offset = u64::from(target - 1) * u64::from(self.default_size);
        for (&idx, &sz) in &self.overrides {
            if idx < target {
                offset = offset + u64::from(sz) - u64::from(self.default_size);
            } else {
                break;
            }
        }
        offset
    }

    /// Returns the 1-indexed visible track containing `offset_px`, skipping hidden (size 0) tracks.
    pub fn hit_test(&self, offset_px: u64) -> Option<u32> {
        if self.count == 0 {
            return None;
        }
        if self.overrides.is_empty() {
            if self.default_size == 0 {
                return None;
            }
            let idx = (offset_px / u64::from(self.default_size)) + 1;
            return if idx <= u64::from(self.count) { Some(idx as u32) } else { None };
        }

        let mut cursor_idx: u32 = 1;
        let mut cursor_off: u64 = 0;

        for (&ov_idx, &ov_sz) in &self.overrides {
            if ov_idx > cursor_idx {
                let run_len = u64::from(ov_idx - cursor_idx);
                let run_px = run_len * u64::from(self.default_size);
                if offset_px < cursor_off + run_px && self.default_size > 0 {
                    let delta = (offset_px - cursor_off) / u64::from(self.default_size);
                    return Some(cursor_idx + delta as u32);
                }
                cursor_off += run_px;
            }
            if ov_sz > 0 && offset_px < cursor_off + u64::from(ov_sz) {
                return Some(ov_idx);
            }
            cursor_off += u64::from(ov_sz);
            cursor_idx = ov_idx + 1;
        }

        if cursor_idx <= self.count && self.default_size > 0 {
            let delta = (offset_px - cursor_off) / u64::from(self.default_size);
            let idx = u64::from(cursor_idx) + delta;
            if idx <= u64::from(self.count) {
                return Some(idx as u32);
            }
        }
        None
    }

    /// Returns inclusive 1-indexed `(first, last)` tracks overlapping `[scroll_px, scroll_px + viewport_px)`.
    pub fn visible_range(&self, scroll_px: u64, viewport_px: u64) -> Option<(u32, u32)> {
        if self.count == 0 || viewport_px == 0 {
            return None;
        }
        let first = self.hit_test(scroll_px)?;
        let last_px = scroll_px.saturating_add(viewport_px).saturating_sub(1);
        let last = self.hit_test(last_px).unwrap_or(self.count);
        Some((first, last.max(first)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor_row: u32,
    pub anchor_col: u32,
    pub active_row: u32,
    pub active_col: u32,
}

impl Selection {
    pub fn range(anchor_row: u32, anchor_col: u32, active_row: u32, active_col: u32) -> Self {
        Self {
            anchor_row: anchor_row.clamp(1, MAX_ROWS),
            anchor_col: anchor_col.clamp(1, MAX_COLS),
            active_row: active_row.clamp(1, MAX_ROWS),
            active_col: active_col.clamp(1, MAX_COLS),
        }
    }

    pub fn entire_row(row: u32) -> Self {
        let r = row.clamp(1, MAX_ROWS);
        Self::range(r, 1, r, MAX_COLS)
    }

    pub fn entire_col(col: u32) -> Self {
        let c = col.clamp(1, MAX_COLS);
        Self::range(1, c, MAX_ROWS, c)
    }

    pub fn bounds(self) -> (u32, u32, u32, u32) {
        (
            self.anchor_row.min(self.active_row),
            self.anchor_col.min(self.active_col),
            self.anchor_row.max(self.active_row),
            self.anchor_col.max(self.active_col),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaBarMode {
    Ready,
    Enter,
    Edit,
    Point,
}

#[derive(Debug, Clone)]
pub struct FormulaBar {
    mode: FormulaBarMode,
    text: String,
}

impl Default for FormulaBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FormulaBar {
    pub fn new() -> Self {
        Self {
            mode: FormulaBarMode::Ready,
            text: String::new(),
        }
    }

    pub fn mode(&self) -> FormulaBarMode {
        self.mode
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn begin_edit(&mut self, initial: &str) {
        self.text = initial.to_owned();
        self.mode = FormulaBarMode::Edit;
    }

    pub fn begin_enter(&mut self, initial: &str) {
        self.text = initial.to_owned();
        self.mode = FormulaBarMode::Enter;
    }

    pub fn set_mode(&mut self, mode: FormulaBarMode) {
        self.mode = mode;
    }

    pub fn commit(&mut self) -> String {
        self.mode = FormulaBarMode::Ready;
        self.text.clone()
    }

    pub fn cancel(&mut self) {
        self.text.clear();
        self.mode = FormulaBarMode::Ready;
    }
}

/// Cycles an A1 reference token's absoluteness: `A1 -> $A$1 -> A$1 -> $A1 -> A1`.
/// Non-reference tokens are returned unchanged.
pub fn cycle_ref_abs(token: &str) -> String {
    let bytes = token.as_bytes();
    let mut i = 0;
    let abs_col = bytes.get(i) == Some(&b'$');
    if abs_col {
        i += 1;
    }
    let col_start = i;
    while bytes.get(i).is_some_and(|b| b.is_ascii_alphabetic()) {
        i += 1;
    }
    let col_end = i;
    if col_end == col_start {
        return token.to_owned();
    }
    let abs_row = bytes.get(i) == Some(&b'$');
    if abs_row {
        i += 1;
    }
    let row_start = i;
    while bytes.get(i).is_some_and(|b| b.is_ascii_digit()) {
        i += 1;
    }
    let row_end = i;
    if row_end == row_start || row_end != bytes.len() {
        return token.to_owned();
    }
    let col = &token[col_start..col_end];
    let row = &token[row_start..row_end];
    match (abs_col, abs_row) {
        (false, false) => format!("${col}${row}"),
        (true, true) => format!("{col}${row}"),
        (false, true) => format!("${col}{row}"),
        (true, false) => format!("{col}{row}"),
    }
}

/// Linear arithmetic extrapolation for fill-handle numeric series.
pub fn autofill_numeric(samples: &[f64], count: usize) -> Vec<f64> {
    if samples.is_empty() || count == 0 {
        return Vec::new();
    }
    if samples.len() == 1 {
        return vec![samples[0]; count];
    }
    let step = (samples[samples.len() - 1] - samples[0]) / (samples.len() - 1) as f64;
    let mut cur = samples[samples.len() - 1];
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        cur += step;
        out.push(cur);
    }
    out
}

/// Extrapolates trailing-integer text series (e.g. `"Item 1"`, `"Item 2"` -> `"Item 3"`).
pub fn autofill_text_num(a: &str, b: &str, count: usize) -> Vec<String> {
    fn split_tail(s: &str) -> Option<(&str, i64)> {
        let idx = s.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |p| p + 1);
        if idx >= s.len() {
            return None;
        }
        let n = s[idx..].parse::<i64>().ok()?;
        Some((&s[..idx], n))
    }
    let (Some((pa, na)), Some((pb, nb))) = (split_tail(a), split_tail(b)) else {
        return vec![b.to_owned(); count];
    };
    if pa != pb {
        return vec![b.to_owned(); count];
    }
    let step = nb - na;
    (1..=count).map(|k| format!("{pa}{}", nb + step * k as i64)).collect()
}

/// Infers a basic Flash Fill rule from `(example_in, example_out)` and applies it to `target_in`.
pub fn flash_fill_infer_apply(example_in: &str, example_out: &str, target_in: &str) -> Option<String> {
    if example_out == example_in.to_uppercase() && example_in != example_out {
        return Some(target_in.to_uppercase());
    }
    if example_out == example_in.to_lowercase() && example_in != example_out {
        return Some(target_in.to_lowercase());
    }
    let ex_tokens: Vec<&str> = example_in.split_whitespace().collect();
    let tg_tokens: Vec<&str> = target_in.split_whitespace().collect();
    if let Some(&first) = ex_tokens.first() {
        if example_out == first {
            return tg_tokens.first().map(|s| (*s).to_owned());
        }
    }
    if let Some(&last) = ex_tokens.last() {
        if example_out == last {
            return tg_tokens.last().map(|s| (*s).to_owned());
        }
    }
    if example_in == example_out {
        return Some(target_in.to_owned());
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandItem {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone)]
pub struct CommandRegistry {
    commands: Vec<CommandItem>,
}

impl CommandRegistry {
    pub fn default_ribbon() -> Self {
        Self {
            commands: vec![
                CommandItem { id: "sort_asc", label: "Sort Ascending" },
                CommandItem { id: "sort_desc", label: "Sort Descending" },
                CommandItem { id: "auto_filter", label: "Toggle AutoFilter" },
                CommandItem { id: "insert_table", label: "Insert Table" },
                CommandItem { id: "insert_pivot", label: "Insert PivotTable" },
                CommandItem { id: "insert_chart", label: "Insert Chart" },
                CommandItem { id: "freeze_panes", label: "Freeze Panes" },
                CommandItem { id: "goal_seek", label: "Goal Seek" },
                CommandItem { id: "show_formulas", label: "Show Formulas" },
                CommandItem { id: "flash_fill", label: "Flash Fill" },
            ],
        }
    }

    pub fn search(&self, query: &str) -> Vec<CommandItem> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.commands.clone();
        }
        let mut prefix_hits = Vec::new();
        let mut sub_hits = Vec::new();
        for &cmd in &self.commands {
            let id_l = cmd.id.to_ascii_lowercase();
            let lb_l = cmd.label.to_ascii_lowercase();
            if id_l.starts_with(&q) || lb_l.starts_with(&q) {
                prefix_hits.push(cmd);
            } else if id_l.contains(&q) || lb_l.contains(&q) {
                sub_hits.push(cmd);
            }
        }
        prefix_hits.extend(sub_hits);
        prefix_hits
    }
}

pub fn toggle_checkbox(current: bool) -> bool {
    !current
}
