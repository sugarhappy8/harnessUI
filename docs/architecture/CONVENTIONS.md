# HarnessUI Engineering Conventions

## 1. Module Structure & Decomposition

### Facade + Sibling Submodule Pattern
Both Rust and TypeScript use a facade file plus sibling directory to decompose large modules without breaking external import paths or introducing case-collision issues:
- **Rust (2018+ module style):** `src-tauri/src/dto.rs` + `src-tauri/src/dto/{chat,runtime,compare,studio_runs,studio_models,tests}.rs` (avoid `mod.rs` for new modules).
- **TypeScript:** `src/lib/types.ts` + `src/lib/types/{common,chat,runtime,models,tools,connect,library}.ts`; `src/lib/words.ts` + `src/lib/words/{runtime,hardware,studio,models,voice,chat,connect,settings}.ts` (never add `foo/index.ts` alongside `foo.ts`).

### File-Size Guidelines (Advisory)
- **100–300 lines:** Focused helpers, DTO groups, UI primitives.
- **300–600 lines:** Standard production modules and feature components.
- **600–1,000 lines:** Cohesive complex workflows.
- **>1,000 lines:** Review for natural responsibility splits (e.g., extracting pure helpers, disk validation, history conversion, or large test suites into `<module>/tests.rs`).
- **>2,000 lines:** Keep only when architecturally cohesive and justified (e.g., tightly stateful runners/managers). `scripts/check_architecture.py` emits advisory warnings (non-blocking) for oversized production files.

## 2. Case-Insensitive Filesystem Safety
macOS and Windows default to case-insensitive filesystems. CI rejects any commit where:
- Two tracked file paths differ only by letter case, or
- Two TypeScript/JavaScript module basenames (without extension) in the same folder differ only by case (e.g., `Foo.ts` and `foo.tsx`).

## 3. Naming & Visibility
- **Rust:** Prefer private items by default, `pub(super)` for sibling submodules, `pub(crate)` for cross-module host internals, and `pub` only for crate APIs or Tauri command handlers.
- **DTOs:** Rust structs serialized over IPC use `#[serde(rename_all = "camelCase")]` and preserve backwards compatibility for older saved JSON via `#[serde(default)]` and `skip_serializing_if`.
- **Frontend copy:** All user-facing phrases live in `src/lib/words/*.ts`. Never render raw technical identifiers (`vulkan`, `Vulkan0`, `text_model`, `sd_cli`) to users.

## 4. Error Handling
- **Rust host:** Return `AppResult<T>` (`Result<T, AppError>` in `src-tauri/src/error.rs`). Every user-visible `AppError` provides a machine-readable `code`, plain-language `message`, and actionable `next_step`. Never leak secrets, tokens, or unapproved symlink targets in error strings.
- **Frontend:** Convert thrown IPC errors via `toErrorInfo` (`src/store/app.ts`) and present recovery actions in plain language.

## 5. UI, Styling & Accessibility
- Define semantic theme tokens and motion curves (`--ease-out`, `--ease-spring`) in `src/styles.css`.
- Keep all styles compliant with `src/styles.test.ts` (WCAG contrast in both Light and Dark themes, no fixed `px` font sizes `< 0.75rem`, unlayered `.btn-primary:focus-visible`, `text-danger-fg` on solid `bg-danger`).
- Use `.no-native-clear` instead of Tailwind `[&::-webkit-search-cancel-button]:hidden` (asserted by `SettingsDialog.test.tsx`).
- Keep Radix menu animations open-only so keyboard focus handoffs complete without delay.
- Respect `prefers-reduced-motion: reduce`.
