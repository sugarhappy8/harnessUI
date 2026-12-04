import { describe, expect, it, vi } from "vitest";
import { middleCut, unitCount, units } from "./middleCut";

// The reported page's four file-named choices (known item D15, fix round 1): three of them
// differ only after `qwen-image-2.1-step90000-`, and a tile cut at its end showed `qwen-ima…`
// for each.
const BF16 = "qwen-image-2.1-step90000-BF16.gguf";
const INT8 = "qwen-image-2.1-step90000-INT8-ConvRot-comfy.safetensors";
const FP8 = "qwen-image-2.1-step90000-FP8-comfy.safetensors";
const FOLDER = "diffusion_pytorch_model.safetensors";

/** A lone half of a character that takes two UTF-16 units. */
const HALF = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/;

/** The parts of a shown name around its cuts. */
const parts = (shown: string) => shown.split("…");

describe("units", () => {
  it("are the characters a person sees", () => {
    expect(units("ab")).toEqual(["a", "b"]);
    // A letter with its combining mark, a character of two UTF-16 units, a flag of two code
    // points, and a code written for an invisible character are one each.
    expect(units("éa")).toEqual(["é", "a"]);
    expect(units("😀x")).toEqual(["😀", "x"]);
    expect(units("🇩🇪🇫🇷")).toEqual(["🇩🇪", "🇫🇷"]);
    expect(units("a\\u{202E}b")).toEqual(["a", "\\u{202E}", "b"]);
    expect(units("")).toEqual([]);
    expect(unitCount("é😀\\u{200B}")).toBe(3);
  });

  it("keep a letter with its marks in a webview that cannot split text itself", async () => {
    const Segmenter = Intl.Segmenter;
    vi.resetModules();
    // An old webview: no `Intl.Segmenter`.
    Object.defineProperty(Intl, "Segmenter", { value: undefined, configurable: true, writable: true });
    try {
      const old = await import("./middleCut");
      expect(old.units("éa😀\\u{202E}")).toEqual(["é", "a", "😀", "\\u{202E}"]);
      const accents = `${"é".repeat(30)}.gguf`;
      for (let room = 8; room < 30; room++) {
        const [shown = ""] = old.middleCut([accents, `${"😀".repeat(30)}.gguf`], room);
        expect(shown, shown).not.toMatch(/(^|…)́/u);
        expect(shown, shown).not.toMatch(/e(…|$)/u);
        expect(old.unitCount(shown), shown).toBeLessThanOrEqual(room);
      }
    } finally {
      Object.defineProperty(Intl, "Segmenter", { value: Segmenter, configurable: true, writable: true });
      vi.resetModules();
    }
  });
});

