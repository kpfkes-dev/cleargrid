#![forbid(unsafe_code)]

use cleargrid_sync::{
    decode_ops_jsonl, encode_ops_jsonl, CrdtWorkbook, Hlc, PeerPresence, SyncHub,
};
use engine_core::{CellCoord, CellValue};

#[test]
fn hlc_monotonic_and_causal_merge() {
    let mut a = Hlc::new(100, 0, "node-a");
    let t1 = a.tick(100);
    let t2 = a.tick(100);
    assert!(t2 > t1);

    let remote = Hlc::new(150, 5, "node-b");
    a.merge(&remote, 120);
    assert_eq!(a.wall_ms, 150);
    assert_eq!(a.logical, 6);
}

#[test]
fn crdt_convergence_commutativity_idempotency_and_tombstones() {
    let c1 = CellCoord::new(1, 1).unwrap();
    let c2 = CellCoord::new(2, 1).unwrap();

    let mut alice = CrdtWorkbook::new("alice");
    let mut bob = CrdtWorkbook::new("bob");
    let mut carol = CrdtWorkbook::new("carol");

    let op1 = alice.set_cell(0, c1, CellValue::Number(10.0), None, 100);
    let op2 = bob.set_cell(0, c1, CellValue::Number(20.0), Some("=10+10".into()), 100);
    // bob > alice lexicographically at same wall_ms/logical, so op2 MUST win everywhere.
    let op3 = alice.set_cell(0, c2, CellValue::Text("hello".into()), None, 105);
    let op4 = bob.clear_cell(0, c2, 110);

    // Deliver in opposite orders + duplicate op2 to verify idempotency.
    alice.merge_ops(&[op2.clone(), op4.clone(), op2.clone()], 120);
    bob.merge_ops(&[op1.clone(), op3.clone()], 120);
    carol.merge_ops(&[op4, op2, op3, op1], 120);

    for peer in [&alice, &bob, &carol] {
        assert_eq!(peer.get_cell(0, c1), CellValue::Number(20.0));
        assert_eq!(peer.get_formula(0, c1), Some("=10+10"));
        assert_eq!(peer.get_cell(0, c2), CellValue::Empty);
        assert_eq!(peer.len(), 1);
    }
}

#[test]
fn sync_hub_delta_jsonl_roundtrip_and_presence_pruning() {
    let mut hub = SyncHub::new();
    let mut p1 = CrdtWorkbook::new("peer-1");
    let c1 = CellCoord::new(1, 1).unwrap();
    let op = p1.set_cell(0, c1, CellValue::Text("a\tb\nc".into()), Some("=1".into()), 500);

    let seq = hub.publish_op("room-1", op, 501);
    assert_eq!(seq, Some(0));

    let pulled = hub.pull_since("room-1", 0);
    let wire = encode_ops_jsonl(&pulled);
    let decoded = decode_ops_jsonl(&wire).unwrap();
    assert_eq!(decoded, pulled);

    let mut p2 = CrdtWorkbook::new("peer-2");
    assert_eq!(p2.merge_ops(&decoded, 502), 1);
    assert_eq!(p2.get_cell(0, c1), CellValue::Text("a\tb\nc".into()));
    assert_eq!(p2.get_formula(0, c1), Some("=1"));

    hub.update_presence(
        "room-1",
        PeerPresence {
            peer_id: "u1".into(),
            display_name: "Alice".into(),
            sheet: 0,
            active_cell: c1,
            color_hex: "#2B7FFF".into(),
            last_seen_ms: 1000,
        },
    );
    hub.update_presence(
        "room-1",
        PeerPresence {
            peer_id: "u2".into(),
            display_name: "OldBob".into(),
            sheet: 0,
            active_cell: c1,
            color_hex: "#FF5500".into(),
            last_seen_ms: 100,
        },
    );
    let active = hub.active_peers("room-1", 1200, 500);
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].peer_id, "u1");
}
