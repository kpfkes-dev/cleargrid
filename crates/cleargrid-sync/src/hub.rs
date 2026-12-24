#![forbid(unsafe_code)]

//! Self-hosted room broker for CRDT op replication and peer presence.

use std::collections::BTreeMap;

use crate::crdt::{CellOp, CrdtWorkbook};
use crate::presence::PeerPresence;

#[derive(Debug)]
struct Room {
    state: CrdtWorkbook,
    log: Vec<CellOp>,
    peers: BTreeMap<String, PeerPresence>,
}

impl Room {
    fn new(room_id: &str) -> Self {
        Self {
            state: CrdtWorkbook::new(format!("hub:{room_id}")),
            log: Vec::new(),
            peers: BTreeMap::new(),
        }
    }
}

/// Optional self-hosted collaboration hub managing isolated document rooms.
#[derive(Debug, Default)]
pub struct SyncHub {
    rooms: BTreeMap<String, Room>,
}

impl SyncHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Publishes an op into `room_id`, returning its monotonic sequence index if accepted.
    pub fn publish_op(&mut self, room_id: &str, op: CellOp, now_ms: u64) -> Option<usize> {
        let room = self
            .rooms
            .entry(room_id.to_owned())
            .or_insert_with(|| Room::new(room_id));
        if room.state.apply_op(op.clone(), now_ms) {
            let seq = room.log.len();
            room.log.push(op);
            Some(seq)
        } else {
            None
        }
    }

    /// Pulls all accepted ops with sequence index `>= cursor`.
    pub fn pull_since(&self, room_id: &str, cursor: usize) -> Vec<CellOp> {
        let Some(room) = self.rooms.get(room_id) else {
            return Vec::new();
        };
        if cursor >= room.log.len() {
            return Vec::new();
        }
        room.log[cursor..].to_vec()
    }

    pub fn update_presence(&mut self, room_id: &str, peer: PeerPresence) {
        let room = self
            .rooms
            .entry(room_id.to_owned())
            .or_insert_with(|| Room::new(room_id));
        room.peers.insert(peer.peer_id.clone(), peer);
    }

    pub fn active_peers(&self, room_id: &str, now_ms: u64, timeout_ms: u64) -> Vec<PeerPresence> {
        let Some(room) = self.rooms.get(room_id) else {
            return Vec::new();
        };
        room.peers
            .values()
            .filter(|p| !p.is_stale(now_ms, timeout_ms))
            .cloned()
            .collect()
    }

    pub fn room_snapshot(&self, room_id: &str) -> Option<&CrdtWorkbook> {
        self.rooms.get(room_id).map(|r| &r.state)
    }
}
