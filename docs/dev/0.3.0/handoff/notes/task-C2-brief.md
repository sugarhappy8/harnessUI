### Task C2: The chat's page, column and messages

**Files:**
- Modify: `src/styles.css` (`.app-backdrop`, any new utility), `src/components/ChatView.tsx` (widths and rhythm only), `src/components/MessageItem.tsx`, `src/components/Markdown.tsx`, their tests, the preview mock if a state is missing.

**Required look:**
1. **Page.** The chat's page is Studio's: grey (`--bg-subtle`) in light, `--bg` in dark, keeping the faint accent glow at the top. Cards and bubbles are `bg-surface` on it.
2. **Column.** The message list, the banners and the composer share one column of `max-w-4xl`. Turns are `space-y-5` apart.
3. **A reply.** Its text stays unframed at 15 px. Above it a small line: the brand mark at 18 px and, when the message knows which model wrote it, the model's name in `text-meta`. Below it the action buttons use `ICON_BUTTON`, show on hover and whenever focus is inside the message, and keep their labels.
4. **Your message.** A bubble at the right: `rounded-2xl rounded-br-md border border-accent/25 bg-accent/10 px-4 py-2.5 shadow-soft`, at most 80% of the column. Its edit form uses `BOX`, `PRIMARY_BUTTON` and `SECONDARY_BUTTON`.
5. **Markdown.** Headings use the named scale (`text-view-title`, `text-title`, `text-section`). A table sits in a `rounded-xl border border-border` frame with a `bg-bg-subtle` header row. A code block is `rounded-xl border border-border bg-bg-subtle` with its language in a small header line. A quote is `rounded-r-lg border-l-2 border-accent/40 bg-bg-subtle/60 px-3 py-1`. Keep `pre code` and the `hljs-*` classes.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: failing tests** where behaviour is touched (the action row is reachable by keyboard: focusing a button inside a message makes the row visible; the model line shows the name when known and only the mark when not).
- [ ] **Step 3: the code.**
- [ ] **Step 4: shoot "after", look, adjust.** Check 720×480 for overflow.
- [ ] **Step 5: checks and commit.**

