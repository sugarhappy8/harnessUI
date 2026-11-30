### Task C3: The composer, the cards and the welcome screen

Do this after Task C2, in the same checkout.

**Files:**
- Modify: `src/components/Composer.tsx`, `src/components/ToolCallCard.tsx`, `src/components/ApprovalCard.tsx`, `src/components/ErrorBanner.tsx`, `src/components/Welcome.tsx` (and the empty-chat state beside it), their tests, the preview mock if a state is missing.

**Required look:**
1. **Composer.** One `composer rounded-2xl p-2.5` card in the `max-w-4xl` column, in two rows like Studio's. Row 1: attached pictures, documents and chips (inside the card), then the text box at `text-[15px] leading-relaxed`. Row 2: at the left the attach button and the existing menus as `ICON_BUTTON` or `COMPOSER_CHIP`, in today's order; at the right Send as `btn-primary size-9 rounded-full` with its icon, and Stop in the same place and shape. The hint line sits under the card: `mt-1.5 truncate px-3 text-center text-meta`. Keep `data-composer` on the outer element, the text box as the first `textarea` in the page, and every role and label `Composer.test.tsx` and the e2e scripts use (map section 4).
2. **Tool calls, approvals, errors.** Each is a Studio card: `rounded-2xl border border-border bg-surface p-4 shadow-soft`, its header with `FOCUS_RING`, its `pre` blocks `rounded-lg border border-border bg-bg-subtle`, its buttons `PRIMARY_BUTTON`, `SECONDARY_BUTTON` or `CARD_BUTTON`. Keep the number and order of `pre` elements and the `aria-disabled` behaviour the tests check.
3. **Welcome and the empty chat.** Studio's empty-state look: cards `rounded-2xl p-4 shadow-soft`, an icon tile `grid size-10 place-items-center rounded-xl bg-accent/10 text-accent`, titles in `text-title`, the ideas in a `gap-3` grid.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: the code** (tests change only where they pin a class that this task replaces on purpose; say which).
- [ ] **Step 3: shoot "after", look, adjust.**
- [ ] **Step 4: checks and commit.**

