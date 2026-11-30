### Task X1: Join the two halves

Runs in the main checkout after every V and W task is merged.

**Files:**
- Create: `src/components/voice/api.wire.test.ts`. Modify: whatever the checks below show to be out of step.

**Required behaviour:**
1. A vitest reads `src/components/voice/api.ts` and `src-tauri/commands.list` and fails when a command the webview calls is not listed, or a listed `voice_` command has no wrapper.
2. A Rust test serialises one value of every Voice DTO and compares its JSON keys with the contract's field names (kept in one fixture file both sides read: `src/components/voice/contract.json`, written by this task from `types.ts`).
3. Run the real thing once: with the Soprano and Kokoro files installed through the app's own registration code in a scratch home (a Rust integration test behind the same env vars as `llama_voice.rs`), make a two-sentence clip with a built-in Kokoro voice and read its WAV label. If the cloning models are on disk (`.cache/models/voice/chatterbox-turbo-Q8_0.gguf`), also make a voice from a generated reference and a one-sentence clip with it. Record the timings.
4. The whole suite: `npm run lint`, `npm run typecheck`, `npx vitest run`, `npm run build`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` with `LLAMA_SERVER_BIN`, `TEST_GGUF`, `SD_CLI_BIN` and the two voice variables set as CI sets them, every script test CI runs, `bash scripts/check-spawn.sh`, `python3 scripts/notices.py --check`.

- [ ] **Step 1: the tests.**
- [ ] **Step 2: fix what is out of step.**
- [ ] **Step 3: checks and commit.**

# Part 3: the chat's look and a startup animation

**The owner's words:** "I like the way you made the studio look and would like if u could design and make the main chat look better, also a startup animation for the app." and "I care about appearance".

**The rule for every task in this part:** look and layout only. Every control keeps its behaviour, its words, its accessible name, its `title`, its `data-*` attributes and its place in the tab order. Class tokens that a test pins stay (the map lists them). Reuse Studio's constants from `src/components/ui/styles.ts` and `src/components/studio/styles.ts`; do not invent new strings where one exists. New keyframes go in `src/styles.css` beside `rise-in`, so the one reduced-motion block covers them.

**The map:** `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-chat.md`. Section 1 is Studio's design language with the class strings to reuse, section 2 the chat as it is, section 4 the tests that pin layout, section 5 startup, section 6 the ranked changes. Check each line reference against the code.

**Seeing it:** `e2e/preview/README.md` describes the preview harness (`npm run preview:serve`, `npm run preview:shoot`, `npm run preview:pairs`), which draws the real components over mock data in Chromium. For every task, shoot the chat before and after, in light and dark, at 1200×800 and at 720×480 (the smallest window), and look at the pictures yourself. Save them under `.cache/review-shots/0.3.0/<task>/` (git-ignored) and name them in your report. If the harness has no page for a state you changed (a tool call, an approval, an error, the welcome screen, a long reply with a table and code), add it to the harness's mock, not to the app.

