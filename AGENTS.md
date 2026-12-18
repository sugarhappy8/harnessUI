# HarnessUI — AI Coding Agent Instructions

This file governs every AI coding agent working in the HarnessUI repository.
Subsystem-specific guidance lives in [src-tauri/AGENTS.md](src-tauri/AGENTS.md), [crates/AGENTS.md](crates/AGENTS.md), and [src/AGENTS.md](src/AGENTS.md). Those files refine these rules for their subtree and must never contradict them.

## Mandatory Working Protocol

1. **Read [NAVIGATING_CODE.md](NAVIGATING_CODE.md) first** before making substantial changes or scanning unrelated directories.
2. **Identify the owning subsystem and its documentation** under `docs/architecture/` (and root [ARCHITECTURE.md](ARCHITECTURE.md) / [SECURITY.md](SECURITY.md) when touching contracts or security invariants).
3. **Inspect the existing implementation and associated tests** before designing edits. Never rely on changelogs or README summaries to infer implementation status.
4. **Reuse existing functionality** instead of duplicating helpers, DTOs, copy constants, UI primitives, or backend checks.
5. **Modify only the necessary modules** for the task at hand. Keep changes focused, minimal, and cohesive.
6. **Respect subsystem boundaries:**
   - All outbound HTTP must go through `crates/net` (`bash scripts/check-net.sh`).
   - Process spawning must stay inside sanctioned runtime boundaries (`bash scripts/check-spawn.sh`).
   - Keep the Rust workspace crate dependency graph strictly acyclic (see [docs/architecture/DEPENDENCIES.md](docs/architecture/DEPENDENCIES.md)).
   - Avoid circular imports in `src/lib/` and `src/store/`, and keep business/security logic out of pure visual React components.
7. **Preserve security and permission enforcement:**
   - Never move security checks, path confinement, command rules, or approval resolution into the frontend.
   - Never weaken CSP (`src-tauri/tauri.conf.json`), `crates/policy`, `crates/store/src/restore_check.rs`, or `scripts/docs_test.py` invariants.
8. **Preserve backwards compatibility:**
   - Keep Tauri IPC command names, event payloads, DTO camelCase wire shapes, SQLite schema compatibility, config/setting keys, downloaded model files, and Connect/remote protocols backwards-compatible unless an explicit migration is documented and tested.
   - Respect cross-platform case-insensitive filesystems: never create two paths or TS module basenames that differ only by letter case.
9. **Add appropriate tests** for every behavior change, bug fix, or refactored boundary (co-located Vitest tests for frontend, Rust unit/integration tests for backend/crates).
10. **Run relevant validation commands** before finishing:
    - Frontend: `npm run typecheck && npm run lint && npm test`
    - Rust: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` + targeted `cargo test -p <crate>`
    - Invariants: `bash scripts/check-net.sh && bash scripts/check-spawn.sh && python3 -I scripts/docs_test.py && python3 -I scripts/check_architecture.py`
11. **Update navigation documentation and regenerate the index** whenever modules move, split, or expose new commands/features:
    - Update `NAVIGATING_CODE.md` and affected files in `docs/architecture/`.
    - Run `python3 -I scripts/gen_codebase_index.py` so `docs/architecture/codebase-index.json` stays fresh.
12. **Never present incomplete or untested implementations as verified functionality.** Explicitly state what was run, what passed, and any platform-specific or unexecuted checks.

## Module Decomposition Guidelines

- Use file size as a design signal, not a rigid rule:
  - 100–300 lines: focused utilities and components
  - 300–600 lines: typical production modules
  - 600–1,000 lines: complex cohesive modules
  - >1,000 lines: consider splitting by clear responsibility
  - >2,000 lines: justify why it stays cohesive
- Prefer facade + sibling submodule directories (`foo.rs` + `foo/*.rs`, `foo.ts` + `foo/*.ts`) to keep external import paths stable and prevent case-collision issues.
- Do not suppress compiler errors, skip/delete failing tests, or introduce speculative abstractions.
