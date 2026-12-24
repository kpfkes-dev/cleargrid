# Spec: `agent-bridge`

Clean-room specification for ClearGrid's built-in MCP server & JSON-RPC 2.0 API (`read_only` default, undoable transactional edits).

## Clean-Room Sources
- Public JSON-RPC 2.0 specification and Model Context Protocol (`2024-11-05`) lifecycle/tools semantics.
- Zero proprietary code, UI copy, or trademarks.
- `#![forbid(unsafe_code)]`, zero stubs, zero external runtime dependencies.

## Security & Permission Model
- Default mode on `BridgeSession::new()` is **`PermissionMode::ReadOnly`**.
- Mutating operations (`set_cell`, `clear_cell`, `undo`, `redo`) are strictly rejected in `ReadOnly` mode with JSON-RPC error code `-32001` (`READ_ONLY_MODE`).
- Cell reference validation rejects empty strings, control characters, and lengths > 64 bytes.
- Request size guard rejects payloads > 1,048,576 bytes.

## Supported Methods
1. `initialize` — returns MCP server info and `protocolVersion: "2024-11-05"`.
2. `tools/list` — lists available spreadsheet tools (`get_cell`, `list_cells`, `get_mode`, `set_cell`, `clear_cell`, `undo`, `redo`).
3. `get_mode` — returns `"read_only"` or `"read_write"`.
4. `get_cell` — returns stored value/formula for `ref` (empty string if unset).
5. `list_cells` — returns sorted `ref=value` comma-joined snapshot.
6. `set_cell` — pushes reversible delta onto `undo_stack`, clears `redo_stack`, sets `ref` to `value`.
7. `clear_cell` — pushes reversible delta onto `undo_stack`, clears `redo_stack`, removes `ref`.
8. `undo` — pops last delta from `undo_stack`, restores prior state, pushes inverse onto `redo_stack`.
9. `redo` — pops last delta from `redo_stack`, reapplies state, pushes inverse onto `undo_stack`.

## Error Codes
- `-32700`: Parse error (empty / malformed JSON-like envelope)
- `-32601`: Method not found
- `-32602`: Invalid params (missing/invalid `ref`)
- `-32001`: `READ_ONLY_MODE` (write attempted while read-only)
