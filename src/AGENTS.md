# `src/` (React + TypeScript Frontend) — Agent Instructions

Extends root [AGENTS.md](../AGENTS.md). Consult [docs/architecture/UI_MAP.md](../docs/architecture/UI_MAP.md) and [docs/architecture/CONVENTIONS.md](../docs/architecture/CONVENTIONS.md).

## Architectural Rules

1. **Separation of concerns:**
   - `src/components/ui/`: reusable stateless/accessible UI primitives (Radix UI + Tailwind tokens).
   - `src/components/<domain>/`: feature-specific views (`models/`, `studio/`, `voice/`, `talk/`, `connect/`, `settings/`, `chat/`, `composer/`).
   - `src/store/`: domain-scoped Zustand stores (`app.ts`, `drafts.ts`, `downloads.ts`, `studio*.ts`, `voice.ts`, `talk.ts`, `dictate.ts`, `connect.ts`, `projects.ts`). Keep stores focused; avoid dumping unrelated domain state into `app.ts`.
   - `src/lib/ipc.ts`: single typed Tauri IPC boundary (never call `@tauri-apps/api/core` `invoke` directly from components).
   - `src/lib/types/` (`src/lib/types.ts` barrel): pure TypeScript wire & domain types (acyclic).
   - `src/lib/words/` (`src/lib/words.ts` barrel): plain user-facing copy — never expose raw internal IDs (`vulkan`, `Vulkan0`, `text_model`) in UI text.
2. **Trusted backend rule:** The frontend is untrusted UI. Never implement permission decisions, file-path authorization, or secret persistence in TypeScript.
3. **Styling & accessibility invariants (`src/styles.test.ts`):**
   - Use CSS custom properties from `src/styles.css` so both Light and Dark themes preserve WCAG contrast.
   - Avoid fixed `px` font sizes below `0.75rem`, keep `.btn-primary:focus-visible` unlayered, and avoid Tailwind `:hidden` pseudo-element classes on inputs (use `.no-native-clear` instead).
   - Preserve open-only animation rules on Radix menus so focus handoffs never stall.
4. **Case-collision safety:** Never create two files or module basenames differing only in letter case. Use `foo.ts` + `foo/*.ts` (no `foo/index.ts`).
5. **Validation:** Run `npm run typecheck && npm run lint`, targeted `npx vitest run <file>`, and `npm run build` for bundle checks.
