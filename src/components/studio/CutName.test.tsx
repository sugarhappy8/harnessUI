// [0.5.0 B3.2] CutName tooltip control and markup contract read by the Linux probe.
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { CutName } from "./CutName";

describe("CutName (0.5.0 B3.2)", () => {
  afterEach(cleanup);

  it("B3: the line's title is the whole name by default, the given text when given, and none when null", () => {
    const full = "Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf";
    const shown = "Qwen3-Coder-Next-…Q5_K_M.gguf";

    const r1 = render(<CutName mark="m1" full={full} shown={shown} />);
    expect(r1.container.querySelector("[data-cut='m1']")?.getAttribute("title")).toBe(full);
    cleanup();

    const r2 = render(<CutName mark="m2" full="Fancy 4B" shown="Fancy 4B" title="a.gguf" />);
    expect(r2.container.querySelector("[data-cut='m2']")?.getAttribute("title")).toBe("a.gguf");
    cleanup();

    const r3 = render(<CutName mark="m3" full={full} shown={shown} title={null} />);
    expect(r3.container.querySelector("[data-cut='m3']")?.hasAttribute("title")).toBe(false);
  });

  it("B3: the markup the Linux probe reads: no drawn part for a whole name, the drawn part and the whole name for a cut one", () => {
    const full = "Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf";
    const shown = "Qwen3-Coder-Next-…Q5_K_M.gguf";

    // Whole name: no aria-hidden drawn span (excluding the sizer) and no sr-only copy.
    const rWhole = render(<CutName mark="chip" full="a.gguf" shown="a.gguf" />);
    const wholeLine = rWhole.container.querySelector("[data-cut='chip']") as HTMLElement;
    expect(wholeLine.querySelector('[aria-hidden="true"]:not([data-cut-sizer])')).toBeNull();
    expect(wholeLine.querySelector(".sr-only")).toBeNull();
    cleanup();

    // Cut name: aria-hidden drawn span holds shown text with ellipsis, .sr-only holds whole name.
    const rCut = render(<CutName mark="chip" full={full} shown={shown} />);
    const cutLine = rCut.container.querySelector("[data-cut='chip']") as HTMLElement;
    const drawn = cutLine.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(drawn).toBeTruthy();
    expect(drawn.textContent).toBe(shown);
    expect(drawn.textContent).toContain("…");
    expect(cutLine.querySelector(".sr-only")?.textContent).toBe(full);
  });
});
