use agent_bridge::{BridgeError, BridgeSession, PermissionMode};

#[test]
fn sandbox_branch_isolation_and_read_only_safety() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);
    s.set_cell("A1", "10").unwrap();
    s.set_cell("B1", "=A1*2").unwrap();
    s.set_cell("C1", "=B1+5").unwrap();

    // Switch back to strict ReadOnly: agent can still propose edits in a sandbox branch!
    s.set_mode(PermissionMode::ReadOnly);
    assert_eq!(s.create_branch("ai-fix"), Ok(()));
    assert_eq!(s.create_branch("ai-fix"), Err(BridgeError::BranchExists));
    assert_eq!(s.list_branches(), vec!["ai-fix".to_owned()]);

    s.branch_set_cell("ai-fix", "A1", "25").unwrap();
    s.branch_set_cell("ai-fix", "D1", "=1/0").unwrap();
    s.branch_set_cell("ai-fix", "E1", "#REF!").unwrap();

    // Main workbook is completely untouched.
    assert_eq!(s.get_cell("A1"), "10");
    assert_eq!(s.get_cell("D1"), "");
    // Branch view reflects staged changes + fallback to main.
    assert_eq!(s.branch_get_cell("ai-fix", "A1").unwrap(), "25");
    assert_eq!(s.branch_get_cell("ai-fix", "B1").unwrap(), "=A1*2");

    // Diff detects formula changes, new errors, and transitive dependents B1 -> C1.
    let diff = s.diff_branch("ai-fix").unwrap();
    assert_eq!(diff.changes.len(), 3);
    assert!(diff.conflicts.is_empty());
    assert_eq!(diff.affected_dependents, vec!["B1".to_owned(), "C1".to_owned()]);
    assert!(diff.new_errors.contains(&("D1".to_owned(), "#DIV/0!".to_owned())));
    assert!(diff.new_errors.contains(&("E1".to_owned(), "#REF!".to_owned())));

    let json = diff.to_json();
    assert!(json.contains("\"branch\":\"ai-fix\"") && json.contains("#DIV/0!") && json.contains("\"B1\""));

    // Accept is blocked in ReadOnly mode until user authorizes write.
    assert_eq!(s.accept_branch("ai-fix"), Err(BridgeError::ReadOnlyMode));
}

#[test]
fn atomic_accept_single_undo_redo_and_reject() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);
    s.set_cell("A1", "1").unwrap();
    s.set_cell("B1", "2").unwrap();

    // Reject path: completely discards branch with zero effect on main or undo.
    s.create_branch("discard-me").unwrap();
    s.branch_set_cell("discard-me", "A1", "999").unwrap();
    s.reject_branch("discard-me").unwrap();
    assert_eq!(s.get_cell("A1"), "1");
    assert!(s.list_branches().is_empty());
    assert_eq!(s.reject_branch("discard-me"), Err(BridgeError::BranchNotFound));

    // Accept path: multiple edits merge as ONE Undo/Redo entry.
    s.create_branch("batch-ok").unwrap();
    s.branch_set_cell("batch-ok", "A1", "10").unwrap();
    s.branch_set_cell("batch-ok", "B1", "20").unwrap();
    s.branch_set_cell("batch-ok", "C1", "=A1+B1").unwrap();
    assert_eq!(s.accept_branch("batch-ok"), Ok(3));
    assert_eq!(s.get_cell("A1"), "10");
    assert_eq!(s.get_cell("B1"), "20");
    assert_eq!(s.get_cell("C1"), "=A1+B1");
    assert!(s.list_branches().is_empty());

    // ONE single undo reverts ALL 3 cells at once.
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(s.get_cell("A1"), "1");
    assert_eq!(s.get_cell("B1"), "2");
    assert_eq!(s.get_cell("C1"), "");

    // ONE single redo reapplies ALL 3 cells at once.
    assert_eq!(s.redo(), Ok(true));
    assert_eq!(s.get_cell("A1"), "10");
    assert_eq!(s.get_cell("B1"), "20");
    assert_eq!(s.get_cell("C1"), "=A1+B1");
}

