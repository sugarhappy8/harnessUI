// The motion and graphics kit (docs/architecture/DESIGN.md): what each piece does to the page, and
// that nothing waits for a movement. jsdom has no layout, so places are given by hand.
import { createRef, useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Mic } from "lucide-react";
import { fakeMotion } from "./testing";

const over = vi.hoisted(() => ({ tell: null as null | ((at: { x: number; y: number } | null) => void) }));
vi.mock("../../lib/ipc", () => ({
  onFilesOver: (handler: (at: { x: number; y: number } | null) => void) => {
    over.tell = handler;
    return Promise.resolve(() => (over.tell = null));
  },
}));

const { Changing } = await import("./Changing");
const { DropVeil, useFilesOver } = await import("./DropVeil");
const { IconTile } = await import("./IconTile");
const { ListMotion } = await import("./ListMotion");
const { SoundBars, DoneMark, FailedMark, useJustHappened } = await import("./Marks");
const { Meter } = await import("./Meter");
const { MovingLight } = await import("./MovingLight");
const { Progress } = await import("./Progress");
const { Reveal } = await import("./Reveal");
const { EmptyPanel, Scene } = await import("./Scene");
const { useSectionArrival } = await import("./useSectionArrival");

let motion: ReturnType<typeof fakeMotion> | undefined;
beforeEach(() => {
  motion = undefined;
});
afterEach(() => {
  cleanup();
  motion?.restore();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("ListMotion", () => {
  function List(props: { items: string[]; still?: boolean }) {
    const list = useRef<HTMLUListElement>(null);
    return (
      <>
        <ul ref={list}>
          {props.items.map((i) => (
            <li key={i} data-item={i} id={`row-${i}`} data-tone="warm">
              <button type="button">{i}</button>
            </li>
          ))}
        </ul>
        <ListMotion list={list} items={props.items} still={props.still} />
      </>
    );
  }
  /** Rows of 20 pixels, one under the other. */
  function rows() {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const at = this.parentElement ? [...this.parentElement.querySelectorAll(":scope > [data-item]")].indexOf(this) : -1;
      const top = at < 0 ? 0 : at * 20;
      return { top, left: 0, width: 100, height: 20, right: 100, bottom: top + 20, x: 0, y: top, toJSON: () => ({}) };
    });
  }

  it("moves nothing as the list is first drawn, then glides what moved and brings in what is new", () => {
    motion = fakeMotion();
    rows();
    const { rerender } = render(<List items={["a", "b"]} />);
    expect(motion.moves).toHaveLength(0);
    rerender(<List items={["new", "a", "b"]} />);
    const of = (id: string) => motion!.moves.filter((m) => m.el.id === `row-${id}`);
    expect(of("new")[0]!.frames[0]).toMatchObject({ opacity: 0 });
    expect(of("a")[0]!.frames[0]).toMatchObject({ transform: "translate(0px, -20px)" });
    expect(of("b")).toHaveLength(1);
  });

  it("fades what goes as a picture nobody can reach, and takes the picture away", () => {
    motion = fakeMotion();
    rows();
    const { rerender, container } = render(<List items={["a", "b"]} />);
    rerender(<List items={["b"]} />);
    // The list is right at once: one row to a screen reader, a test or the keyboard.
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    const ghost = container.querySelector<HTMLElement>("ul > [aria-hidden]")!;
    expect(ghost.inert).toBe(true);
    expect(ghost.id).toBe("");
    expect(ghost.hasAttribute("data-item")).toBe(false);
    // It keeps the colour it had.
    expect(ghost.dataset.tone).toBe("warm");
    // The real rows keep the list's end: a gap or a rule under the last one does not come and go.
    expect(container.querySelector("ul")!.lastElementChild!.id).toBe("row-b");
    motion.moves.find((m) => m.el === ghost)!.animation.onfinish!();
    expect(container.querySelector("ul > [aria-hidden]")).toBeNull();
  });

  it("leaves the list alone while it is still, and where nothing may move", () => {
    motion = fakeMotion();
    rows();
    const { rerender } = render(<List items={["a", "b"]} still />);
    rerender(<List items={["b"]} still />);
    expect(motion.moves).toHaveLength(0);
    motion.restore();
    motion = fakeMotion(true);
    rerender(<List items={["b", "c"]} />);
    expect(motion.moves).toHaveLength(0);
  });
});

