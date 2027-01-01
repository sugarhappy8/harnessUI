# Testing & Verification Guide

Documents HarnessUI's multi-layer test pyramid, subsystem test locations, and CI validation commands.

## 1. Test Pyramid

| Layer | Runner | Scope | Typical Speed |
| --- | --- | --- | --- |
| **Typecheck & Lint** | `npm run typecheck && npm run lint` | Strict TypeScript (`tsc -b --noEmit`) + ESLint | ~15s |
| **Frontend Unit & Component** | `npm test` (Vitest + Testing Library + jsdom) | Components, Zustand stores, IPC helpers, UI copy, WCAG CSS contrast (`src/styles.test.ts`) | ~25s |
| **Rust Crate Unit Tests** | `cargo test -p <crate>` | Pure domain logic per crate (`policy`, `store`, `models`, `agent`, `tools`, `connect`, etc.) | 2s–45s per crate |
| **Tauri Host Unit Tests** | `cargo test -p app --lib` | DTO wire contracts, downloads, turns, approvals, Studio, Voice, Library, Backup (~2,290 tests) | ~1–4 min (incremental) |
| **Rust Static Analysis** | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` | Formatting and zero-warning clippy across all 16 crates | ~1–3 min |
| **Boundary & Docs Invariants** | `scripts/check-net.sh`, `scripts/check-spawn.sh`, `scripts/docs_test.py`, `scripts/check_architecture.py` | HTTP/spawn boundaries, 205 doc-to-code truth assertions, broken links, stale index, crate/TS cycles | ~10s total |
| **Visual Preview Harness** | `npm run preview:serve` (`e2e/preview/`) | Mocked desktop UI in a real browser (`?cantopen=1`, light/dark themes) | Instant |
| **End-to-End Suites** | `npm run e2e` (Playwright) & `e2e/scripted_agent.py` | Full webview + scripted agent flows | Several minutes |

## 2. Subsystem-to-Test Quick Map

| Subsystem | Targeted Commands |
| --- | --- |
| UI styles & contrast | `npx vitest run src/styles.test.ts` |
| UI copy (`src/lib/words/*`) | `npx vitest run src/lib/words` |
| ModelPicker & Models dialog | `npx vitest run src/components/ModelPicker src/components/models/` |
| ChatView & Composer | `npx vitest run src/components/ChatView src/components/Composer src/store/app` |
| Studio frontend | `npx vitest run src/components/studio/ src/store/studio` |
| Voice, Dictate & Talk | `npx vitest run src/store/voice.test.ts src/store/dictate.test.ts src/store/talk` |
| Settings dialog | `npx vitest run src/components/SettingsDialog.test.tsx` |
| DTO wire compatibility | `cargo test -p app --lib dto::` |
| Downloads & disk checks | `cargo test -p app --lib downloads::` |
| Turns, history & approvals | `cargo test -p app --lib turns::` |
| Policy & sandbox | `cargo test -p policy` |
| SQLite store & restore checks | `cargo test -p store` |
| Built-in tools & git fallback | `cargo test -p tools` |
| Agent loop & prompt sanitizer | `cargo test -p agent` |
| Connect pairing & tunnels | `cargo test -p connect` |
| Docs & architecture checks | `python3 -I scripts/docs_test.py && python3 -I scripts/check_architecture.py && python3 -I scripts/check_architecture_test.py` |

## 3. CI Workflow Checks (`.github/workflows/ci.yml`)

CI runs on pull requests and `main`:
1. **Case-collision check:** Fails if any two tracked files (or TS/JS module basenames without extension) differ only by case.
2. **Architecture & docs checks:** `scripts/docs_test.py`, `scripts/check_architecture.py`, `scripts/check_architecture_test.py`, `scripts/check-net.sh`, `scripts/check-spawn.sh`, `scripts/notices.py --check`.
3. **Frontend job:** `npm ci`, `npm run lint`, `npm run typecheck`, `npm test`, `npm run build`.
4. **Rust job:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, workspace tests.
5. **Installer builds (Windows, macOS):** workspace tests on each system, `tauri build`, and on macOS the same clippy command, for the code the Linux job does not build.

## 4. Platform-Specific & Manual Verification Notes

- **Real GPU inference, Metal/Vulkan/ROCm/CUDA offload, and local `sd-cli` / TTS / ASR binaries** are exercised on developer hardware and self-hosted release runners (macOS Apple Silicon + Windows x64).
- **Intel Mac (`x86_64`)** builds are not tested on physical hardware.
- **Connect multi-device relay tests** require two peers and an optional relay instance (see [docs/relay-guide.md](../relay-guide.md)).
