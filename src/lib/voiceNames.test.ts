import { describe, expect, it } from "vitest";
import { kokoroVoiceName } from "./voiceNames";

describe("kokoroVoiceName", () => {
  it("formats known Kokoro prefixes into Name · language, sex", () => {
    expect(kokoroVoiceName("af_heart")).toBe("Heart · US English, female");
    expect(kokoroVoiceName("bm_george")).toBe("George · UK English, male");
    expect(kokoroVoiceName("jf_alpha")).toBe("Alpha · Japanese, female");
    expect(kokoroVoiceName("zm_yunxi")).toBe("Yunxi · Mandarin, male");
  });

  it("returns null for non-Kokoro or unknown voice ids", () => {
    expect(kokoroVoiceName("default")).toBeNull();
    expect(kokoroVoiceName("Mira")).toBeNull();
    expect(kokoroVoiceName("qx_unknown")).toBeNull();
  });
});
