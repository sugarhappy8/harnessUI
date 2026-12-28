import { describe, expect, it } from "vitest";
import { keyEventToAccelerator } from "./accelerator";

function press(init: KeyboardEventInit, mac = false, windows = false): string | null {
  return keyEventToAccelerator(new KeyboardEvent("keydown", init), mac, windows);
}

describe("keyEventToAccelerator", () => {
  it("names the key, not the character Option types on a Mac", () => {
    expect(press({ code: "Space", key: "\u00a0", altKey: true }, true)).toBe("Alt+Space");
    expect(press({ code: "KeyA", key: "å", altKey: true }, true)).toBe("Alt+A");
    expect(press({ code: "Minus", key: "–", altKey: true }, true)).toBe("Alt+Minus");
    // A Mac registers the key's place: the key marked A on a French keyboard is where Q is.
    expect(press({ code: "KeyQ", key: "a", metaKey: true, shiftKey: true }, true)).toBe("Shift+Super+Q");
  });

  it("names the key, not the character Shift types", () => {
    for (const mac of [true, false]) {
      expect(press({ code: "Digit1", key: "!", ctrlKey: true, shiftKey: true }, mac)).toBe("Control+Shift+1");
      expect(press({ code: "Equal", key: "+", ctrlKey: true, shiftKey: true }, mac)).toBe("Control+Shift+Equal");
      expect(press({ code: "Numpad1", key: "1", ctrlKey: true }, mac)).toBe("Control+Numpad1");
      expect(press({ code: "ArrowUp", key: "ArrowUp", ctrlKey: true }, mac)).toBe("Control+ArrowUp");
      expect(press({ code: "F5", key: "F5", altKey: true }, mac)).toBe("Alt+F5");
      expect(press({ code: "Space", key: " ", altKey: true }, mac)).toBe("Alt+Space");
    }
  });

  it("follows the layout on Windows and Linux, where the shortcut is registered by letter", () => {
    expect(press({ code: "KeyQ", key: "a", ctrlKey: true, shiftKey: true })).toBe("Control+Shift+A");
    expect(press({ code: "Semicolon", key: "m", ctrlKey: true })).toBe("Control+M");
    // A Russian layout has no Latin letter: the key's own is meant.
    expect(press({ code: "KeyA", key: "ф", ctrlKey: true })).toBe("Control+A");
    // AltGr + Q on a German keyboard: one letter, which the backend refuses with its reason.
    expect(press({ code: "KeyQ", key: "@", ctrlKey: true, altKey: true })).toBe("Control+Alt+Q");
    // The German + key is not where the US ] is: refused rather than another key registered.
    expect(press({ code: "BracketRight", key: "+", ctrlKey: true })).toBe("Control++");
  });

  it("names the key Windows sends for the number pad while Num Lock is off", () => {
    const end = { code: "Numpad1", key: "End", ctrlKey: true };
    expect(press(end, false, true)).toBe("Control+End");
    expect(press({ code: "Numpad8", key: "ArrowUp", ctrlKey: true }, false, true)).toBe("Control+ArrowUp");
    expect(press({ code: "Numpad1", key: "1", ctrlKey: true }, false, true)).toBe("Control+Numpad1");
    expect(press({ code: "NumpadAdd", key: "+", ctrlKey: true }, false, true)).toBe("Control+NumpadAdd");
    expect(press({ code: "NumpadEnter", key: "Enter", ctrlKey: true }, false, true)).toBe("Control+NumpadEnter");
    // Linux and a Mac register the key's place.
    expect(press(end)).toBe("Control+Numpad1");
    expect(press(end, true)).toBe("Control+Numpad1");
  });

  it("waits for a key besides the modifiers, and wants a modifier", () => {
    expect(press({ code: "ControlLeft", key: "Control", ctrlKey: true })).toBeNull();
    expect(press({ code: "AltRight", key: "AltGraph", ctrlKey: true, altKey: true })).toBeNull();
    expect(press({ code: "KeyA", key: "a" })).toBeNull();
  });

  it("uses the character when the event has no code", () => {
    expect(press({ key: "k", ctrlKey: true }, true)).toBe("Control+K");
  });
});
