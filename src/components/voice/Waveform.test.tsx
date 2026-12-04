// A file's waveform in *Make a voice* (0.3.0 Task W3, design 6.4 "Choose the clip"): drawn on a
// canvas from the file's peaks, the picked parts in the accent and the rest muted, in the
// theme's colours, drawn again when the theme changes. Each part can be changed by pointer
// (drag an end to resize it, its middle to move it, across the empty waveform to add one) and
// by keyboard (each part and each of its ends is a slider: the arrow keys move it by a tenth
// of a second, Delete removes it), and removed with its own button.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import type { ReferenceFile, ReferencePart } from "./types";

const { Waveform } = await import("./Waveform");
const { fakeCanvas, flush } = await import("./testing/voice");

/** A 30-second file: on the 600 px the tests give its track, a second is 20 px. */
const FILE: ReferenceFile = {
  index: 0,
  name: "mira-reading.wav",
  seconds: 30,
  peaks: Array.from({ length: 300 }, (_, i) => 0.2 + ((i * 7) % 10) / 15),
  error: null,
};

const ACCENT = "#4f56d9";
const MUTED = "#cdced8";

let canvas: ReturnType<typeof fakeCanvas>;
const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");

beforeEach(() => {
  canvas = fakeCanvas();
  document.documentElement.style.setProperty("--accent", ACCENT);
  document.documentElement.style.setProperty("--border-strong", MUTED);
  rect.mockReturnValue({ left: 0, top: 0, width: 600, height: 64, right: 600, bottom: 64, x: 0, y: 0, toJSON: () => ({}) });
});
afterEach(() => {
  cleanup();
  canvas.restore();
  document.documentElement.removeAttribute("style");
  document.documentElement.removeAttribute("data-theme");
});

/** The waveform as *Make a voice* holds it: the parts it reports become the ones it shows. */
function Holder(props: { parts: ReferencePart[]; canAdd?: boolean; firstNumber?: number; seen?: (p: ReferencePart[]) => void }) {
  const [parts, setParts] = useState(props.parts);
  return (
    <Waveform
      file={FILE}
      parts={parts}
      firstNumber={props.firstNumber ?? 1}
      canAdd={props.canAdd ?? true}
      onChange={(next) => {
        setParts(next);
        props.seen?.(next);
      }}
    />
  );
}

async function show(parts: ReferencePart[], extra: Partial<Parameters<typeof Holder>[0]> = {}) {
  let result!: ReturnType<typeof render>;
  await act(async () => {
    result = render(<Holder parts={parts} {...extra} />);
  });
  await flush();
  return result;
}

const slider = (name: string) => screen.getByRole("slider", { name });
/** The words `el`'s `aria-describedby` points at. */
const describedBy = (el: HTMLElement) =>
  (el.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent ?? "")
    .join(" ")
    .trim();
const key = (el: HTMLElement, k: string, more: KeyboardEventInit = {}) =>
  act(async () => {
    fireEvent.keyDown(el, { key: k, ...more });
  });

/** A pointer pressed on `el` at `from` px, moved to `to` px, and let go. */
async function drag(el: Element, from: number, to: number) {
  await act(async () => {
    fireEvent.pointerDown(el, { button: 0, pointerId: 1, clientX: from, clientY: 30 });
  });
  await act(async () => {
    fireEvent.pointerMove(el, { pointerId: 1, clientX: to, clientY: 30 });
  });
  await act(async () => {
    fireEvent.pointerUp(el, { pointerId: 1, clientX: to, clientY: 30 });
  });
}

