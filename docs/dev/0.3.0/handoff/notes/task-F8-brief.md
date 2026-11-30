### Task F8: A Studio page's summary and file names, and the test that flaked

**Fixes:** known items D15 and D14. Runs in the main checkout after Task F7.

**Files:**
- Modify: the Studio model detail components and the Rust that builds their summary and choices (find them from D15's evidence), `src-tauri/src/studio/lane.rs` and its test for D14, their tests.

**Required behaviour:**
1. D15: a Studio model's summary never shows raw badge text, and two choices never show the same file name: a choice that shares a name with another says what tells them apart (its folder, its size or its format).
2. D14: `one_local_job_at_a_time_while_cloud_runs_go_on_beside_it` no longer reads the fake engine's counter before the start is counted. Fix the ordering in the code if the status really is set too early (the report says `lane.rs:943` against `:974`); otherwise fix the test. Run it 200 times in a loop and record the result.

- [ ] **Step 1: failing tests** for 1; a loop that shows the flake for 2 if it can be shown.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

---

# Part 2: Voice

Tasks V1 onward are added below once the engine check and the code map are in.

# Part 3: the chat's look and a startup animation

Tasks C1 onward are added below.
