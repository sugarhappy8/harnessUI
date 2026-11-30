### Task F6: Small things that fail quietly

**Fixes:** bug hunt m5, m6 (the parts not in F1 and F3), m7. Do this after Task F1, in the same checkout.

**Files:**
- Modify: `src/components/Sidebar.tsx`, `src/components/SettingsDialog.tsx` (the Updates section), `src/components/studio/EmptyStates.tsx`, `src/components/Welcome.tsx`, `src/store/app.ts` only for `setSearch`'s dropped rejection if Task F3 has not already fixed it (check first), their tests.

**Required behaviour:**
1. A chat's Rename and Delete buttons in the sidebar can be reached with the keyboard: they stay in the tab order and become visible on focus (`opacity`, not `display: none`). Keep the classes `Sidebar.test.tsx` pins.
2. A failed rename or delete of a chat, a failed open from Studio's empty state, and a failed update-status read each show the app's error notice instead of nothing. The Updates section shows "Couldn't check for updates." with *Try again* instead of vanishing.
3. Welcome's footer no longer says "Every action needs your approval" beside text about *Allow all*. It says: "It asks before it changes anything, unless you choose Allow all or Full access."

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

