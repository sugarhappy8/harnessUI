# Security Architecture Index

> Root [SECURITY.md](../../SECURITY.md) is the authoritative public security specification asserted by `scripts/docs_test.py`. This document maps every security boundary directly to its enforcing source files and automated checks so developers and AI agents never bypass them.

## Trust Model

- **Trusted core:** The Rust backend (`src-tauri/` + `crates/*`) enforces all policy, approval, file-path, process-spawn, network, crypto, and persistence invariants.
- **Untrusted inputs:**
  - Model outputs (text, reasoning, tool-call arguments)
  - External content (files read by tools, web search/fetch pages, MCP server outputs, browser DOM, skills, attachments)
  - Frontend IPC parameters (validated and clamped in Rust even though the frontend is bundled)

## Security Boundaries & Enforcing Modules

| Security Domain | Enforcing Modules | Key Guarantees | Automated Verification |
| --- | --- | --- | --- |
| **Permission & Sandbox Policy** | `crates/policy/src/*`, `src-tauri/src/permissions.rs` | Approved folder containment, symlink canonicalization, command allow/deny rules, Allow-all risky-action exclusions, Full-access app-folder protection. | `cargo test -p policy`, `crates/tools/tests/allow_all.rs` |
| **Approval Cards & Clamping** | `src-tauri/src/approvals.rs`, `src-tauri/src/turns.rs` | Random Rust-generated approval IDs sent only to main window; `clamp_approval_for_card` prevents forged `allowInternetOnce` or `allowForChat` escalation; policy is read-only to the agent loop. | `src-tauri/src/turns/tests.rs` (`internet_approval_tests`) |
| **Single Network Boundary & Ledger** | `crates/net/src/*`, `src-tauri/src/commands.rs` (`list_network_contacts`) | Every outbound HTTP request passes through `crates/net` and records timestamp, reason, and host (no body/paths/keys) in memory only. | `bash scripts/check-net.sh`, `cargo test -p net` |
| **Process Spawn & OS Confinement** | `crates/runtime/src/*`, `src-tauri/src/toolset.rs` | All spawned inference/tool processes go through sanctioned paths; macOS Seatbelt confines child processes by default unless user explicitly opts out. | `bash scripts/check-spawn.sh`, `cargo test -p runtime` |
| **Prompt Injection Defense** | `crates/agent/src/prompt.rs` | Tool outputs, attachments, skills, and summaries are wrapped and defanged against spoofed `<pinned_instructions>`, `<agent_instructions>`, `<tool_output>`, `[App note]`, and hidden Unicode/control tag splitting. | `cargo test -p agent` (`prompt::tests`) |
| **Git Tool Hardening** | `crates/tools/src/git.rs`, `crates/tools/src/git/fallback_tests.rs` | Hooks never execute; push always asks and redacts credentials in cards; filter-driver repos are refused; libgit2 network ops run in an isolated worker process; cannot write into skill folders. | `cargo test -p tools git::` |
| **Webview CSP & Navigation** | `src-tauri/tauri.conf.json`, `src-tauri/src/webview_net.rs`, `src-tauri/src/navigation.rs`, `src/lib/trustedTypes.ts` | Strict CSP, webview navigation guard, Trusted Types policy, and Artifact iframe script gating (`allow_artifact_scripts`). | `python3 -I scripts/docs_test.py` |
| **Secrets & Keychain** | `crates/store/src/secrets.rs`, `src-tauri/src/providers.rs`, `src-tauri/src/git_cmd.rs` | Provider API keys, HF tokens, Git tokens, Search keys, and Connect keys live in OS keychain, never serialized in logs or debug output. | `cargo test -p store`, `src-tauri/src/voice/dto.rs` debug redaction tests |
| **Backup & SQLite Restore** | `crates/store/src/restore_check.rs`, `src-tauri/src/restore_rules.rs`, `src-tauri/src/backup/*` | Rejects tampered SQLite backups containing unexpected triggers, views, virtual tables, or non-app tables before replacing the live DB. | `cargo test -p store restore_check` |
| **Hands Free Desktop Control (v0.8.5)** | `src-tauri/src/handsfree/{mod,loop_runner,commands,window}.rs`, `crates/computer/src/server_handsfree.rs`, `src-tauri/capabilities/handsfree.json`, `src-tauri/src/windows.rs` | Scoped pill capability (`handsfree.json`), microphone-only media policy (no artifact frames, no QR camera scan gate), all input routed through `ComputerServer::plan_handsfree_action` / `run_handsfree_action` (`InputGuard`, self-app & pill refusal, sensitive-app/system-shortcut/file-delete confirmation gate), mouse-takeover auto-pause, Double-Esc + global Stop hotkey. | `cargo test -p computer server_handsfree`, `cargo test -p app --lib handsfree` |
| **Audit Trail & Deletion Redaction** | `crates/store`, `src-tauri/src/chat.rs`, `src-tauri/src/permissions.rs` | Every tool call writes an `audit_log_v2` row; deleting a chat redacts tool arguments, previews, notes, and result summaries while preserving timestamp/tool/decision. | `cargo test -p store`, `src-tauri/src/turns/tests.rs` |
| **Voice Privacy & Consent** | `src-tauri/src/voice/*`, `src-tauri/src/mic_permission.rs`, `src-tauri/entitlements*.plist` | macOS entitlement requests microphone only; local engines bind loopback; voice cloning requires explicit recorded consent; audio never leaves the device. | `python3 -I scripts/docs_test.py` |
| **Connect Peer Encryption** | `crates/connect/src/*`, `src-tauri/src/connect/*` | SPAKE2 authenticated pairing, end-to-end QUIC/TLS 1.3 encryption (`iroh`), blinded mDNS discovery, opt-in relay. | `cargo test -p connect` |

## Non-Negotiable Rules for Modifications

1. Never implement an authorization check solely in `src/` (TypeScript).
2. Never add `reqwest::Client::new()` or `reqwest::Client::builder()` outside `crates/net`.
3. Never spawn a subprocess via `std::process::Command` or `tokio::process::Command` without verifying `scripts/check-spawn.sh`.
4. Never weaken or skip assertions in `scripts/docs_test.py` — update the code and docs together only when an intentional security-reviewed contract change occurs.
