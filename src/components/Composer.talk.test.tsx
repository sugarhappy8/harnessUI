// The chat box and Talk (0.4.1 T5): the Talk button beside the mic, the talk panel in the box's
// place while Talk is on (in the same frame), and the box's reason it cannot send told to Talk.
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";

vi.mock("../lib/ipc", () => ({ searchMentions: vi.fn(), resolveMentions: vi.fn() }));
vi.mock("./AllowAllButton", () => ({ ApprovalHint: () => null }));
vi.mock("./studio/api");

const { Composer } = await import("./Composer");
const { useTalk } = await import("../store/talk");
const { useDrafts } = await import("../store/drafts");
const { DICTATE, TALK } = await import("../lib/words");
const INITIAL = useTalk.getState();

let setChatBlock: Mock<(reason: string | null) => void>;

beforeEach(() => {
  setChatBlock = vi.fn<(reason: string | null) => void>();
  useTalk.setState({ setChatBlock, end: vi.fn(), start: vi.fn(() => Promise.resolve()) });
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => undefined);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  useTalk.setState(INITIAL, true);
  useDrafts.setState({ byChat: {} });
});

function box(props: { disabledReason?: string | null; holdReason?: string | null } = {}) {
  return (
    <Composer
      busy={false}
      disabledReason={props.disabledReason ?? null}
      holdReason={props.holdReason ?? null}
      chatId={3}
      onSend={() => Promise.resolve(true)}
      onStop={() => undefined}
    />
  );
}

describe("Composer and Talk", () => {
  it("puts the Talk button right after the mic", () => {
    render(box());
    const mic = screen.getByRole("button", { name: DICTATE.button.speak });
    const talk = screen.getByRole("button", { name: TALK.button });
    expect(mic.nextElementSibling).toBe(talk);
    // Drawn as the mic is: the same chip, size and colours.
    const look = (el: Element) => el.className.split(/\s+/).sort().join(" ");
    expect(look(talk)).toBe(look(mic));
  });

  it("shows the talk panel in the box's frame while Talk is on, and the box again after", () => {
    const { container } = render(box());
    const frame = container.querySelector(".composer")!;
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    const panel = screen.getByRole("group", { name: TALK.panel });
    expect(frame.contains(panel)).toBe(true);
    expect(screen.queryByRole("combobox", { name: "Message" })).toBeNull();
    expect(screen.queryByRole("button", { name: TALK.button })).toBeNull();
    expect(screen.getByText(TALK.hint)).toBeTruthy();
    act(() => useTalk.setState({ phase: "off", line: "" }));
    expect(screen.queryByRole("group", { name: TALK.panel })).toBeNull();
    const message = screen.getByRole("combobox", { name: "Message" });
    expect(document.activeElement).toBe(message);
    expect(screen.queryByText(TALK.hint)).toBeNull();
  });

  it("keeps what was written while Talk is on", () => {
    useDrafts.setState({ byChat: {} });
    render(box());
    const message = screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
    act(() => {
      message.focus();
    });
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    act(() => useTalk.setState({ phase: "off", line: "" }));
    expect(screen.getByRole("combobox", { name: "Message" })).toBe(message);
  });

  it("tells Talk the box's reason it cannot send, the hold's when only that, and none", () => {
    const { rerender } = render(box({ disabledReason: "Choose a model above to start chatting" }));
    expect(setChatBlock).toHaveBeenLastCalledWith("Choose a model above to start chatting");
    rerender(box({ holdReason: "The model is still loading…" }));
    expect(setChatBlock).toHaveBeenLastCalledWith("The model is still loading…");
    rerender(box());
    expect(setChatBlock).toHaveBeenLastCalledWith(null);
  });
});
