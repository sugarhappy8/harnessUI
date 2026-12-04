import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";
import type { FileCheck, RepoView, VariantView } from "../../lib/types";

// Fix round 1: a repository's page shows without waiting for its files' first bytes, and its
// rows are filled in when the checks of its files answer. Made-up names only.

const ipcMock = vi.hoisted(() => ({
  hubFileChecks: vi.fn<(repo: string, revision: string) => Promise<Record<string, FileCheck | null>>>(),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { useFileChecks } = await import("./useFileChecks");

function row(label: string, check: FileCheck | null): VariantView {
  return {
    label,
    files: [{ path: `alpha-${label}.gguf`, size: 1e9, sha256: null }],
    totalSize: 1e9,
    bits: null,
    fit: null,
    installed: false,
    hasChecksum: true,
    check,
  };
}

function page(commit: string): RepoView {
  return {
    id: "someone/alpha-GGUF",
    commit,
    gated: "no",
    license: null,
    architecture: null,
    architectureSupported: null,
    contextLength: null,
    parameters: null,
    templateTools: false,
    templateThinking: false,
    projector: null,
    variants: [row("Q8_0", "opens"), row("Q4_K_M", null)],
    incomplete: [],
    card: null,
    fitContext: 8192,
  };
}

function later() {
  let settle: (checks: Record<string, FileCheck | null>) => void = () => undefined;
  const promise = new Promise<Record<string, FileCheck | null>>((resolve) => (settle = resolve));
  return { promise, settle };
}

const checkOf = (view: RepoView | null, label: string) => view?.variants.find((v) => v.label === label)?.check ?? null;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("the checks of a page's files", () => {
  it("drops an answer for another revision of the page", async () => {
    const old = later();
    const now = later();
    ipcMock.hubFileChecks.mockReturnValueOnce(old.promise).mockReturnValueOnce(now.promise);
    const { result, rerender } = renderHook((props: { view: RepoView }) => useFileChecks(props.view), {
      initialProps: { view: page("a".repeat(40)) },
    });
    expect(result.current.checking).toBe(true);
    // The page is read again and shows a newer commit before the first answer comes.
    rerender({ view: page("b".repeat(40)) });
    expect(ipcMock.hubFileChecks).toHaveBeenLastCalledWith("someone/alpha-GGUF", "b".repeat(40));
    await act(async () => old.settle({ "alpha-Q4_K_M.gguf": "layout" }));
    expect(result.current.checking).toBe(true);
    expect(checkOf(result.current.view, "Q4_K_M")).toBeNull();
    await act(async () => now.settle({ "alpha-Q4_K_M.gguf": "speech" }));
    expect(result.current.checking).toBe(false);
    expect(checkOf(result.current.view, "Q4_K_M")).toBe("speech");
    // What the page knew when it was made is kept.
    expect(checkOf(result.current.view, "Q8_0")).toBe("opens");
  });

  it("asks once for one page shown in two places", async () => {
    const answer = later();
    ipcMock.hubFileChecks.mockReturnValue(answer.promise);
    const view = page("a".repeat(40));
    const one = renderHook(() => useFileChecks(view));
    const two = renderHook(() => useFileChecks(view));
    expect(ipcMock.hubFileChecks).toHaveBeenCalledTimes(1);
    await act(async () => answer.settle({ "alpha-Q4_K_M.gguf": "opens" }));
    expect(checkOf(one.result.current.view, "Q4_K_M")).toBe("opens");
    expect(checkOf(two.result.current.view, "Q4_K_M")).toBe("opens");
  });
});
