import { describe, expect, it } from "vitest";
import { apartWords, cutApart, downloadsApart, installedApart, modelsApart as apartOf, type ShownModel } from "./sameName";

/** What each model says beside its name, in words. */
const modelsApart = (models: readonly ShownModel[]) => apartOf(models).map((a) => a && apartWords(a));

// Two installed models (or two downloads) of one name (known item D15, fix round 1): a model
// from a Hugging Face search is named after its repository and its quantisation, so two files
// of one repository can get the same name ("Qwen-Image-2.1-Uncensored-Omni-Quantized (BF16)").
// Each then says beside its name what tells it from the other.

const REPO = "chatrlabs/Qwen-Image-2.1-Uncensored-Omni-Quantized";
const BF16 = "Qwen-Image-2.1-Uncensored-Omni-Quantized (BF16)";
const BARE = "Qwen-Image-2.1-Uncensored-Omni-Quantized";

const hf = (path: string, repo = REPO) => `hf:${repo}:${path}`;

describe("modelsApart", () => {
  it("says nothing beside a name no other model of the list shows", () => {
    expect(modelsApart([])).toEqual([]);
    expect(
      modelsApart([
        { name: "FLUX.2 klein 4B", id: "flux2-klein-4b-q4" },
        { name: BF16, id: hf("qwen-image-2.1-step90000-BF16.gguf") },
        { name: "Q4", id: hf("qwen-image-2.1-step90000-Q4_0.gguf") },
        { name: "anime", id: null },
      ]),
    ).toEqual([null, null, null, null]);
  });

  it("tells two files of one repository apart by their folders, a file at the top by its place", () => {
    expect(
      modelsApart([
        { name: BF16, id: hf("qwen-image-2.1-step90000-BF16.gguf") },
        { name: "FLUX.2 klein 4B", id: "flux2-klein-4b-q4" },
        { name: BF16, id: hf("qwen-image-2.1-step90000-BF16/diffusion_pytorch_model.safetensors") },
      ]),
    ).toEqual(["Top folder", null, "Folder: qwen-image-2.1-step90000-BF16"]);
    // As short as tells them apart: the last folder, or more of them while two are the same, as
    // many for each.
    expect(
      modelsApart([
        { name: BARE, id: hf("turbo/unet/model.safetensors") },
        { name: BARE, id: hf("base/unet/model.safetensors") },
        { name: BARE, id: hf("base/v2/model.safetensors") },
      ]),
    ).toEqual(["Folder: turbo/unet", "Folder: base/unet", "Folder: base/v2"]);
  });

  it("tells files of one folder apart by their names", () => {
    // The reported page's FP8 and INT8 files: no quantisation read from either name, both at
    // the top of the repository.
    expect(
      modelsApart([
        { name: BARE, id: hf("qwen-image-2.1-step90000-FP8-comfy.safetensors") },
        { name: BARE, id: hf("qwen-image-2.1-step90000-INT8-ConvRot-comfy.safetensors") },
      ]),
    ).toEqual([
      "File: qwen-image-2.1-step90000-FP8-comfy.safetensors",
      "File: qwen-image-2.1-step90000-INT8-ConvRot-comfy.safetensors",
    ]);
  });

  it("tells models of two repositories apart by their repositories", () => {
    const name = "FLUX.2-klein-4B-GGUF (Q4_K_M)";
    expect(
      modelsApart([
        { name, id: hf("flux-2-klein-4b-Q4_K_M.gguf", "someone/FLUX.2-klein-4B-GGUF") },
        { name, id: hf("flux-2-klein-4b-Q4_K_M.gguf", "other/FLUX.2-klein-4B-GGUF") },
      ]),
    ).toEqual(["From someone/FLUX.2-klein-4B-GGUF", "From other/FLUX.2-klein-4B-GGUF"]);
    // Where no one thing tells three apart, each says where it is in full.
    expect(
      modelsApart([
        { name, id: hf("a/m.gguf", "one/repo") },
        { name, id: hf("b/m.gguf", "one/repo") },
        { name, id: hf("a/m.gguf", "two/repo") },
      ]),
    ).toEqual(["From one/repo/a/m.gguf", "From one/repo/b/m.gguf", "From two/repo/a/m.gguf"]);
  });

  it("one model listed twice is not told from itself, and is told from a third the same way", () => {
    // Models → Downloads keeps a model's earlier downloads.
    const top = hf("qwen-image-2.1-step90000-BF16.gguf");
    const deep = hf("qwen-image-2.1-step90000-BF16/diffusion_pytorch_model.safetensors");
    expect(
      modelsApart([
        { name: BF16, id: top },
        { name: BF16, id: top },
      ]),
    ).toEqual([null, null]);
    expect(
      modelsApart([
        { name: BF16, id: top },
        { name: BF16, id: deep },
        { name: BF16, id: top },
      ]),
    ).toEqual(["Top folder", "Folder: qwen-image-2.1-step90000-BF16", "Top folder"]);
  });

  it("shows invisible characters in what it says as codes", () => {
    expect(
      modelsApart([
        { name: BARE, id: hf("fp8‮/model.safetensors") },
        { name: BARE, id: hf("int8/model.safetensors") },
      ]),
    ).toEqual(["Folder: fp8\\u{202E}", "Folder: int8"]);
  });

  it("a model with no place in a repository is told apart only from those that have one", () => {
    // A file from this computer keeps no place Studio shows; a searched one says its repository.
    expect(
      modelsApart([
        { name: "model.safetensors", id: "local:0123456789abcdef" },
        { name: "model.safetensors", id: hf("model.safetensors", "someone/model") },
      ]),
    ).toEqual([null, "From someone/model"]);
  });
});

