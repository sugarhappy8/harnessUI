import { describe, expect, it } from "vitest";
import type { ModelOption } from "./types";
import { localModelName, modelRefName } from "./modelName";

function opt(path: string, extra: Partial<ModelOption> = {}): ModelOption {
  return { ref: "local:" + path, label: path.split("/").pop()!, source: "local", ...extra } as ModelOption;
}

describe("localModelName", () => {
  it("uses the catalog name, with the file name as the title", () => {
    const o = [opt("/m/Qwen3.5-4B-Q4_K_M.gguf", { friendlyName: "Qwen3.5 4B" })];
    expect(localModelName("/m/Qwen3.5-4B-Q4_K_M.gguf", null, o)).toEqual({
      text: "Qwen3.5 4B",
      title: "Qwen3.5-4B-Q4_K_M.gguf",
    });
  });

  it("falls back to the file names when two files share a catalog name", () => {
    const o = [
      opt("/a/m.gguf", { friendlyName: "Qwen3.5 4B" }),
      opt("/b/m.gguf", { friendlyName: "Qwen3.5 4B" }),
    ];
    expect(localModelName("/a/m.gguf", null, o)?.text).toBe("m.gguf");
  });

  it("falls back to the file name when the file is not listed", () => {
    expect(localModelName("/x/z.gguf", null, [])).toEqual({ text: "z.gguf", title: "z.gguf" });
    expect(localModelName("/x/z.gguf", "named.gguf", [])?.text).toBe("named.gguf");
    expect(localModelName(null, null, [])).toBeNull();
  });
});

describe("modelRefName", () => {
  it("names a local ref by the catalog and leaves an endpoint's model as it is", () => {
    const o = [opt("/m/a.gguf", { friendlyName: "A" })];
    expect(modelRefName("local:/m/a.gguf", o)?.text).toBe("A");
    expect(modelRefName("remote:3:gpt-x", o)).toEqual({ text: "gpt-x", title: "gpt-x" });
    expect(modelRefName(null, o)).toBeNull();
  });
});
