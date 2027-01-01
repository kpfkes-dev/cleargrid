use super::*;

/// Maximum undo/redo entries retained in memory.
pub const MAX_UNDO_HISTORY: usize = 100;

pub type RawDelta = ((u32, u32), Option<String>, Option<String>);
pub type MetaDelta = ((u32, u32), Option<CellMeta>, Option<CellMeta>);

/// Compact per-cell raw/metadata delta so edits never clone `BTreeMap<String, SheetExtra>`.
#[derive(Debug, Clone)]
pub struct CellDeltaFrame {
    pub sheet: String,
    pub raw_changes: Vec<RawDelta>,
    pub meta_changes: Vec<MetaDelta>,
    pub active_row_before: u32,
    pub active_col_before: u32,
    pub sel_r0_before: u32,
    pub sel_c0_before: u32,
    pub sel_r1_before: u32,
    pub sel_c1_before: u32,
    pub active_row_after: u32,
    pub active_col_after: u32,
    pub sel_r0_after: u32,
    pub sel_c0_after: u32,
    pub sel_r1_after: u32,
    pub sel_c1_after: u32,
    pub rev_before: u64,
    pub rev_after: u64,
}

/// Compact delta for chart move/resize/rename/type/range updates.
#[derive(Debug, Clone)]
pub struct ChartDeltaFrame {
    pub sheet: String,
    pub before: ChartSpecInternal,
    pub after: ChartSpecInternal,
    pub rev_before: u64,
    pub rev_after: u64,
}

/// Event-sourced delta entry with `FullSnapshot` fallback for rare structural ops.
#[derive(Debug, Clone)]
pub enum UndoEntry {
    CellDelta(CellDeltaFrame),
    ChartDelta(ChartDeltaFrame),
    FullSnapshot(Box<UndoFrame>),
}

impl UndoEntry {
    #[cfg(test)]
    pub fn is_delta(&self) -> bool {
        !matches!(self, Self::FullSnapshot(_))
    }
}

