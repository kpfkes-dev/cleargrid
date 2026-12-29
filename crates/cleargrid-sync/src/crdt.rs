#![forbid(unsafe_code)]

//! Conflict-free LWW-Element-Map CRDT for spreadsheet cells with JSONL delta codec.

use std::collections::BTreeMap;

use engine_core::{parse_error_code, CellCoord, CellValue};

use crate::clock::Hlc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    MalformedLine(String),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MalformedLine(l) => write!(f, "malformed CRDT JSONL line: '{l}'"),
        }
    }
}

impl std::error::Error for SyncError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellKey {
    pub sheet: usize,
    pub coord: CellCoord,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellOp {
    pub key: CellKey,
    pub value: CellValue,
    pub formula: Option<String>,
    pub ts: Hlc,
    pub deleted: bool,
}

/// Convergent Last-Write-Wins (LWW) CRDT workbook state.
///
/// Properties guaranteed for all operation schedules:
/// - **Commutative:** `apply(a); apply(b) == apply(b); apply(a)`
/// - **Associative:** grouping of merges does not change final state
/// - **Idempotent:** applying the same op multiple times is a no-op
#[derive(Debug, Clone)]
pub struct CrdtWorkbook {
    pub clock: Hlc,
    cells: BTreeMap<CellKey, CellOp>,
}

impl CrdtWorkbook {
    pub fn new(node_id: impl Into<String>) -> Self {
        Self {
            clock: Hlc::new(0, 0, node_id),
            cells: BTreeMap::new(),
        }
    }

    /// Creates and applies a local cell write, returning the replicated [`CellOp`].
    pub fn set_cell(
        &mut self,
        sheet: usize,
        coord: CellCoord,
        value: CellValue,
        formula: Option<String>,
        now_ms: u64,
    ) -> CellOp {
        let ts = self.clock.tick(now_ms);
        let op = CellOp {
            key: CellKey { sheet, coord },
            value,
            formula,
            ts,
            deleted: false,
        };
        let _ = self.apply_op(op.clone(), now_ms);
        op
    }

    /// Creates and applies a local delete tombstone, returning the replicated [`CellOp`].
    pub fn clear_cell(&mut self, sheet: usize, coord: CellCoord, now_ms: u64) -> CellOp {
        let ts = self.clock.tick(now_ms);
        let op = CellOp {
            key: CellKey { sheet, coord },
            value: CellValue::Empty,
            formula: None,
            ts,
            deleted: true,
        };
        let _ = self.apply_op(op.clone(), now_ms);
        op
    }

    /// Applies an incoming op. Returns `true` if the op won and updated local state.
    pub fn apply_op(&mut self, op: CellOp, now_ms: u64) -> bool {
        self.clock.merge(&op.ts, now_ms);
        match self.cells.get(&op.key) {
            Some(cur) if cur.ts >= op.ts => false,
            _ => {
                self.cells.insert(op.key, op);
                true
            }
        }
    }

    /// Applies a batch of ops in any order. Returns the number of winning updates.
    pub fn merge_ops(&mut self, ops: &[CellOp], now_ms: u64) -> usize {
        let mut applied = 0usize;
        for op in ops {
            if self.apply_op(op.clone(), now_ms) {
                applied += 1;
            }
        }
        applied
    }

    pub fn get_cell(&self, sheet: usize, coord: CellCoord) -> CellValue {
        match self.cells.get(&CellKey { sheet, coord }) {
            Some(op) if !op.deleted => op.value.clone(),
            _ => CellValue::Empty,
        }
    }

    pub fn get_formula(&self, sheet: usize, coord: CellCoord) -> Option<&str> {
        match self.cells.get(&CellKey { sheet, coord }) {
            Some(op) if !op.deleted => op.formula.as_deref(),
            _ => None,
        }
    }

    /// Returns all ops strictly newer than `since_wall_ms` (or all ops if `None`).
    pub fn delta_ops(&self, since_wall_ms: Option<u64>) -> Vec<CellOp> {
        self.cells
            .values()
            .filter(|op| since_wall_ms.is_none_or(|w| op.ts.wall_ms >= w))
            .cloned()
            .collect()
    }

    pub fn len(&self) -> usize {
        self.cells.values().filter(|op| !op.deleted).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn escape_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => { out.push('\\'); out.push(other); }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Encodes ops as a deterministic tab-separated line stream (safe for WS/TCP/file relay).
pub fn encode_ops_jsonl(ops: &[CellOp]) -> String {
    let mut out = String::new();
    for op in ops {
        let (kind, val_s) = match &op.value {
            CellValue::Empty => ("e", String::new()),
            CellValue::Number(n) => ("n", format!("{n}")),
            CellValue::Bool(b) => ("b", if *b { "1".into() } else { "0".into() }),
            CellValue::Text(s) => ("s", escape_field(s)),
            CellValue::Error(e) => ("x", e.as_str().to_owned()),
            CellValue::Array { .. } => ("s", "[array]".into()),
            CellValue::Image(i) => ("s", escape_field(&i.alt_text)),
        };
        let formula = op.formula.as_deref().map(escape_field).unwrap_or_default();
        let node = escape_field(&op.ts.node_id);
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            op.key.sheet,
            op.key.coord.row.get(),
            op.key.coord.col.get(),
            op.ts.wall_ms,
            op.ts.logical,
            node,
            u8::from(op.deleted),
            kind,
            val_s,
            formula
        ));
    }
    out
}

/// Decodes ops produced by [`encode_ops_jsonl`].
pub fn decode_ops_jsonl(payload: &str) -> Result<Vec<CellOp>, SyncError> {
    let mut out = Vec::new();
    for raw in payload.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = raw.split('\t').collect();
        if parts.len() != 10 {
            return Err(SyncError::MalformedLine(raw.to_owned()));
        }
        let sheet = parts[0].parse::<usize>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let row = parts[1].parse::<u32>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let col = parts[2].parse::<u32>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let coord = CellCoord::new(row, col).map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let wall_ms = parts[3].parse::<u64>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let logical = parts[4].parse::<u32>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?;
        let node_id = unescape_field(parts[5]);
        let deleted = parts[6] == "1";
        let value = match parts[7] {
            "e" => CellValue::Empty,
            "n" => CellValue::number(
                parts[8].parse::<f64>().map_err(|_| SyncError::MalformedLine(raw.to_owned()))?,
            ),
            "b" => CellValue::Bool(parts[8] == "1"),
            "s" => CellValue::Text(unescape_field(parts[8])),
            "x" => parse_error_code(parts[8])
                .map(CellValue::Error)
                .ok_or_else(|| SyncError::MalformedLine(raw.to_owned()))?,
            _ => return Err(SyncError::MalformedLine(raw.to_owned())),
        };
        let formula = if parts[9].is_empty() { None } else { Some(unescape_field(parts[9])) };
        out.push(CellOp {
            key: CellKey { sheet, coord },
            value,
            formula,
            ts: Hlc::new(wall_ms, logical, node_id),
            deleted,
        });
    }
    Ok(out)
}
