// [0.4.0 A3] Send pressed while the model loads: the message waits in the box and goes when the
// model is ready; Don't send takes it back.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import { COMPOSER_WORDS } from "../lib/words";

vi.mock("../lib/ipc", () => ({
  searchMentions: vi.fn(async () => ({ hits: [], indexing: false, files: 0, folders: 0 })),
  resolveMentions: vi.fn(async () => []),
}));
vi.mock("./AllowAllButton", () => ({ ApprovalHint: () => null }));
vi.mock("./studio/api");

const { Composer } = await import("./Composer");
const { useDrafts } = await import("../store/drafts");

type Props = Parameters<typeof Composer>[0];

const LOADING = "The model is still loading…";
const onSend = vi.fn<Props["onSend"]>();
const onStop = vi.fn();

function ui(over: Partial<Props> = {}) {
  return <Composer busy={false} disabledReason={null} chatId={3} onSend={onSend} onStop={onStop} {...over} />;
}

const box = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
const send = () => screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;
const type = (value: string) => fireEvent.change(box(), { target: { value } });
const queuedLine = () => document.querySelector("[data-queued]");

beforeEach(() => {
  onSend.mockReset();
  onSend.mockResolvedValue(true);
});
afterEach(() => {
  cleanup();
  useDrafts.setState({ byChat: {} });
});

