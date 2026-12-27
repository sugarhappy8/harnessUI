import { describe, expect, it } from "vitest";
import { findSentenceRange } from "./speechHighlight";

describe("findSentenceRange", () => {
  it("finds a sentence spanning inline formatting nodes", () => {
    const div = document.createElement("div");
    // Built node by node: the app's Trusted Types rule refuses HTML written as a plain string.
    const p = document.createElement("p");
    const strong = document.createElement("strong");
    strong.textContent = "second";
    const em = document.createElement("em");
    em.textContent = "highlighted";
    p.append("First sentence here. The ", strong, " sentence is ", em, " now.");
    div.append(p);
    const range = findSentenceRange(div, "The second sentence is highlighted now.");
    expect(range).not.toBeNull();
    expect(range?.toString()).toBe("The second sentence is highlighted now.");
  });

  it("returns null when the sentence is absent", () => {
    const div = document.createElement("div");
    div.textContent = "Hello world.";
    expect(findSentenceRange(div, "Not in message")).toBeNull();
  });

  it("finds the very sentence after a Turkish capital İ, whose lower case is longer", () => {
    const div = document.createElement("div");
    div.textContent = "Dün İstanbul ve İzmir. Bugün hava güzel.";
    expect(findSentenceRange(div, "Bugün hava güzel.")?.toString()).toBe("Bugün hava güzel.");
    expect(findSentenceRange(div, "dün İSTANBUL ve İzmir.")?.toString()).toBe("Dün İstanbul ve İzmir.");
  });
});
