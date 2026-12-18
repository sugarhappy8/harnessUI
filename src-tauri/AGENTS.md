# `src-tauri/` (App Host) — Agent Instructions

Extends root [AGENTS.md](../AGENTS.md). Start from [NAVIGATING_CODE.md](../NAVIGATING_CODE.md) and [docs/architecture/IPC_MAP.md](../docs/architecture/IPC_MAP.md).

## Scope & Ownership

`src-tauri` (`app` crate) is the Tauri v2 composition root. It wires the 15 workspace crates into `AppState` (`src-tauri/src/state.rs`), registers IPC commands in `src-tauri/src/lib.rs`, emits events to the frontend, and hosts OS/window lifecycle hooks.

## Rules

1. **Preserve IPC wire contracts:** Keep every `#[tauri::command]` name, parameter shape, and DTO `#[serde(rename_all = "camelCase")]` serialization backwards-compatible (`src-tauri/src/dto/`). Keep `#[tauri::command]` functions in the module path registered in `lib.rs` (avoid re-exporting macro-generated `__cmd__*` shims across modules).
2. **Keep domain logic in `crates/*`:** Put reusable protocol, storage, policy, runtime, model, and tool logic in the corresponding crate under `crates/`. Use `src-tauri/src/` for state coordination, Tauri channels/events, and command adapters.
3. **Never weaken security boundaries:**
   - Approval IDs and scope clamping live in `approvals.rs` and `turns.rs`.
   - Webview network and navigation guards live in `webview_net.rs` and `navigation.rs`.
   - CSP and bundle entitlements live in `tauri.conf.json` and platform plist/entitlement files (asserted by `scripts/docs_test.py`).
4. **Module layout:** Use Rust 2018+ module style (`foo.rs` + `foo/*.rs`, not `foo/mod.rs`). Put large test suites in `foo/tests.rs` (`#[cfg(test)] mod tests;`).
5. **Validation:** After editing `src-tauri/`, run `cargo fmt --all --check`, `cargo clippy -p app --all-targets -- -D warnings`, `cargo test -p app --lib <module>::`, `bash scripts/check-net.sh`, `bash scripts/check-spawn.sh`, and `python3 -I scripts/docs_test.py`.