describe("MovingLight", () => {
  function Tabs(props: { at: number }) {
    const box = useRef<HTMLDivElement>(null);
    return (
      <div ref={box} role="tablist">
        <MovingLight within={box} watch={props.at} />
        {[0, 1, 2].map((i) => (
          <button key={i} type="button" role="tab" aria-selected={i === props.at}>
            {i}
          </button>
        ))}
      </div>
    );
  }

  it("stands under the chosen one, and goes there from the last", () => {
    motion = fakeMotion();
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(50);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(20);
    vi.spyOn(HTMLElement.prototype, "offsetParent", "get").mockImplementation(function (this: HTMLElement) {
      return this.parentElement;
    });
    vi.spyOn(HTMLElement.prototype, "offsetLeft", "get").mockImplementation(function (this: HTMLElement) {
      return 50 * Number(this.textContent || 0);
    });
    const { container, rerender } = render(<Tabs at={0} />);
    const light = container.querySelector<HTMLElement>(".moving-light")!;
    expect(light.getAttribute("aria-hidden")).toBe("true");
    expect(light.style.left).toBe("0px");
    expect(motion.moves).toHaveLength(0);
    rerender(<Tabs at={2} />);
    expect(light.style.left).toBe("100px");
    expect(motion.moves[0]!.frames[0]).toEqual({ transform: "translate(-100px, 0px) scale(1, 1)" });
  });

  it("is dark while the row has no place on the page", () => {
    const { container } = render(<Tabs at={1} />);
    expect(container.querySelector<HTMLElement>(".moving-light")!.dataset.on).toBeUndefined();
  });
});

describe("Reveal", () => {
  it("is not on the page when closed, and goes at once where nothing moves", () => {
    const { rerender } = render(<Reveal open={false}>inside</Reveal>);
    expect(screen.queryByText("inside")).toBeNull();
    rerender(<Reveal open>inside</Reveal>);
    expect(screen.getByText("inside")).toBeTruthy();
    rerender(<Reveal open={false}>inside</Reveal>);
    expect(screen.queryByText("inside")).toBeNull();
  });

  it("cannot be reached while it closes, and can be opened again meanwhile", () => {
    motion = fakeMotion();
    const { rerender, container } = render(<Reveal open>inside</Reveal>);
    expect(motion.moves).toHaveLength(0);
    rerender(<Reveal open={false}>inside</Reveal>);
    const box = container.querySelector<HTMLElement>(".reveal")!;
    expect(box.hasAttribute("inert")).toBe(true);
    const closing = motion.moves[0]!.animation;
    rerender(<Reveal open>inside</Reveal>);
    expect(box.hasAttribute("inert")).toBe(false);
    act(() => closing.onfinish?.());
    expect(screen.getByText("inside")).toBeTruthy();
    rerender(<Reveal open={false}>inside</Reveal>);
    act(() => motion!.moves.at(-1)!.animation.onfinish?.());
    expect(screen.queryByText("inside")).toBeNull();
  });
});

describe("Changing", () => {
  it("writes the new words at once, and does not move again while they keep changing", () => {
    motion = fakeMotion();
    const now = vi.spyOn(performance, "now").mockReturnValue(1000);
    const { rerender, container } = render(<Changing value={1} />);
    expect(motion.moves).toHaveLength(0);
    rerender(<Changing value={2} />);
    expect(container.textContent).toBe("2");
    expect(motion.moves).toHaveLength(1);
    now.mockReturnValue(1100);
    rerender(<Changing value={3} />);
    expect(container.textContent).toBe("3");
    expect(motion.moves).toHaveLength(1);
  });
});

describe("Progress", () => {
  it("is read out with its name and percentage, and lights up only while it moves", () => {
    vi.useFakeTimers();
    const { rerender } = render(<Progress value={0.4} label="Loading" />);
    const bar = screen.getByRole("progressbar", { name: "Loading" });
    expect(bar.getAttribute("aria-valuenow")).toBe("40");
    expect(bar.style.getPropertyValue("--done")).toBe("0.4");
    expect(bar.dataset.coming).toBeUndefined();
    rerender(<Progress value={0.5} label="Loading" />);
    expect(bar.dataset.coming).toBe("");
    act(() => void vi.advanceTimersByTime(3000));
    expect(bar.dataset.coming).toBeUndefined();
  });

  it("gives no percentage while nobody knows it, and is a picture without a name", () => {
    render(<Progress value={null} label="Loading" />);
    expect(screen.getByRole("progressbar").hasAttribute("aria-valuenow")).toBe(false);
    cleanup();
    const { container } = render(<Progress value={2} />);
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect((container.firstElementChild as HTMLElement).style.getPropertyValue("--done")).toBe("1");
  });
});

