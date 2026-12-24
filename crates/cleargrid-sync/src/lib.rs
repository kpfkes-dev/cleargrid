#![forbid(unsafe_code)]

//! ClearGrid `cleargrid-sync`: optional self-hosted CRDT real-time collaboration engine.

pub mod clock;
pub mod crdt;
pub mod hub;
pub mod presence;

pub use clock::Hlc;
pub use crdt::{decode_ops_jsonl, encode_ops_jsonl, CellKey, CellOp, CrdtWorkbook, SyncError};
pub use hub::SyncHub;
pub use presence::PeerPresence;
