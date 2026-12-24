---
name: clone-module
description: Execute the full clean-room loop (spec -> firewall -> tests -> build -> oracle) for one ClearGrid module.
---
# Clean-Room Module Workflow
For target module `<module>`:
1. Run `analyst` -> `spec/<module>.md`, `contracts/<module>.json`, synthetic fixtures.
2. Run `firewall` -> stop until `PASS`.
3. Create failing `tests/conformance/conformance_<module>.rs` from `contracts/<module>.json`.
4. Run `builder` in isolated git worktree (`workspace="branch"`) until `cargo test --workspace` passes.
5. Run `oracle` -> `python tools/oracle_diff.py --module <module>`.
6. Loop `spec/diffs/<module>.md` back to `builder` until `0 mismatches` (circuit breaker: max 5 retries per mismatch, then log to `spec/diffs/blocked.md`).
7. Mark `<module>` `[x]` in `ROADMAP.md` with exact test/oracle counts.
