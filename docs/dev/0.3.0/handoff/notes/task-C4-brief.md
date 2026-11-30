### Task C4: The chat's header, the model chip, the sidebar and the workbench

Do this after Task C3, in the same checkout.

**Files:**
- Modify: `src/components/ChatView.tsx` (the header), `src/components/ModelPicker.tsx`, `src/components/Sidebar.tsx`, `src/components/Workbench.tsx`, their tests.

**Required look:**
1. **Header buttons** (Thinking, System prompt, Panel and their neighbours) look like Studio's top-bar toggles: `h-8 rounded-lg border border-border bg-surface px-2.5 text-sm font-medium shadow-soft hover:border-border-strong hover:bg-bg-muted aria-pressed:border-accent/40 aria-pressed:bg-accent/10 aria-pressed:text-accent aria-pressed:shadow-none` with `FOCUS_RING`. Change colours, radius and padding only: the header's children keep their order and every class token `ChatView.test.tsx` pins, and every `title` stays.
2. **The model picker's trigger** looks like Studio's model chip: `rounded-full bg-bg-muted/70 hover:bg-bg-muted` at `h-8`, with a small dot (`size-2 rounded-full`, `bg-success` when the model is loaded, `bg-fg-muted/40` when not). Keep `min-w-[9.75rem]`, `data-model-name` and its `line-clamp-1 break-all`.
3. **Sidebar.** The current chat's row gets `bg-surface shadow-soft` in light (its accent bar stays), group labels use `text-meta`, icon buttons use `ICON_BUTTON`, the delete dialog's buttons use Studio's buttons. Keep what `Sidebar.test.tsx` pins.
4. **Workbench.** `bg-surface` with `border-l border-border`; its tabs are the segmented control (`flex gap-0.5 rounded-lg bg-bg-muted p-0.5 text-fg-muted`, active tab `rounded-md bg-surface font-medium shadow-soft`). Keep the roles and labels.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot "after", look, adjust.**
- [ ] **Step 4: checks and commit.**