impl StudioState {
    fn push_undo_entry(&mut self, entry: UndoEntry) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(entry);
        self.redo_stack.clear();
        self.bump_content_generation();
        self.sync_dirty_flag();
    }

    pub(crate) fn push_cell_delta(
        &mut self,
        sheet: String,
        raw_changes: Vec<RawDelta>,
        meta_changes: Vec<MetaDelta>,
    ) {
        if raw_changes.is_empty() && meta_changes.is_empty() {
            return;
        }
        let rev_before = self.edit_rev;
        self.rev_seq = self.rev_seq.wrapping_add(1);
        let rev_after = self.rev_seq;
        self.edit_rev = rev_after;
        let frame = CellDeltaFrame {
            sheet,
            raw_changes,
            meta_changes,
            active_row_before: self.active_row,
            active_col_before: self.active_col,
            sel_r0_before: self.sel_r0,
            sel_c0_before: self.sel_c0,
            sel_r1_before: self.sel_r1,
            sel_c1_before: self.sel_c1,
            active_row_after: self.active_row,
            active_col_after: self.active_col,
            sel_r0_after: self.sel_r0,
            sel_c0_after: self.sel_c0,
            sel_r1_after: self.sel_r1,
            sel_c1_after: self.sel_c1,
            rev_before,
            rev_after,
        };
        self.push_undo_entry(UndoEntry::CellDelta(frame));
    }

    pub(crate) fn push_cell_delta_with_selection(
        &mut self,
        sheet: String,
        raw_changes: Vec<RawDelta>,
        meta_changes: Vec<MetaDelta>,
        sel_before: (u32, u32, u32, u32, u32, u32),
    ) {
        if raw_changes.is_empty() && meta_changes.is_empty() {
            return;
        }
        let rev_before = self.edit_rev;
        self.rev_seq = self.rev_seq.wrapping_add(1);
        let rev_after = self.rev_seq;
        self.edit_rev = rev_after;
        let frame = CellDeltaFrame {
            sheet,
            raw_changes,
            meta_changes,
            active_row_before: sel_before.0,
            active_col_before: sel_before.1,
            sel_r0_before: sel_before.2,
            sel_c0_before: sel_before.3,
            sel_r1_before: sel_before.4,
            sel_c1_before: sel_before.5,
            active_row_after: self.active_row,
            active_col_after: self.active_col,
            sel_r0_after: self.sel_r0,
            sel_c0_after: self.sel_c0,
            sel_r1_after: self.sel_r1,
            sel_c1_after: self.sel_c1,
            rev_before,
            rev_after,
        };
        self.push_undo_entry(UndoEntry::CellDelta(frame));
    }

    pub(crate) fn push_chart_delta(
        &mut self,
        sheet: String,
        before: ChartSpecInternal,
        after: ChartSpecInternal,
    ) {
        let rev_before = self.edit_rev;
        self.rev_seq = self.rev_seq.wrapping_add(1);
        let rev_after = self.rev_seq;
        self.edit_rev = rev_after;
        self.push_undo_entry(UndoEntry::ChartDelta(ChartDeltaFrame {
            sheet,
            before,
            after,
            rev_before,
            rev_after,
        }));
    }

    pub(crate) fn apply_cell_delta(&mut self, frame: &CellDeltaFrame, forward: bool) -> bool {
        let mut needs_recalc = false;
        if let Some(ex) = self.extras.get_mut(&frame.sheet) {
            for &(rc, ref prev, ref next) in &frame.raw_changes {
                let target = if forward { next } else { prev };
                match target {
                    Some(v) => {
                        ex.raw_cells.insert(rc, v.clone());
                    }
                    None => {
                        ex.raw_cells.remove(&rc);
                    }
                }
                needs_recalc = true;
            }
            for &(rc, ref prev, ref next) in &frame.meta_changes {
                let target = if forward { next } else { prev };
                match target {
                    Some(m) => {
                        ex.meta.insert(rc, m.clone());
                    }
                    None => {
                        ex.meta.remove(&rc);
                    }
                }
            }
        }
        if self.sheets_order.iter().any(|s| s == &frame.sheet) {
            self.active_sheet = frame.sheet.clone();
        }
        if forward {
            self.active_row = frame.active_row_after;
            self.active_col = frame.active_col_after;
            self.sel_r0 = frame.sel_r0_after;
            self.sel_c0 = frame.sel_c0_after;
            self.sel_r1 = frame.sel_r1_after;
            self.sel_c1 = frame.sel_c1_after;
            self.edit_rev = frame.rev_after;
        } else {
            self.active_row = frame.active_row_before;
            self.active_col = frame.active_col_before;
            self.sel_r0 = frame.sel_r0_before;
            self.sel_c0 = frame.sel_c0_before;
            self.sel_r1 = frame.sel_r1_before;
            self.sel_c1 = frame.sel_c1_before;
            self.edit_rev = frame.rev_before;
        }
        self.bump_content_generation();
        self.sync_dirty_flag();
        needs_recalc
    }

    pub(crate) fn apply_chart_delta(&mut self, frame: &ChartDeltaFrame, forward: bool) {
        let target = if forward { &frame.after } else { &frame.before };
        if let Some(ex) = self.extras.get_mut(&frame.sheet)
            && let Some(ch) = ex.charts.iter_mut().find(|c| c.id == target.id)
        {
            *ch = target.clone();
        }
        self.edit_rev = if forward { frame.rev_after } else { frame.rev_before };
        self.bump_content_generation();
        self.sync_dirty_flag();
    }

    /// Executes one undo step. Returns `Ok(true)` if an entry was undone.
    pub(crate) fn undo_last(&mut self) -> bool {
        let Some(entry) = self.undo_stack.pop_back() else {
            return false;
        };
        match entry {
            UndoEntry::CellDelta(frame) => {
                let needs_recalc = self.apply_cell_delta(&frame, false);
                self.redo_stack.push_back(UndoEntry::CellDelta(frame));
                if needs_recalc {
                    self.recalc_all();
                }
            }
            UndoEntry::ChartDelta(frame) => {
                self.apply_chart_delta(&frame, false);
                self.redo_stack.push_back(UndoEntry::ChartDelta(frame));
            }
            UndoEntry::FullSnapshot(frame) => {
                let redo_frame = self.capture_undo_frame();
                self.redo_stack.push_back(UndoEntry::FullSnapshot(Box::new(redo_frame)));
                self.restore_undo_frame(*frame);
                self.recalc_all();
            }
        }
        true
    }

    /// Executes one redo step. Returns `Ok(true)` if an entry was redone.
    pub(crate) fn redo_last(&mut self) -> bool {
        let Some(entry) = self.redo_stack.pop_back() else {
            return false;
        };
        match entry {
            UndoEntry::CellDelta(frame) => {
                let needs_recalc = self.apply_cell_delta(&frame, true);
                self.undo_stack.push_back(UndoEntry::CellDelta(frame));
                if needs_recalc {
                    self.recalc_all();
                }
            }
            UndoEntry::ChartDelta(frame) => {
                self.apply_chart_delta(&frame, true);
                self.undo_stack.push_back(UndoEntry::ChartDelta(frame));
            }
            UndoEntry::FullSnapshot(frame) => {
                let undo_frame = self.capture_undo_frame();
                self.undo_stack.push_back(UndoEntry::FullSnapshot(Box::new(undo_frame)));
                self.restore_undo_frame(*frame);
                self.recalc_all();
            }
        }
        true
    }
}
