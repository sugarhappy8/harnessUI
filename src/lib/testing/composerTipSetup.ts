import { beforeEach } from "vitest";

// [0.5.0 B4.2] Keep the first-use composer tip closed in unrelated tests. ComposerTip.test.tsx
// removes this key in its own beforeEach to test the tip's first-run opening.
// Kept as a plain literal so this setup file imports no app modules before test vi.mock calls run.
beforeEach(() => {
  try {
    window.localStorage.setItem("harnessui.composerTipSeen", "1");
  } catch {
    // Ignore read-only or stubbed storage in tests that replace localStorage.
  }
});