describe("a file's waveform", () => {
  it("draws the file's sound as bars, in the accent inside a picked part and muted outside", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    expect(screen.getByText("mira-reading.wav")).toBeTruthy();
    const bars = canvas.last();
    expect(bars.length).toBeGreaterThan(50);
    expect(new Set(bars.map((b) => b.colour))).toEqual(new Set([ACCENT, MUTED]));
    // The bars are drawn across the canvas: where a bar's middle falls says its time.
    const width = Math.max(...bars.map((b) => b.x + b.width));
    const at = (seconds: number) => bars.find((b) => b.x <= (seconds / 30) * width && (seconds / 30) * width <= b.x + b.width + 2)!;
    expect(at(7.5).colour).toBe(ACCENT);
    expect(at(22.5).colour).toBe(MUTED);
    expect(at(1).colour).toBe(MUTED);
  });

  it("is drawn again in the new theme's colours when the theme changes", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    const before = canvas.drawings.length;
    await act(async () => {
      document.documentElement.style.setProperty("--accent", "#8b93ff");
      document.documentElement.style.setProperty("--border-strong", "#383b49");
      document.documentElement.setAttribute("data-theme", "dark");
    });
    await flush();
    expect(canvas.drawings.length).toBeGreaterThan(before);
    expect(new Set(canvas.last().map((b) => b.colour))).toEqual(new Set(["#8b93ff", "#383b49"]));
  });

  it("is drawn again as a part changes", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    const accentBars = () => canvas.last().filter((b) => b.colour === ACCENT).length;
    const before = accentBars();
    await key(slider("End of part 1"), "End");
    expect(accentBars()).toBeGreaterThan(before);
  });
});

describe("a part, by keyboard", () => {
  it("moves an end by a tenth of a second with the arrow keys, and a second with Shift", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    const end = slider("End of part 1");
    expect(end.getAttribute("aria-valuenow")).toBe("12");
    expect(end.getAttribute("aria-valuetext")).toBe("0:12.0");
    await key(end, "ArrowRight");
    expect(slider("End of part 1").getAttribute("aria-valuenow")).toBe("12.1");
    await key(slider("End of part 1"), "ArrowLeft");
    await key(slider("End of part 1"), "ArrowLeft");
    expect(slider("End of part 1").getAttribute("aria-valuetext")).toBe("0:11.9");
    await key(slider("Start of part 1"), "ArrowLeft", { shiftKey: true });
    expect(slider("Start of part 1").getAttribute("aria-valuetext")).toBe("0:02.0");
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:02.0 to 0:11.9");
  });

  it("keeps a part at least a second long, inside its file, and clear of its neighbours", async () => {
    await show([
      { file: 0, start: 0.5, end: 4 },
      { file: 0, start: 6, end: 28 },
    ]);
    await key(slider("Start of part 1"), "Home");
    expect(slider("Start of part 1").getAttribute("aria-valuenow")).toBe("0");
    await key(slider("Start of part 1"), "End");
    expect(slider("Start of part 1").getAttribute("aria-valuenow")).toBe("3");
    await key(slider("End of part 1"), "End");
    expect(slider("End of part 1").getAttribute("aria-valuenow")).toBe("6");
    await key(slider("End of part 2"), "End");
    expect(slider("End of part 2").getAttribute("aria-valuenow")).toBe("30");
    await key(slider("Start of part 2"), "Home");
    expect(slider("Start of part 2").getAttribute("aria-valuenow")).toBe("6");
  });

  it("moves a whole part with the arrow keys on the part, and its length stays", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    const part = slider("Part 1");
    expect(part.getAttribute("aria-valuetext")).toBe("0:03.0 to 0:12.0");
    await key(part, "ArrowRight");
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:03.1 to 0:12.1");
    await key(slider("Part 1"), "End");
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:21.0 to 0:30.0");
  });

  it("says how to use the keys, with each part and each of its ends", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    for (const name of ["Part 1", "Start of part 1", "End of part 1"]) {
      const described = slider(name).getAttribute("aria-describedby") ?? "";
      const words = described
        .split(" ")
        .map((id) => document.getElementById(id)?.textContent ?? "")
        .join(" ");
      expect(words).toContain("Arrow keys move it by a tenth of a second. Delete removes it.");
    }
  });

  it("removes a part with Delete, on the part or on one of its ends, and with its own button", async () => {
    const seen = vi.fn();
    await show(
      [
        { file: 0, start: 1, end: 4 },
        { file: 0, start: 6, end: 9 },
        { file: 0, start: 12, end: 15 },
      ],
      { seen, firstNumber: 4 },
    );
    // Numbered on from the parts of the files before this one.
    expect(screen.getAllByRole("slider", { name: /^Part \d+$/ }).map((s) => s.getAttribute("aria-label"))).toEqual([
      "Part 4",
      "Part 5",
      "Part 6",
    ]);
    await key(slider("Part 5"), "Delete");
    expect(seen).toHaveBeenLastCalledWith([
      { file: 0, start: 1, end: 4 },
      { file: 0, start: 12, end: 15 },
    ]);
    await key(slider("End of part 5"), "Backspace");
    expect(seen).toHaveBeenLastCalledWith([{ file: 0, start: 1, end: 4 }]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove part 4" }));
    });
    expect(seen).toHaveBeenLastCalledWith([]);
    expect(screen.queryByRole("slider")).toBeNull();
  });

  it("adds a part in the widest stretch not picked, with Add a part; off, with why, when no more parts can be picked", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add a part" }));
    });
    expect(slider("Part 2").getAttribute("aria-valuetext")).toBe("0:20.0 to 0:22.0");
    cleanup();
    await show([{ file: 0, start: 3, end: 12 }], { canAdd: false });
    const add = screen.getByRole("button", { name: "Add a part" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    screen.getByText("At most 15 parts.");
    expect(describedBy(add)).toContain("At most 15 parts.");
  });

  it("is off, with why, when no free second is left in the file", async () => {
    const seen = vi.fn();
    await show(
      [
        { file: 0, start: 0, end: 14.5 },
        { file: 0, start: 15, end: 30 },
      ],
      { seen },
    );
    const add = screen.getByRole("button", { name: "Add a part" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    screen.getByText("No free second left for another part.");
    expect(describedBy(add)).toContain("No free second left for another part.");
    await act(async () => {
      fireEvent.click(add);
    });
    expect(seen).not.toHaveBeenCalled();
    // A part made shorter leaves room: it is on again, and says nothing.
    await key(slider("End of part 1"), "Home");
    expect((screen.getByRole("button", { name: "Add a part" }) as HTMLButtonElement).disabled).toBe(false);
    expect(screen.queryByText("No free second left for another part.")).toBeNull();
  });
});

