// The chat box and Talk (0.4.1 T5): the Talk button beside the mic, the talk panel in the box's
// place while Talk is on (in the same frame), and the box's reason it cannot send told to Talk.
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { act, cleanup, fireEvent, render as renderBare, screen } from "@testing-library/react";
import type { ReactElement } from "react";

vi.mock("../lib/ipc", () => ({ searchMentions: vi.fn(), resolveMentions: vi.fn() }));
vi.mock("./AllowAllButton", () => ({ ApprovalHint: () => null }));
vi.mock("./studio/api");

const { Composer } = await import("./Composer");
const { useTalk } = await import("../store/talk");
const { useDrafts } = await import("../store/drafts");
const { DICTATE, TALK } = await import("../lib/words");
const { UiProviders } = await import("./ui/UiProviders");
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

// The Talk button's tooltip needs the app's provider, as App has above it.
function render(ui: ReactElement) {
  return renderBare(ui, { wrapper: UiProviders });
}

function box(
  props: { disabledReason?: string | null; holdReason?: string | null; onSend?: () => Promise<boolean> } = {},
) {
  return (
    <Composer
      busy={false}
      disabledReason={props.disabledReason ?? null}
      holdReason={props.holdReason ?? null}
      chatId={3}
      onSend={props.onSend ?? (() => Promise.resolve(true))}
      onStop={() => undefined}
    />
  );
}

const message = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;

describe("Composer and Talk", () => {
  it("puts the Talk button right after the mic", () => {
    render(box());
    const mic = screen.getByRole("button", { name: DICTATE.button.name });
    const talk = screen.getByRole("button", { name: TALK.button });
    expect(mic.nextElementSibling).toBe(talk);
    // Drawn as the mic is: the same chip, size and colours.
    const look = (el: Element) => el.className.split(/\s+/).sort().join(" ");
    expect(look(talk)).toBe(look(mic));
  });

  it("B4.2: with the tip open, Talk is still the mic's next sibling", () => {
    window.localStorage.removeItem("harnessui.composerTipSeen");
    render(box());
    fireEvent.click(message());
    const tip = screen.getByRole("dialog", { name: "What Dictate and Talk do" });
    expect(tip.closest("[data-composer]")).toBeNull();
    const mic = screen.getByRole("button", { name: DICTATE.button.name });
    const talk = screen.getByRole("button", { name: TALK.button });
    expect(mic.nextElementSibling).toBe(talk);
    const look = (el: Element) => el.className.split(/\s+/).sort().join(" ");
    expect(look(talk)).toBe(look(mic));
  });

  it("B4.3: the Talk panel's line is the same kind of part", () => {
    render(box());
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    const span = screen.getByText(TALK.hint);
    expect(span.tagName).toBe("SPAN");
    expect(span.className.split(/\s+/)).toEqual(["min-w-0", "@min-[36rem]/box:truncate"]);
    expect(span.getAttribute("title")).toBe(TALK.hint);
    expect(document.querySelector("[data-approval-hint]")).toBeNull();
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
    render(box());
    fireEvent.change(message(), { target: { value: "half a thought" } });
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    act(() => useTalk.setState({ phase: "off", line: "" }));
    expect(message().value).toBe("half a thought");
  });

  it("T5 M6: writes no suggestion into the box hidden while Talk is on", () => {
    render(box());
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    act(() => {
      window.dispatchEvent(new CustomEvent("app:compose", { detail: "Tell me a story" }));
    });
    act(() => useTalk.setState({ phase: "off", line: "" }));
    expect(message().value).toBe("");
    act(() => {
      window.dispatchEvent(new CustomEvent("app:compose", { detail: "Tell me a story" }));
    });
    expect(message().value).toBe("Tell me a story");
  });

  it("leaves the keyboard where it is at the end when it is elsewhere on the page", () => {
    render(
      <>
        <input aria-label="Elsewhere" />
        {box()}
      </>,
    );
    act(() => useTalk.setState({ phase: "listening", line: TALK.listening }));
    const elsewhere = screen.getByRole("textbox", { name: "Elsewhere" });
    act(() => {
      elsewhere.focus();
    });
    act(() => useTalk.setState({ phase: "off", line: "" }));
    expect(document.activeElement).toBe(elsewhere);
  });

  it("T5 M12: the Talk button is off while the box's own send is on its way", async () => {
    let answer: (ok: boolean) => void = () => undefined;
    const onSend = () =>
      new Promise<boolean>((resolve) => {
        answer = resolve;
      });
    render(box({ onSend }));
    fireEvent.change(message(), { target: { value: "hello" } });
    const talk = () => screen.getByRole("button", { name: TALK.button }) as HTMLButtonElement;
    expect(talk().disabled).toBe(false);
    await act(async () => {
      fireEvent.keyDown(message(), { key: "Enter" });
      await Promise.resolve();
    });
    expect(talk().disabled).toBe(true);
    await act(async () => {
      answer(true);
      await Promise.resolve();
    });
    expect(talk().disabled).toBe(false);
  });

  it("T5 M3: gives the talk panel what to offer for the chat model", () => {
    render(
      <Composer
        busy={false}
        disabledReason="The model is not loaded"
        chatId={3}
        talkChatFix="load"
        onSend={() => Promise.resolve(true)}
        onStop={() => undefined}
      />,
    );
    act(() =>
      useTalk.setState({
        phase: "needs",
        line: TALK.needs,
        needs: [{ need: "chat", sizeBytes: null, catalogId: null, line: "The model is not loaded" }],
      }),
    );
    expect(screen.getByRole("button", { name: TALK.load })).toBeTruthy();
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
