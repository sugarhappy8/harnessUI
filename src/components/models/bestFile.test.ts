import { describe, expect, it } from "vitest";
import type { FitResult, RepoView, VariantView, Verdict } from "../../lib/types";
import { bestFile } from "./bestFile";

function fit(verdict: Verdict): FitResult {
  return { verdict } as FitResult;
}

function v(label: string, bits: number | null, size: number, verdict: Verdict, extra: Partial<VariantView> = {}): VariantView {
  return {
    label,
    files: [{ path: `m-${label}.gguf`, size, sha256: null }],
    totalSize: size,
    bits,
    fit: fit(verdict),
    installed: false,
    hasChecksum: true,
    check: "opens",
    ...extra,
  };
}

function view(variants: VariantView[], extra: Partial<RepoView> = {}): RepoView {
  return { architectureSupported: true, variants, ...extra } as RepoView;
}

describe("bestFile", () => {
  it("takes the largest green file that is not full size", () => {
    const r = view([
      v("Q2_K", 2.9, 2e9, "green"),
      v("Q4_K_M", 4.85, 4e9, "green"),
      v("Q8_0", 8.5, 8e9, "yellow"),
      v("F16", 16, 16e9, "green"),
    ]);
    expect(bestFile(r)).toBe("Q4_K_M");
  });

  it("allows 8.5 bits but never more", () => {
    expect(bestFile(view([v("Q8_0", 8.5, 8e9, "green"), v("F16", 16, 16e9, "green")]))).toBe("Q8_0");
    expect(bestFile(view([v("F16", 16, 16e9, "green")]))).toBeNull();
  });

  it("breaks a tie by the smaller file", () => {
    expect(bestFile(view([v("A", 4.85, 5e9, "green"), v("B", 4.85, 4e9, "green")]))).toBe("B");
  });

  it("skips a file whose bits are not known", () => {
    expect(bestFile(view([v("odd", null, 4e9, "green"), v("Q3_K_M", 3.9, 3e9, "green")]))).toBe("Q3_K_M");
  });

  it("marks nothing when no file is green", () => {
    expect(bestFile(view([v("Q4_K_M", 4.85, 4e9, "yellow"), v("Q2_K", 2.9, 2e9, "red")]))).toBeNull();
  });

  it("does not count a file that was not read and opens", () => {
    expect(bestFile(view([v("Q4_K_M", 4.85, 4e9, "green", { check: null })]))).toBeNull();
    expect(bestFile(view([v("Q4_K_M", 4.85, 4e9, "green", { check: "unknownKind" })]))).toBeNull();
  });

  it("counts an installed file", () => {
    expect(bestFile(view([v("Q4_K_M", 4.85, 4e9, "green", { installed: true, check: null })]))).toBe("Q4_K_M");
  });

  it("marks nothing for a model this version cannot open", () => {
    expect(bestFile(view([v("Q4_K_M", 4.85, 4e9, "green")], { architectureSupported: false }))).toBeNull();
  });
});
