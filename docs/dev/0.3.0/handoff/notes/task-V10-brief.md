### Task V10: Voice in the docs

**Spec:** design 6.10. Map: code map 10.1.

**Files:**
- Modify: `ARCHITECTURE.md` (a Voice section beside Studio's; the 13.6 table row; the Settings pages list), `SECURITY.md`, `README.md` (a Voice paragraph, separate from Studio's), `scripts/docs_test.py` (a `VoiceDocs` class).

**Required behaviour:** the docs say what the code does, in the project's plain style. `docs_test.py` reads `CONSENT_TEXT`, `AI_COMMENT` and the loopback rule from the code and fails when a doc quotes them differently; it checks that README, SECURITY and ARCHITECTURE each say nothing leaves the computer for Voice; and it checks the Voice section names the files that exist.

- [ ] **Step 1: the failing docs tests.**
- [ ] **Step 2: the docs.**
- [ ] **Step 3: checks and commit.**

---

