#![forbid(unsafe_code)]

//! Hybrid Logical Clock (HLC) providing causal ordering with deterministic tie-breaking.

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hlc {
    pub wall_ms: u64,
    pub logical: u32,
    pub node_id: String,
}

impl Hlc {
    pub fn new(wall_ms: u64, logical: u32, node_id: impl Into<String>) -> Self {
        Self {
            wall_ms,
            logical,
            node_id: node_id.into(),
        }
    }

    /// Advances the local clock for a new outbound operation.
    pub fn tick(&mut self, physical_now_ms: u64) -> Hlc {
        if physical_now_ms > self.wall_ms {
            self.wall_ms = physical_now_ms;
            self.logical = 0;
        } else {
            self.logical = self.logical.saturating_add(1);
        }
        self.clone()
    }

    /// Merges a remote timestamp into the local clock upon receiving an operation.
    pub fn merge(&mut self, remote: &Hlc, physical_now_ms: u64) {
        let max_wall = self.wall_ms.max(remote.wall_ms).max(physical_now_ms);
        if max_wall == self.wall_ms && max_wall == remote.wall_ms {
            self.logical = self.logical.max(remote.logical).saturating_add(1);
        } else if max_wall == self.wall_ms {
            self.logical = self.logical.saturating_add(1);
        } else if max_wall == remote.wall_ms {
            self.logical = remote.logical.saturating_add(1);
        } else {
            self.logical = 0;
        }
        self.wall_ms = max_wall;
    }
}