describe("installedApart", () => {
  // Task M1: the backend says it for every installed model (`InstalledLocal.apart`), files from
  // this computer too, which keep no place in a repository the webview could read.
  it("says what the backend found for the models whose name another has, by their ids", () => {
    const top = hf("qwen-image-2.1-step90000-BF16.gguf");
    const deep = hf("qwen-image-2.1-step90000-BF16/diffusion_pytorch_model.safetensors");
    const words = installedApart([
      { id: top, apart: { folder: "" } },
      { id: "flux2-klein-4b-q4", apart: null },
      { id: deep, apart: { folder: "qwen-image-2.1-step90000-BF16" } },
      { id: "local:aaaaaaaaaaaaaaaa", apart: { folder: "flux" } },
      { id: "local:bbbbbbbbbbbbbbbb", apart: { folder: "qwen" } },
    ]);
    expect([...words].map(([id, a]) => [id, apartWords(a)])).toEqual([
      [top, "Top folder"],
      [deep, "Folder: qwen-image-2.1-step90000-BF16"],
      ["local:aaaaaaaaaaaaaaaa", "Folder: flux"],
      ["local:bbbbbbbbbbbbbbbb", "Folder: qwen"],
    ]);
  });
});

describe("downloadsApart", () => {
  // Task M1: a download of an installed model (the extra files of one from this computer) says
  // what tells that model from another installed one of its name when the list cannot tell.
  it("says what the list tells apart, else what tells the installed model apart", () => {
    const installed = new Map([
      ["local:aaaaaaaaaaaaaaaa", { folder: "flux" }],
      ["local:bbbbbbbbbbbbbbbb", { folder: "qwen" }],
    ]);
    const said = downloadsApart(
      [
        { name: "model.gguf", id: "local:aaaaaaaaaaaaaaaa" },
        { name: "model.gguf", id: "local:bbbbbbbbbbbbbbbb" },
        { name: BF16, id: hf("qwen-image-2.1-step90000-BF16.gguf") },
        { name: BF16, id: hf("qwen-image-2.1-step90000-BF16/diffusion_pytorch_model.safetensors") },
        { name: "Z-Image Turbo", id: "z-image-turbo-q4" },
      ],
      installed,
    );
    expect(said.map((a) => a && apartWords(a))).toEqual(["Folder: flux", "Folder: qwen", "Top folder", "Folder: qwen-image-2.1-step90000-BF16", null]);
  });
});

describe("cutApart", () => {
  it("cuts what it names in its middle to the room given, never its first words, and keeps them apart", () => {
    const apart = apartOf([
      { name: BF16, id: hf("qwen-image-2.1-step90000-BF16.gguf") },
      { name: BF16, id: hf("qwen-image-2.1-step90000-BF16-a/model.gguf") },
      { name: BF16, id: hf("qwen-image-2.1-step90000-BF16-b/model.gguf") },
      { name: BARE, id: hf("qwen-image-2.1-step90000-FP8-comfy.safetensors") },
      { name: BARE, id: hf("qwen-image-2.1-step90000-INT8-ConvRot-comfy.safetensors") },
      { name: "alone", id: hf("alone.gguf") },
    ]);
    const cut = cutApart(apart, 30);
    expect(cut[0]).toBe("Top folder");
    expect(cut[5]).toBeNull();
    for (const [i, end] of [
      [1, "-a"],
      [2, "-b"],
    ] as const) {
      expect(cut[i]).toMatch(new RegExp(`^Folder: q.*….*BF16${end}$`));
    }
    expect(cut[3]).toMatch(/^File: .*FP8.*\.safetensors$/);
    expect(cut[4]).toMatch(/^File: .*INT8.*\.safetensors$/);
    for (const c of cut) if (c) expect([...c].length).toBeLessThanOrEqual(30);
    expect(new Set(cut.slice(1, 5)).size).toBe(4);
    // With room, as it is.
    expect(cutApart(apart, 80)).toEqual(apart.map((a) => a && apartWords(a)));
  });
});