describe("middleCut", () => {
  it("leaves a name that has room as it is", () => {
    expect(middleCut(["Q8_0", "model.safetensors"], 17)).toEqual(["Q8_0", "model.safetensors"]);
    expect(middleCut([BF16], BF16.length)).toEqual([BF16]);
    expect(middleCut([], 10)).toEqual([]);
  });

  it("cuts a long name in its middle, keeping its start and its end", () => {
    expect(middleCut([BF16], 23)).toEqual(["qwen-imag…000-BF16.gguf"]);
    expect(middleCut(["Folder: qwen-image-2.1-step90000-BF16"], 34)).toEqual(["Folder: qwen-…e-2.1-step90000-BF16"]);
    for (let room = 10; room < BF16.length; room++) {
      const [shown = ""] = middleCut([BF16], room);
      const [start = "", end = "", ...more] = parts(shown);
      expect(more, shown).toEqual([]);
      expect(start.length, shown).toBeGreaterThan(0);
      expect(BF16.startsWith(start), shown).toBe(true);
      expect(BF16.endsWith(end), shown).toBe(true);
      expect(unitCount(shown), shown).toBeLessThanOrEqual(room);
      // It uses the room it has: one more character would not fit.
      expect(unitCount(shown), shown).toBe(room);
    }
  });

  it("keeps the extension", () => {
    for (const name of [BF16, INT8, FP8, FOLDER]) {
      const extension = name.slice(name.lastIndexOf("."));
      for (let room = 16; room < name.length; room++) {
        for (const shown of [middleCut([name], room)[0] ?? "", middleCut([BF16, INT8, FP8, FOLDER], room)[[BF16, INT8, FP8, FOLDER].indexOf(name)] ?? ""]) {
          expect(shown.endsWith(extension), `${shown} in ${room}`).toBe(true);
          expect(unitCount(shown), `${shown} in ${room}`).toBeLessThanOrEqual(room);
        }
      }
    }
    // With no room even for the start and the extension, those two are what is shown.
    expect(middleCut([FP8], 5)).toEqual(["q….safetensors"]);
    // A name that is all extension, or has none, has none to keep.
    expect(middleCut([".gitattributes-of-a-long-kind"], 12)).toEqual([".git…ng-kind"]);
  });

  it("never cuts inside a character", () => {
    const accents = `${"é".repeat(30)}.gguf`;
    const faces = `${"😀".repeat(30)}.gguf`;
    const flags = `${"🇩🇪".repeat(30)}.gguf`;
    const codes = `${"a\\u{202E}".repeat(20)}.gguf`;
    for (let room = 8; room < 30; room++) {
      const [accent = ""] = middleCut([accents], room);
      // No mark without its letter, no letter without its mark.
      expect(accent, accent).not.toMatch(/(^|…)́/u);
      expect(accent, accent).not.toMatch(/e(…|$)/u);
      expect(unitCount(accent), accent).toBeLessThanOrEqual(room);
      const [face = ""] = middleCut([faces], room);
      expect(face, face).not.toMatch(HALF);
      expect(unitCount(face), face).toBeLessThanOrEqual(room);
      const [flag = ""] = middleCut([flags], room);
      // Each flag is two code points of two UTF-16 units each: none is halved.
      expect(flag.replaceAll("…", "").replace(".gguf", "").length % 4, flag).toBe(0);
      const [code = ""] = middleCut([codes], room);
      expect(code.replaceAll("\\u{202E}", ""), code).toMatch(/^a*…a*\.gguf$/u);
    }
  });

  it("gives the room to the part that differs", () => {
    // The reported page, in the room a tile two to a row has.
    const names = [BF16, FOLDER, "Q8_0", INT8, FP8, "Q6_K"];
    expect(middleCut(names, 23)).toEqual([
      // Its end tells it apart, and the start and the end show it.
      "qwen-imag…000-BF16.gguf",
      "diffusion…l.safetensors",
      "Q8_0",
      // What tells these two apart is in the middle: it is shown, between the start and the
      // extension, and all of it where there is room.
      "q…INT8-Con….safetensors",
      "q…FP8-comfy.safetensors",
      "Q6_K",
    ]);
    for (let room = 20; room < 56; room++) {
      const shown = middleCut(names, room);
      expect(new Set(shown).size, shown.join(" | ")).toBe(names.length);
      // Each shows where it differs from the others, whatever the room.
      expect(shown[0], `${room}`).toContain("BF16.gguf");
      expect(shown[3], `${room}`).toContain("INT8");
      expect(shown[4], `${room}`).toContain("FP8");
      for (const s of shown) expect(unitCount(s), `${s} in ${room}`).toBeLessThanOrEqual(room);
    }
  });

  it("shows the whole word that differs, not half of it", () => {
    const names = ["model-fp16-something-long-name.safetensors", "model-fp8-something-long-name.safetensors"];
    // Cut after `model-fp1`, the first would read as a precision that does not exist: its
    // start is as long as shows `fp16` whole. `fp8` is whole in the start of the second.
    expect(middleCut(names, 23)).toEqual(["model-fp16….safetensors", "model-fp8…e.safetensors"]);
    // Names that differ in their first words keep their ends too.
    expect(middleCut(["alpha-something-very-long-name-here", "beta-something-very-long-name-here"], 12)).toEqual([
      "alpha…e-here",
      "beta…me-here",
    ]);
    // Folders that differ at their ends, as the reported page's other files have.
    const folders = [
      "Folder: qwen-image-2.1-step90000-FP8-torchao",
      "Folder: qwen-image-2.1-step90000-INT8-bnb",
      "Folder: qwen-image-2.1-step90000-NF4-bnb",
    ];
    expect(middleCut(folders, 30)).toEqual([
      "Folder: qwen…90000-FP8-torchao",
      "Folder: qwen…tep90000-INT8-bnb",
      "Folder: qwen…step90000-NF4-bnb",
    ]);
  });

  it("tells apart names that would come out the same", () => {
    // Four names in two pairs: what tells a pair apart is before what tells the pairs apart.
    const names = [
      "model-v1-fp16.safetensors",
      "model-v1-fp8.safetensors",
      "model-v2-fp16.safetensors",
      "model-v2-fp8.safetensors",
    ];
    // Each shows `fp16` or `fp8` at first, and two come out the same twice over: those are
    // cut again to show `v1` or `v2` as well, without their start where only that has room.
    expect(middleCut(names, 20)).toEqual([
      "…v1-fp16.safetensors",
      "m…v1-fp8.safetensors",
      "…v2-fp16.safetensors",
      "m…v2-fp8.safetensors",
    ]);
    for (let room = 4; room < 26; room++) {
      const shown = middleCut(names, room);
      expect(new Set(shown).size, `${room}: ${shown.join(" | ")}`).toBe(4);
      // With room for both words and the extension each name fits; with less, a name that
      // cannot show both is shown whole rather than as another is.
      for (const s of shown) {
        if (room >= 19) expect(unitCount(s), `${s} in ${room}`).toBeLessThanOrEqual(room);
        else expect(unitCount(s) <= room || names.includes(s), `${s} in ${room}`).toBe(true);
      }
    }
    // One name that is the start of another: its end is what differs.
    const [short = "", long = ""] = middleCut(["a-very-long-name-of-a-model", "a-very-long-name-of-a-model-v2"], 16);
    expect(short).not.toBe(long);
    expect(short.endsWith("model") && long.endsWith("v2"), `${short} | ${long}`).toBe(true);
  });

  it("cuts a line with no other to be told from at its middle, whatever its words", () => {
    // Its first word is longer than its start: nothing is told apart by it.
    expect(middleCut(["Folder: a-folder-with-a-long-name"], 10)).toEqual(["Fold…-name"]);
    // A line that is not there (a tile with nothing under its name) is no other line.
    expect(middleCut(["", "Folder: a-folder-with-a-long-name", ""], 10)).toEqual(["", "Fold…-name", ""]);
  });

  it("shows the same name the same way each time", () => {
    // Three choices of one name (what tells them apart is under the name): the same cut.
    const shown = middleCut([FOLDER, BF16, FOLDER, FOLDER], 23);
    expect(shown[0]).toBe("diffusion…l.safetensors");
    expect(shown[2]).toBe(shown[0]);
    expect(shown[3]).toBe(shown[0]);
  });

  it("measures with the width it is given", () => {
    // Ten to a character: room for ten characters.
    const wide = (text: string) => unitCount(text) * 10;
    expect(middleCut([BF16], 100, wide)).toEqual(["qwen….gguf"]);
    expect(middleCut([BF16], 1000, wide)).toEqual([BF16]);
    // Capital letters twice as wide as the rest: fewer of them fit.
    const capitals = (text: string) => units(text).reduce((n, u) => n + (/\p{Lu}/u.test(u) ? 2 : 1), 0);
    const [shown = ""] = middleCut(["ABCDEFGHIJKLMNOPQRSTUVWXYZ.gguf"], 20, capitals);
    expect(capitals(shown)).toBeLessThanOrEqual(20);
    expect(shown).toMatch(/^A.*….*Z\.gguf$/u);
  });

  // About 2 s of work on a quiet computer, ten times that beside a whole run of the suite on a
  // busy one: the default 5 s would fail it for the computer's load, not for a name.
  it("never shows two names that differ the same way", { timeout: 60_000 }, () => {
    // Many lists of names made of the same few pieces, so that they differ at their starts,
    // in their middles and at their ends, in rooms from far too small to plenty.
    let seed = 20261130;
    const next = (below: number) => {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      return seed % below;
    };
    const pick = <T>(from: readonly T[]): T => from[next(from.length)] as T;
    const starts = ["", "qwen-image-2.1-step90000-", "model-", "a-very-long-prefix-of-a-model-name-"];
    const middles = ["fp16", "fp8", "INT8-ConvRot", "BF16", "v1", "v2", "é", "😀", ""];
    const ends = ["", "-comfy", "-a-long-tail-that-says-little", "-v1", "-v2"];
    const extensions = [".gguf", ".safetensors", ""];
    for (let list = 0; list < 300; list++) {
      const names = Array.from({ length: 2 + next(6) }, () => pick(starts) + pick(middles) + pick(ends) + pick(extensions));
      for (const room of [4, 9, 14, 19, 23, 30, 45]) {
        const shown = middleCut(names, room);
        expect(shown.length).toBe(names.length);
        names.forEach((name, i) => {
          const s = shown[i] ?? "";
          expect(s, name).not.toMatch(HALF);
          if (unitCount(name) <= room) expect(s).toBe(name);
          names.forEach((other, j) => {
            expect(s === shown[j], `${name} | ${other} in ${room}: ${s} | ${shown[j]}`).toBe(name === other);
          });
        });
      }
    }
  });
});
