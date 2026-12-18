# Dependency Graph & Architectural Boundaries

Automatically verified on every commit by `python3 -I scripts/check_architecture.py`, `bash scripts/check-net.sh`, and `bash scripts/check-spawn.sh`.

## 1. Rust Workspace Crate Dependency Graph

The workspace contains **16 crates** (`15` under `crates/` + `app` under `src-tauri/`) organized into strict acyclic layers:

| Layer | Crate | Direct Internal Runtime Dependencies | Direct Internal Dev Dependencies |
| --- | --- | --- | --- |
| **L0 (Leaf)** | `net` | *(none)* | *(none)* |
| **L0 (Leaf)** | `policy` | *(none)* | *(none)* |
| **L0 (Leaf)** | `store` | *(none)* | *(none)* |
| **L0 (Leaf)** | `usage` | *(none)* | *(none)* |
| **L0 (Leaf)** | `voice` | *(none)* | *(none)* |
| **L0 (Leaf)** | `connect` | *(none)* | `agent`, `net` |
| **L1** | `models` | `net` | *(none)* |
| **L1** | `runtime` | `net` | `voice` |
| **L1** | `search` | `net` | `search` |
| **L2** | `mcp-host` | `net`, `policy`, `runtime` | *(none)* |
| **L3** | `computer` | `mcp-host`, `policy` | *(none)* |
| **L3** | `tools` | `mcp-host`, `policy`, `runtime` | *(none)* |
| **L3** | `agent` | `mcp-host`, `net`, `policy`, `runtime` | *(none)* |
| **L3** | `browser` | `mcp-host`, `net`, `policy`, `runtime` | `browser`, `mcp-host`, `policy` |
| **L3** | `reverse` | `mcp-host`, `models`, `net`, `policy`, `runtime` | *(none)* |
| **L4 (Host)** | `app` (`src-tauri`) | all 15 crates | `models` |

### Enforced Crate Boundary Rules
1. **Acyclicity:** Zero cycles permitted across runtime crate dependencies.
2. **Leaf purity:** `net`, `policy`, `store`, `usage`, `voice`, and `connect` must never add runtime dependencies on any other workspace crate.
3. **No upward dependency on `app`:** No crate in `crates/` may depend on `src-tauri` (`app`).
4. **No direct SQLite in feature crates:** Only `crates/store` owns SQLite access (`rusqlite`); feature crates accept domain data or traits and `src-tauri` coordinates persistence.
5. **Single HTTP client (`scripts/check-net.sh`):** No crate outside `crates/net` may construct raw `reqwest::Client` instances.
6. **Controlled process spawning (`scripts/check-spawn.sh`):** Process spawning outside `crates/runtime` is checked and strictly allow-listed.

---

## 2. Frontend Module Layering (`src/`)

```mermaid
flowchart LR
    TYPES["src/lib/types/*"]
    WORDS["src/lib/words/*"]
    UTIL["src/lib/{format,shortcut,abilities,...}"]
    IPC["src/lib/ipc.ts"]
    STORES["src/store/*.ts"]
    UI["src/components/ui/*"]
    FEAT["src/components/**"]

    TYPES --> WORDS & IPC & STORES & FEAT
    UTIL --> WORDS & STORES & FEAT
    WORDS --> STORES & FEAT
    IPC --> STORES & FEAT
    STORES --> FEAT
    UI --> FEAT
```

### Internal Submodule DAGs
- **`src/lib/types/`** (re-exported via `src/lib/types.ts`):
  - `common.ts` ← `models.ts` ← `runtime.ts`
  - `common.ts` + `connect.ts` ← `chat.ts`
  - `tools.ts`, `connect.ts`, `library.ts` (independent leaves)
- **`src/lib/words/`** (re-exported via `src/lib/words.ts`):
  - `runtime.ts` ← `hardware.ts` ← `studio.ts` ← `models.ts` ← `voice.ts`
  - `models.ts` ← `settings.ts`
  - `runtime.ts` ← `chat.ts`
  - `connect.ts` (independent leaf)

### Enforced Frontend Boundary Rules
1. **Zero circular imports** within `src/lib/` and `src/store/` (checked by `scripts/check_architecture.py`).
2. **Single IPC wrapper:** Components and stores call `src/lib/ipc.ts`, not raw `@tauri-apps/api/core` `invoke`.
3. **Pure UI primitives:** `src/components/ui/` must not import domain stores (`src/store/*`) or `src/lib/ipc.ts`.
4. **Pure type modules:** `src/lib/types/*` must contain only types/interfaces with zero runtime imports of stores, components, or IPC.