describe("Send while the model loads", () => {
  it("queues instead of sending: the line shows, the box is read only, the text stays", () => {
    render(ui({ holdReason: LOADING }));
    expect(box().placeholder).toBe(LOADING);
    type("Hello");
    expect(send().disabled).toBe(false);
    expect(send().getAttribute("data-tip")).toBe(COMPOSER_WORDS.queuedSendTitle);
    fireEvent.click(send());
    expect(onSend).not.toHaveBeenCalled();
    expect(queuedLine()?.textContent).toBe(COMPOSER_WORDS.queued);
    expect(box().readOnly).toBe(true);
    expect(box().getAttribute("aria-readonly")).toBe("true");
    expect(box().value).toBe("Hello");
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(screen.getByRole("button", { name: "Don't send" })).toBeTruthy();
  });

  it("turns the microphone off while a message waits, and back on when it is taken back", () => {
    render(ui({ holdReason: LOADING }));
    const mic = () => document.querySelector("[data-dictate-button='chat']") as HTMLButtonElement;
    expect(mic().disabled).toBe(false);
    type("Hello");
    fireEvent.click(send());
    expect(mic().disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Don't send" }));
    expect(mic().disabled).toBe(false);
  });

  it("sends once when the hold ends, and empties the box once the app took it", async () => {
    const view = render(ui({ holdReason: LOADING }));
    type("Hello");
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(queuedLine()).toBeTruthy();
    await act(async () => {
      view.rerender(ui({ holdReason: null }));
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(onSend.mock.calls[0]?.[0]).toBe("Hello");
    expect(queuedLine()).toBeNull();
    expect(box().readOnly).toBe(false);
    expect(box().value).toBe("");
    // More renders do not send it again.
    await act(async () => {
      view.rerender(ui({ holdReason: null, busy: true }));
      view.rerender(ui({ holdReason: null }));
    });
    expect(onSend).toHaveBeenCalledTimes(1);
  });

  it("Don't send cancels and keeps the text", async () => {
    const view = render(ui({ holdReason: LOADING }));
    type("Hello");
    fireEvent.click(send());
    fireEvent.click(screen.getByRole("button", { name: "Don't send" }));
    expect(queuedLine()).toBeNull();
    expect(box().readOnly).toBe(false);
    expect(box().value).toBe("Hello");
    await act(async () => {
      view.rerender(ui({ holdReason: null }));
    });
    expect(onSend).not.toHaveBeenCalled();
    expect(box().value).toBe("Hello");
  });

  it("a hold that ends in a refusal drops the queue and says so", async () => {
    const view = render(ui({ holdReason: LOADING }));
    type("Hello");
    fireEvent.click(send());
    await act(async () => {
      view.rerender(ui({ holdReason: null, disabledReason: "The model didn't load." }));
    });
    expect(onSend).not.toHaveBeenCalled();
    expect(queuedLine()).toBeNull();
    expect(document.querySelector("[data-queue-unsent]")?.textContent).toBe(COMPOSER_WORDS.queueDropped);
    expect(box().value).toBe("Hello");
    // The next keystroke takes the note away.
    type("Hello again");
    expect(document.querySelector("[data-queue-unsent]")).toBeNull();
  });

  it("opening another chat cancels the queue, and the message stays in its own box", async () => {
    const view = render(ui({ holdReason: LOADING }));
    type("Hello");
    fireEvent.click(send());
    await act(async () => {
      view.rerender(ui({ holdReason: null, chatId: 4 }));
    });
    expect(onSend).not.toHaveBeenCalled();
    expect(queuedLine()).toBeNull();
    expect(box().value).toBe("");
    await act(async () => {
      view.rerender(ui({ holdReason: null, chatId: 3 }));
    });
    expect(onSend).not.toHaveBeenCalled();
    expect(box().value).toBe("Hello");
  });

  it("an empty box queues nothing", () => {
    render(ui({ holdReason: LOADING }));
    expect(send().disabled).toBe(true);
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(queuedLine()).toBeNull();
  });

  it("disabledReason still blocks Send", () => {
    render(ui({ holdReason: LOADING, disabledReason: "Choose a model above to start chatting" }));
    type("Hello");
    expect(send().disabled).toBe(true);
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(queuedLine()).toBeNull();
    expect(box().placeholder).toBe("Choose a model above to start chatting");
  });

  it("with no hold, Send behaves as before", async () => {
    render(ui());
    type("Hello");
    expect(send().getAttribute("data-tip")).toBe("Send (Enter)");
    await act(async () => {
      fireEvent.click(send());
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(queuedLine()).toBeNull();
  });

  it("B6: a held message keeps its sentence as the status and shows the time left under it, outside the live region", async () => {
    vi.useFakeTimers();
    const { useApp } = await import("../store/app");
    try {
      vi.setSystemTime(new Date(10_000));
      useApp.setState({
        runtime: { state: "starting", modelPath: "/m.gguf", progress: 0.05, loadStage: { kind: "readingModel" } } as never,
      });
      render(ui({ holdReason: LOADING }));
      type("Hello");
      fireEvent.click(send());
      expect(queuedLine()?.textContent).toBe(COMPOSER_WORDS.queued);
      expect(document.querySelector("[data-load-left]")).toBeNull();

      // Advance 5 s, progress 0.05 -> 0.25 => 0.04/s => 0.75 left = 18.75s -> rounds to 20s
      await act(async () => {
        vi.advanceTimersByTime(5000);
        useApp.setState({
          runtime: { state: "starting", modelPath: "/m.gguf", progress: 0.25, loadStage: { kind: "readingModel" } } as never,
        });
      });
      const left = document.querySelector("[data-load-left]") as HTMLElement;
      expect(left).toBeTruthy();
      expect(left.textContent).toBe("About 20 seconds left");
      expect(left.closest("[aria-live]")).toBeNull();
      expect(queuedLine()?.textContent).toBe(COMPOSER_WORDS.queued);

      // Next progress update changes time left without altering the status node.
      await act(async () => {
        vi.advanceTimersByTime(5000);
        useApp.setState({
          runtime: { state: "starting", modelPath: "/m.gguf", progress: 0.45, loadStage: { kind: "readingModel" } } as never,
        });
      });
      expect(document.querySelector("[data-load-left]")?.textContent).toBe("About 15 seconds left");
      expect(queuedLine()?.textContent).toBe(COMPOSER_WORDS.queued);
    } finally {
      useApp.setState({ runtime: null });
      vi.useRealTimers();
    }
  });
});

// The model was unloaded for being idle: Send loads it again, and the message waits for that.
describe("Send that wakes an unloaded model", () => {
  it("a load refused at once gives the box back with the note, and nothing is sent", async () => {
    let ended: (loaded: boolean) => void = () => undefined;
    const wake = vi.fn(() => new Promise<boolean>((resolve) => (ended = resolve)));
    const view = render(ui({ onWakeBeforeSend: wake }));
    type("Hello");
    fireEvent.click(send());
    expect(wake).toHaveBeenCalledTimes(1);
    expect(box().readOnly).toBe(true);
    // As ChatView does while the load runs, and after it was refused.
    view.rerender(ui({ holdReason: LOADING }));
    view.rerender(ui({ onWakeBeforeSend: wake }));
    await act(async () => ended(false));
    expect(queuedLine()).toBeNull();
    expect(box().readOnly).toBe(false);
    expect(box().value).toBe("Hello");
    expect(document.querySelector("[data-queue-unsent]")?.textContent).toBe(COMPOSER_WORDS.queueDropped);
    expect(onSend).not.toHaveBeenCalled();
  });

  it("a load that worked before the page heard of it keeps the message waiting, then sends it", async () => {
    const wake = vi.fn(async () => true);
    const view = render(ui({ onWakeBeforeSend: wake }));
    type("Hello");
    await act(async () => void fireEvent.click(send()));
    expect(queuedLine()).toBeTruthy();
    await act(async () => view.rerender(ui()));
    expect(onSend).toHaveBeenCalledTimes(1);
  });
});
