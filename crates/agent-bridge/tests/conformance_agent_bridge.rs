use agent_bridge::{BridgeError, BridgeSession, PermissionMode};

#[test]
fn read_only_default_blocks_mutations() {
    let mut session = BridgeSession::new();
    assert_eq!(session.mode(), PermissionMode::ReadOnly);
    assert_eq!(session.get_cell("A1"), "");
    assert_eq!(session.set_cell("A1", "42"), Err(BridgeError::ReadOnlyMode));
    assert_eq!(session.clear_cell("A1"), Err(BridgeError::ReadOnlyMode));
    assert_eq!(session.undo(), Err(BridgeError::ReadOnlyMode));
    assert_eq!(session.redo(), Err(BridgeError::ReadOnlyMode));
    assert_eq!(session.get_cell("A1"), "");
}

#[test]
fn read_write_transactions_undo_and_redo() {
    let mut session = BridgeSession::new();
    session.set_mode(PermissionMode::ReadWrite);
    assert_eq!(session.set_cell("A1", "10"), Ok(()));
    assert_eq!(session.get_cell("A1"), "10");
    assert_eq!(session.set_cell("A1", "20"), Ok(()));
    assert_eq!(session.get_cell("A1"), "20");
    assert_eq!(session.set_cell("B2", "=A1*2"), Ok(()));
    assert_eq!(session.list_cells(), vec![("A1".into(), "20".into()), ("B2".into(), "=A1*2".into())]);

    assert_eq!(session.undo(), Ok(true)); // reverts B2
    assert_eq!(session.get_cell("B2"), "");
    assert_eq!(session.undo(), Ok(true)); // reverts A1 -> 10
    assert_eq!(session.get_cell("A1"), "10");
    assert_eq!(session.redo(), Ok(true)); // reapplies A1 -> 20
    assert_eq!(session.get_cell("A1"), "20");
    assert_eq!(session.clear_cell("A1"), Ok(()));
    assert_eq!(session.get_cell("A1"), "");
    assert_eq!(session.undo(), Ok(true)); // restores A1 -> 20
    assert_eq!(session.get_cell("A1"), "20");

    // Validation
    assert_eq!(session.set_cell("", "1"), Err(BridgeError::InvalidParams));
    assert_eq!(session.set_cell("A1\0", "1"), Err(BridgeError::InvalidParams));
}

#[test]
fn mcp_jsonrpc_dispatch_and_payload_guard() {
    let mut session = BridgeSession::new();
    let init = session.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#);
    assert!(init.contains("2024-11-05"));
    let tools = session.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    assert!(tools.contains("get_cell") && tools.contains("set_cell") && tools.contains("undo"));
    assert!(
        tools.contains("get_outline")
            && tools.contains("read_range_compact")
            && tools.contains("patch_cells")
    );
    assert!(tools.contains("commands/list") && tools.contains("commands/exec"));
    assert_eq!(session.tools_list().len(), 23);

    let denied = session.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":3,"method":"set_cell","params":{"ref":"A1","value":"9"}}"#);
    assert!(denied.contains("-32001") && denied.contains("READ_ONLY_MODE"));

    let unknown = session.handle_jsonrpc(r#"{"jsonrpc":"2.0","id":4,"method":"drop_db"}"#);
    assert!(unknown.contains("-32601"));

    let empty = session.handle_jsonrpc("");
    assert!(empty.contains("-32700"));

    let huge = " ".repeat(1_048_577);
    let too_big = session.handle_jsonrpc(&huge);
    assert!(too_big.contains("-32700"));
}