describe("a part, by pointer", () => {
  it("adds a part where the pointer drags across the waveform", async () => {
    const { container } = await show([{ file: 0, start: 3, end: 12 }]);
    // From 20 s to 25 s.
    await drag(container.querySelector("canvas")!, 400, 500);
    expect(slider("Part 2").getAttribute("aria-valuetext")).toBe("0:20.0 to 0:25.0");
  });

  it("adds a part when dragged right to left too, and nothing for a drag under a second", async () => {
    const { container } = await show([{ file: 0, start: 3, end: 12 }]);
    await drag(container.querySelector("canvas")!, 500, 400);
    expect(slider("Part 2").getAttribute("aria-valuetext")).toBe("0:20.0 to 0:25.0");
    await drag(container.querySelector("canvas")!, 560, 570);
    expect(screen.queryByRole("slider", { name: "Part 3" })).toBeNull();
  });

  it("adds no part by pointer once no more can be picked", async () => {
    const { container } = await show([{ file: 0, start: 3, end: 12 }], { canAdd: false });
    await drag(container.querySelector("canvas")!, 400, 500);
    expect(screen.queryByRole("slider", { name: "Part 2" })).toBeNull();
  });

  it("resizes a part from an end that is dragged, and stops it at its neighbour", async () => {
    await show([
      { file: 0, start: 3, end: 12 },
      { file: 0, start: 20, end: 25 },
    ]);
    await drag(slider("End of part 1"), 240, 300);
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:03.0 to 0:15.0");
    await drag(slider("End of part 1"), 300, 500);
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:03.0 to 0:20.0");
    await drag(slider("Start of part 1"), 60, 20);
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:01.0 to 0:20.0");
  });

  it("moves a part whose middle is dragged, keeping its length", async () => {
    await show([{ file: 0, start: 3, end: 12 }]);
    await drag(slider("Part 1"), 150, 250);
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:08.0 to 0:17.0");
    // Not past the file's end.
    await drag(slider("Part 1"), 250, 590);
    expect(slider("Part 1").getAttribute("aria-valuetext")).toBe("0:21.0 to 0:30.0");
  });
});
