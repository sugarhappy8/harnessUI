// The chat box's Talk button (0.4.1 T5, design section 2): beside the mic, off while a reply is
// being written by a send that is not Talk's, while the mic button records, and when the box says
// no new message can start now.
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { act, cleanup, fireEvent, render as renderBare, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { TALK } from "../../lib/words";
import { useApp } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { useTalk } from "../../store/talk";
import { UiProviders } from "../ui/UiProviders";
import { TalkButton } from "./TalkButton";

// The app's tooltip needs its provider, as App has above it.
function render(ui: ReactElement) {
  return renderBare(ui, { wrapper: UiProviders });
}

const INITIAL_TALK = useTalk.getState();
const INITIAL_APP = useApp.getState();
let start: Mock<() => Promise<void>>;

beforeEach(() => {
  start = vi.fn<() => Promise<void>>(() => Promise.resolve());
  useTalk.setState({ start });
  useDictate.setState({ phase: "idle", where: null });
});

afterEach(() => {
  cleanup();
  useTalk.setState(INITIAL_TALK, true);
  useApp.setState(INITIAL_APP, true);
  useDictate.setState({ phase: "idle", where: null });
});

const button = () => screen.getByRole("button", { name: TALK.button }) as HTMLButtonElement;

describe("TalkButton", () => {
  it("is named 'Talk with the model', with the app's tooltip (no native title), and starts Talk", () => {
    render(<TalkButton />);
    expect(button().getAttribute("title")).toBeNull();
    // Radix's trigger marks the button it shows the tip for.
    expect(button().getAttribute("data-state")).toBe("closed");
    expect(button().disabled).toBe(false);
    fireEvent.click(button());
    expect(start).toHaveBeenCalledTimes(1);
  });

  it("is off while a reply is being written", () => {
    act(() => useApp.setState({ generation: { chatId: 4 } as never }));
    render(<TalkButton />);
    expect(button().disabled).toBe(true);
    fireEvent.click(button());
    expect(start).not.toHaveBeenCalled();
    act(() => useApp.setState({ generation: null }));
    expect(button().disabled).toBe(false);
  });

  it("is off while the mic button records or turns speech into text", () => {
    act(() => useDictate.setState({ phase: "recording", where: "chat" }));
    render(<TalkButton />);
    expect(button().disabled).toBe(true);
    act(() => useDictate.setState({ phase: "working", where: "chat" }));
    expect(button().disabled).toBe(true);
  });

  it("T5 I1: makes no audio context when pressed", () => {
    const made = vi.fn();
    vi.stubGlobal(
      "AudioContext",
      class {
        constructor() {
          made();
        }
      },
    );
    render(<TalkButton />);
    fireEvent.click(button());
    vi.unstubAllGlobals();
    expect(made).not.toHaveBeenCalled();
  });

  it("is off when the box says so (a message waits to be sent)", () => {
    render(<TalkButton disabled />);
    expect(button().disabled).toBe(true);
  });

  it("B4.1: shows the word Talk beside the icon and keeps its name and tooltip", () => {
    render(<TalkButton />);
    const btn = button();
    expect(btn.getAttribute("title")).toBeNull();
    const word = btn.lastElementChild;
    expect(word?.tagName).toBe("SPAN");
    expect(word?.textContent).toBe(TALK.word);
    expect(word?.className.split(/\s+/)).toEqual(["hidden", "@min-[44rem]/box:inline"]);
  });
});
