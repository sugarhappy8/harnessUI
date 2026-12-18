# `crates/` (Internal Rust Crates) — Agent Instructions

Extends root [AGENTS.md](../AGENTS.md). Consult [docs/architecture/DEPENDENCIES.md](../docs/architecture/DEPENDENCIES.md) before adding any crate dependency.

## Layering & Dependency Rules

1. **Maintain the strict crate DAG:**
   - **Layer 0 (Leaf):** `net`, `policy`, `store`, `usage`, `voice`, `connect` must have **zero** runtime dependencies on other internal crates.
   - **Layer 1:** `models`, `runtime`, `search` may depend only on `net`.
   - **Layer 2–3:** `mcp-host`, `tools`, `agent`, `browser`, `computer`, `reverse` may depend only on lower layers (never on `app` / `src-tauri`, and never cyclically).
2. **Enforce single boundaries:**
   - Every outbound HTTP call must go through `crates/net` (`bash scripts/check-net.sh`).
   - Process spawning must obey `bash scripts/check-spawn.sh`.
   - Do not add a new crate unless it establishes a clear reusable architectural boundary.
3. **Database compatibility (`crates/store`):**
   - Schema changes in `crates/store/src/schema.rs` must be strictly forward-only migrations that preserve existing user conversations, models, settings, and backups.
   - Update `crates/store/src/restore_check.rs` whenever backup-restorable tables change.
4. **Visibility & testing:** Keep internal helpers private (`pub(crate)` or `pub(super)`), place large unit test modules in `<module>/tests.rs` (or `<module>/<name>_tests.rs`), and run `cargo test -p <crate>` + `cargo clippy -p <crate> --all-targets -- -D warnings`.
