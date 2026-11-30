# harnessUI 0.3.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Each task is built by one builder and checked by one reviewer.

**Goal:** Fix the defects found in 0.2.2, build the Voice section, and bring the chat's look in line with Studio, with a startup animation.

**Architecture:** Three parts on one branch. Part 1 (Tasks F1 to F8) fixes verified defects, each with a test that fails first. Part 2 (Tasks V…) builds Voice from `docs/dev/0.3.0/voice-design.md`. Part 3 (Tasks C…) restyles the chat and adds a splash. The branch must be releasable after every task.

**Tech Stack:** Tauri 2, Rust workspace (`crates/*`, `src-tauri`), React 19, TypeScript, Tailwind 4, vitest, llama.cpp `llama-server` v1.1.0 (b12774).

**Spec:** `docs/dev/0.3.0/voice-design.md` for Part 2. For Part 1 the spec is the evidence in the two reports named in each task. For Part 3 it is `docs/dev/0.2.0/design.md` section 10 (Studio's design language).

## Global Constraints

- **The owner's words:** "Implement the voice and fix any bugs", "Fix up any and all features that need to be worked on", "very not user friendly", "everyday I find a new problem where things aren't supported". A screen must never offer something it then cannot do, and two parts of one screen must never contradict each other.
- **Test first.** Write the test, run it, see it fail for the stated reason, then write the code. Record the failing and the passing output in your report.
- **Words.** Every sentence a person reads is plain and short, with no jargon. Words that have a block in `src/lib/words.ts` go there. Rust error text follows the style of its neighbours. Never rename a button, a label or an accessible name unless the task says so.
- **Do not touch:** version numbers, `CHANGELOG.md`, `llama.lock.json`, catalog signatures or keys, the CSP in `src-tauri/tauri.conf.json`, `.github/workflows/release.yml`.
- **Trusted Types.** No `innerHTML`, `outerHTML`, `insertAdjacentHTML` or `dangerouslySetInnerHTML`. A new Radix part needs the allow-list test in `src/lib/trustedTypes*.test.ts` to pass.
- **Checks before you commit.** For webview changes: `npm run lint`, `npm run typecheck`, the vitest files you touched while iterating, then `npx vitest run` once. For Rust changes: `cargo fmt --all --check`, `cargo clippy -p <crate> --all-targets -- -D warnings` for each crate you changed, `cargo test -p <crate>` for each. When docs or pinned strings change: `python3 -I scripts/docs_test.py`.
- **Commits.** Small commits, each one sentence that says what changed and why, in plain words, starting with a verb. End every commit message with these two lines:
  `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`
  `Claude-Session: https://claude.ai/code/session_01ECiukS9aFEtUgaPjQcKL9q`
  Add files by path. Never `git add -A`, never `git commit -a`, never amend, rebase or push.
- **Stay in your lane.** Other builders work at the same time in other checkouts. Change only the files your task names, plus their tests. If you need a file outside that list, say so in your report instead of editing it.

## Evidence files

- Bug hunt: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-bughunt.md` (B1, M1 to M6, m1 to m9).
- Known items: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-known.md` (D1 to D17 and extras).

Each task names the sections it fixes. Read those sections first: they give the code path line by line. Check each line reference against the code before you rely on it.

---

# Part 1: fixes

### Task F1: Confirm boxes must wait for the answer

**Fixes:** bug hunt B1, and the Cancel part of m6.
