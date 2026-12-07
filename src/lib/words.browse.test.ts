import { describe, expect, it } from "vitest";
import { BROWSE, LICENCE_PLAIN, licencePlain, MODEL_PICKER, REPO_PAGE, VOICE } from "./words";

/** No identifier on screen: no snake_case, no backend or device word, no exclamation mark. */
function plain(text: string) {
  expect(text.trim().length).toBeGreaterThan(0);
  expect(text).not.toMatch(/_/);
  expect(text).not.toMatch(/\b(vulkan|cuda|rocm|metal|cpu|gpu)\b/);
  expect(text).not.toMatch(/!/);
}

describe("Browse's words", () => {
  it("are plain and complete", () => {
    const texts = [
      BROWSE.recommended,
      BROWSE.recommendedNote,
      BROWSE.popular,
      BROWSE.results,
      BROWSE.noneFit,
      BROWSE.showMore(3),
      BROWSE.showFewer,
      BROWSE.details,
      BROWSE.topPick,
      BROWSE.installed,
      BROWSE.download,
      BROWSE.fitsEstimate,
      BROWSE.estimateAbout("4.2 GB"),
      BROWSE.estimateNote,
      BROWSE.downloads(10),
      ...Object.values(BROWSE.capabilities),
      ...Object.values(BROWSE.estimateWords),
      REPO_PAGE.best,
      REPO_PAGE.bestHint,
      MODEL_PICKER.choose,
      VOICE.card.topPick,
    ];
    for (const text of texts) plain(text);
    expect(Object.keys(BROWSE.estimateWords).sort()).toEqual(["green", "red", "yellow"]);
    expect(BROWSE.estimateAbout("4.2 GB")).toBe("about 4.2 GB");
    expect(BROWSE.recommended).toBe("Recommended for this computer");
    expect(BROWSE.popular).toBe("Popular on Hugging Face");
    expect(REPO_PAGE.best).toBe("Best for this computer");
    expect(MODEL_PICKER.choose).toBe("Choose a model");
  });

  it("puts a licence in plain words and never shows a raw id", () => {
    expect(LICENCE_PLAIN["apache-2.0"]).toBe("Free for any use, including commercial");
    expect(licencePlain("Apache-2.0")).toBe("Free for any use, including commercial");
    expect(licencePlain("some-new-licence")).toBe("Check the licence");
    expect(licencePlain("toString")).toBe("Check the licence");
  });
});