describe("marks", () => {
  function Mark(props: { ok: boolean }) {
    return <DoneMark draw={useJustHappened(props.ok)} />;
  }
  it("draws what happens while it is watched, not what was done long ago", () => {
    const { container, rerender } = render(<Mark ok />);
    expect(container.querySelector(".mark-draw")).toBeNull();
    rerender(<Mark ok={false} />);
    rerender(<Mark ok />);
    expect(container.querySelector(".mark-draw")).toBeTruthy();
  });
  it("is only a picture", () => {
    const { container } = render(<FailedMark />);
    expect(container.querySelector("svg")!.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("Meter", () => {
  const values = (el: Element) => ["--all", "--model"].map((n) => (el as HTMLElement).style.getPropertyValue(n));
  it("draws the figure, and never more of the model's than of all", () => {
    const { container } = render(<Meter value={0.5} model={0.8} />);
    expect(values(container.firstElementChild!)).toEqual(["0.5", "0.5"]);
  });
  it("shows a little for anything that is not nothing, and nothing for nothing", () => {
    const { container, rerender } = render(<Meter value={0.005} />);
    expect(values(container.firstElementChild!)[0]).toBe("0.04");
    rerender(<Meter value={0} />);
    expect(values(container.firstElementChild!)[0]).toBe("0");
    rerender(<Meter value={null} />);
    expect(container.firstElementChild!.hasAttribute("data-known")).toBe(false);
  });
});

describe("files held over the window", () => {
  function Place(props: { off?: boolean }) {
    const el = createRef<HTMLDivElement>();
    const [ref] = useState(el);
    const where = useFilesOver(ref, props.off);
    return (
      <div ref={ref}>
        <DropVeil over={where} label="Drop here" />
      </div>
    );
  }
  const veil = () => document.querySelector<HTMLElement>("[data-drop-veil]");

  it("says where they are, and is gone when they are let go or taken away", async () => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, right: 100, bottom: 100, width: 100, height: 100 } as DOMRect);
    render(<Place />);
    await act(async () => {});
    expect(veil()).toBeNull();
    act(() => over.tell!({ x: 500, y: 500 }));
    expect(veil()!.dataset.dropVeil).toBe("window");
    act(() => over.tell!({ x: 50, y: 50 }));
    expect(veil()!.dataset.dropVeil).toBe("here");
    act(() => over.tell!(null));
    expect(veil()).toBeNull();
    // The page's own events, for the systems where the app's do not come.
    fireEvent(window, Object.assign(new Event("dragover"), { clientX: 5, clientY: 5, dataTransfer: { types: ["Files"] } }));
    expect(veil()!.dataset.dropVeil).toBe("here");
    fireEvent(window, new Event("drop"));
    expect(veil()).toBeNull();
  });

  it("is not for words dragged in the page, nor while it is off", async () => {
    const { rerender } = render(<Place />);
    await act(async () => {});
    fireEvent(window, Object.assign(new Event("dragover"), { clientX: 5, clientY: 5, dataTransfer: { types: ["text/plain"] } }));
    expect(veil()).toBeNull();
    rerender(<Place off />);
    expect(over.tell).toBeNull();
  });
});

describe("useSectionArrival", () => {
  function Stage(props: { at: number }) {
    const el = useRef<HTMLDivElement>(null);
    useSectionArrival(el, props.at);
    return (
      <div ref={el}>
        {[0, 1].map((i) => (
          <div key={i} id={`section-${i}`} hidden={i !== props.at} />
        ))}
      </div>
    );
  }
  it("brings the shown section in from its side, and not the first one", () => {
    motion = fakeMotion();
    const { rerender } = render(<Stage at={0} />);
    expect(motion.moves).toHaveLength(0);
    rerender(<Stage at={1} />);
    rerender(<Stage at={0} />);
    expect(motion.moves.map((m) => [m.el.id, m.frames[0]!.transform])).toEqual([
      ["section-1", "translateX(14px)"],
      ["section-0", "translateX(-14px)"],
    ]);
  });
});

describe("drawings", () => {
  it("is a picture beside words: hidden, with colours of its own ids", () => {
    const { container } = render(
      <>
        <Scene name="chat" />
        <Scene name="error" />
      </>,
    );
    const drawings = [...container.querySelectorAll("svg")];
    expect(drawings.every((s) => s.getAttribute("aria-hidden") === "true")).toBe(true);
    const ids = [...container.querySelectorAll("[id]")].map((e) => e.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) expect(id).toMatch(/^[\w-]+$/);
    // Where something is wrong no light falls.
    expect(drawings[1]!.querySelector(".scene-cast")).toBeNull();
  });

  it("holds an empty place's words and what to do about it", () => {
    render(
      <EmptyPanel scene="search" title="No chats match." titleAs="h2" actions={<button type="button">Clear</button>}>
        Try other words.
      </EmptyPanel>,
    );
    expect(screen.getByRole("heading", { level: 2, name: "No chats match." })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear" })).toBeTruthy();
    expect(screen.getByText("Try other words.")).toBeTruthy();
  });

  it("puts an icon in its tile without a name of its own", () => {
    const { container } = render(<IconTile icon={Mic} tone="danger" />);
    expect((container.firstElementChild as HTMLElement).dataset.tone).toBe("danger");
    expect(container.firstElementChild!.getAttribute("aria-hidden")).toBe("true");
  });

  it("moves its sound bars by themselves only where no loudness is known", () => {
    const { container } = render(
      <>
        <SoundBars />
        <SoundBars level={1.4} ink />
      </>,
    );
    const [alone, level] = [...container.children] as HTMLElement[];
    expect(alone!.className).not.toContain("voice-bars-level");
    expect(level!.className).toContain("voice-bars-level");
    expect(level!.style.getPropertyValue("--level")).toBe("1");
  });
});