#[test]
fn conflict_detection_and_partial_accept_range() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);
    s.set_cell("A1", "10").unwrap();
    s.set_cell("A2", "20").unwrap();
    s.set_cell("B1", "30").unwrap();

    s.create_branch("agent-pr").unwrap();
    s.branch_set_cell("agent-pr", "A1", "100").unwrap();
    s.branch_set_cell("agent-pr", "A2", "200").unwrap();
    s.branch_set_cell("agent-pr", "B1", "300").unwrap();

    // User manually edits B1 on main AFTER branch creation -> conflict on B1 only!
    s.set_cell("B1", "999").unwrap();

    let diff = s.diff_branch("agent-pr").unwrap();
    assert_eq!(diff.conflicts, vec!["B1".to_owned()]);
    assert_eq!(s.accept_branch("agent-pr"), Err(BridgeError::Conflict));
    // Main unchanged on conflict.
    assert_eq!(s.get_cell("A1"), "10");
    assert_eq!(s.get_cell("A2"), "20");
    assert_eq!(s.get_cell("B1"), "999");

    // Partial accept of non-conflicting range A1:A2 succeeds atomically.
    assert_eq!(s.accept_branch_range("agent-pr", "A1:A2"), Ok(2));
    assert_eq!(s.get_cell("A1"), "100");
    assert_eq!(s.get_cell("A2"), "200");
    assert_eq!(s.get_cell("B1"), "999");
    // Conflicting B1 remains staged in branch.
    assert_eq!(s.list_branches(), vec!["agent-pr".to_owned()]);

    // Single undo reverts both A1 and A2 without touching user's B1=999.
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(s.get_cell("A1"), "10");
    assert_eq!(s.get_cell("A2"), "20");
    assert_eq!(s.get_cell("B1"), "999");

    // Partial accept of conflicting cell still fails cleanly.
    assert_eq!(s.accept_branch_cells("agent-pr", &["B1"]), Err(BridgeError::Conflict));
    s.reject_branch("agent-pr").unwrap();
    assert!(s.list_branches().is_empty());
}

#[test]
fn jsonrpc_sandbox_branch_lifecycle() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);

    let r1 = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":1,"method":"create_branch","params":{"name":"feat"}}"#);
    assert!(r1.contains("\"result\":\"OK\""));

    let r2 = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":2,"method":"branch_set_cell","params":{"branch":"feat","ref":"A1","value":"42"}}"#);
    assert!(r2.contains("\"result\":\"OK\""));

    let r3 = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":3,"method":"diff_branch","params":{"branch":"feat"}}"#);
    assert!(r3.contains("\"branch\":\"feat\"") && r3.contains("\"after\":\"42\""));

    let r4 = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":4,"method":"accept_branch_range","params":{"branch":"feat","range":"A1:A1"}}"#);
    assert!(r4.contains("\"result\":1"));
    assert_eq!(s.get_cell("A1"), "42");
}

#[test]
fn jsonrpc_xray_and_recalc_heatmap() {
    let mut s = BridgeSession::new();
    s.set_mode(PermissionMode::ReadWrite);
    s.set_cell("A1", "10").unwrap();
    s.set_cell("B1", "20").unwrap();
    s.set_cell("C1", "=A1+B1").unwrap();
    s.set_cell("D1", "=C1+NOW()").unwrap();

    let xray = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":10,"method":"xray_formula","params":{"formula":"=SUM(A1:B1)+5"}}"#);
    assert!(xray.contains("\"final_value\":\"35\"") && xray.contains("\"error_origin\":null"));

    let hm = s.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":11,"method":"recalc_heatmap","params":{"top_n":2}}"#);
    assert!(hm.contains("\"duration_us\":") && hm.contains("\"volatile\":"));
}
