### Task F3: A refused send must not lose the message

**Fixes:** bug hunt M2, m1, m2, and the Stop part of m6. Do this after Task F2, in the same checkout.

**Files:**
- Modify: `src/components/Composer.tsx`, `src/components/ChatView.tsx` (the Composer's props and the Stop call), `src/components/MessageItem.tsx` (edit and resend), `src/store/app.ts` (`send`, `stop`, per-chat drafts), their tests.

**Required behaviour:**
1. `send` in the store resolves to `true` only when the backend accepted the message, and `false` on any refusal or when a reply is already running. The Composer clears the text, pictures, documents and chips only on `true`. On `false` everything stays as typed and the existing error banner shows the reason.
2. Edit and resend keeps its box open with the edited text when the resend is refused.
3. A local chat whose loaded model has no vision (`runtime.vision === false` while ready) shows "This model can't read pictures" under attached pictures and Send is off with that reason. Attaching documents is unaffected.
4. Drafts are per chat: text, chips, pictures and documents typed in chat A are not shown in chat B, and come back when A is opened again. They do not need to survive a restart.
5. Dropping more than the document limit shows the same kind of "only the first N were added" notice pictures get. One unreadable file in a drop no longer discards the readable ones (`Promise.allSettled`).
6. A failed Stop shows the error instead of nothing.

- [ ] **Step 1: failing tests** for 1 to 6.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

