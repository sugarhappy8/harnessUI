### Task F2: A chat whose model is not loaded must not look ready

**Fixes:** bug hunt M1, m3, m8.

**Files:**
- Modify: `src/components/ChatView.tsx`, `src/components/RuntimeIndicator.tsx`, `src/components/ToolsPanel.tsx`, `src/store/app.ts` (only `newChat`'s choice of model), their tests. Words in `src/lib/words.ts` if a block fits.

**Required behaviour:**
1. For a chat on a local model, "ready", "starting" and "failed" apply only when the loaded model is this chat's model (`isLoadedNow` in `src/store/modelChange.ts` already answers that). Otherwise the header shows the not-loaded state with its Load action, and the message box is off with the reason "<model name> is not loaded. Choose Load at the top." The context meter, "Remembers about N words" and the Tools "unavailable" flag must not use another model's data.
2. While the chat's own model is loading, the reason reads "The model is still loading…", never "Choose a model to start chatting".
3. A new chat takes the loaded model when the open chat's model is not the loaded one.
4. In `ToolsPanel`, when tools are unavailable for the chat's model the switches are disabled and the token cost is hidden. The existing warning line stays.

- [ ] **Step 1: failing tests** for 1 to 4 in the components' existing test files (two local models A and B, A loaded, chat on B).
- [ ] **Step 2: the code.** Keep every pinned class token and `title` that `ChatView.test.tsx`, `RuntimeIndicator.test.tsx` and `UsageLine.test.tsx` assert.
- [ ] **Step 3: checks and commit.**

