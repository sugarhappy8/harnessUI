# HarnessUI Extension Guide

Step-by-step checklists for extending HarnessUI cleanly while preserving security boundaries, backwards compatibility, and documentation integrity.

---

## 1. Adding a New Tauri IPC Command

1. **Define wire DTOs** in the matching `src-tauri/src/dto/<domain>.rs` submodule (using `#[serde(rename_all = "camelCase")]` and `#[serde(default)]` for optional fields) and re-export from `src-tauri/src/dto.rs`.
2. **Implement domain logic** in the appropriate crate under `crates/` if reusable, keeping `src-tauri/src/<module>.rs` focused on `AppState` coordination and `AppResult<T>` error mapping.
3. **Register the command** in `tauri::generate_handler![...]` inside `src-tauri/src/lib.rs`.
4. **Add TypeScript types** in `src/lib/types/<domain>.ts` (re-exported via `src/lib/types.ts`).
5. **Expose a typed wrapper** in `src/lib/ipc.ts` (never call `invoke` directly from components).
6. **Add unit tests** on both Rust (`cargo test -p app --lib`) and frontend (`npx vitest run`), then regenerate the index (`python3 -I scripts/gen_codebase_index.py`).

---

## 2. Adding a New Built-In Agent Tool

1. **Implement the tool** in `crates/tools/src/` (or an opt-in feature crate if it introduces a new external dependency).
2. **Enforce policy in `crates/policy`:** Define its permission class (read-only, workspace-write, network, or always-ask) and ensure every path argument is canonicalized against approved folders.
3. **Wire registration** in `src-tauri/src/toolset.rs` and `src-tauri/src/tool_catalog.rs`.
4. **Add plain-language UI copy** in `src/lib/words/chat.ts` (`TOOL_NAMES`) so tool cards never show raw snake_case names.
5. **Verify security:** Add tests in `crates/policy`, `crates/tools`, and `src-tauri/src/turns/tests.rs` verifying denied paths, approval cards, and audit log rows.

---

## 3. Adding a New Model Provider (Cloud or Local Network)

1. **Implement the HTTP streaming adapter** in `crates/agent/src/` using **`crates/net`** exclusively (verify with `bash scripts/check-net.sh`).
2. **Add provider kind & validation** in `src-tauri/src/providers.rs` and keychain secret storage via `crates/store/src/secrets.rs`.
3. **Preserve cloud visibility:** Ensure internet-hosted endpoints populate `cloud_host` on `ChatDto` / `ModelOption` so the UI displays the "Cloud" badge accurately.
4. **Wire Settings UI** in `src/components/settings/Endpoints.tsx` and copy in `src/lib/words/`.

---

## 4. Adding a Local Model Engine or Runtime Pack

1. **Add binary discovery, argument builder, and health probe** inside `crates/runtime/src/` (respecting `bash scripts/check-spawn.sh` and macOS Seatbelt confinement).
2. **Register pack download & checksum metadata** in `src-tauri/src/packs_cmd.rs` and `src-tauri/src/downloads.rs` (disk-room checks happen automatically via `downloads/disk.rs`).
3. **Coordinate GPU memory** through `src-tauri/src/gpu_lease.rs` so Chat, Studio, and Voice do not fight over VRAM.

---

## 5. Adding a Database Table or Column

1. Add an idempotent, forward-only migration in `crates/store/src/schema.rs`.
2. Add typed actor commands in `crates/store/src/actor.rs`.
3. Update backup validation in `crates/store/src/restore_check.rs` and `src-tauri/src/restore_rules.rs`.
4. Add upgrade-path unit tests in `crates/store` and update [DATABASE_SCHEMA.md](DATABASE_SCHEMA.md).

---

## 6. Keeping Navigation & Architecture Checks Green

After any structural change (new file, moved module, new crate dependency, new IPC command, or new feature):
```bash
python3 -I scripts/gen_codebase_index.py
python3 -I scripts/check_architecture.py
python3 -I scripts/check_architecture_test.py
python3 -I scripts/docs_test.py
```
