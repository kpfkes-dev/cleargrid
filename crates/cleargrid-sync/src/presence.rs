#![forbid(unsafe_code)]

//! Ephemeral peer cursor/selection presence tracking.

use engine_core::CellCoord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerPresence {
    pub peer_id: String,
    pub display_name: String,
    pub sheet: usize,
    pub active_cell: CellCoord,
    pub color_hex: String,
    pub last_seen_ms: u64,
}

impl PeerPresence {
    pub fn is_stale(&self, now_ms: u64, timeout_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_seen_ms) > timeout_ms
    }
}
