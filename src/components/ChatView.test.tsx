import type { ComponentProps } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ChatDetail, ErrorInfo, MessageDto, ModelOption, RuntimeStatus, ToolCallDto } from "../lib/types";
import { CHAT_WORDS, TOOLS_REFUSED } from "../lib/words";
import { stubMeasure } from "../lib/testing/measure";
import { HEADER_CONTROL } from "./ui/styles";

// The header's own components talk to the backend; the chat's layout is what is tested here.
// [0.5.0 A7] The one command the chat itself sends: *Try tools again*.
const forgetRefusal = vi.hoisted(() => vi.fn());
const setChatThinkingLevel = vi.hoisted(() => vi.fn(async () => undefined));
vi.mock("../lib/ipc", () => ({
  isTauri: () => false,
  toolsRefusalForget: forgetRefusal,
  setChatThinkingLevel,
  getChat: vi.fn(async () => null),
}));
// [0.5.0 B20.3] The one Mac check (src/lib/shortcut.ts), switched by a test.
const platform = vi.hoisted(() => ({ mac: false }));
vi.mock("../lib/shortcut", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/shortcut")>();
  return {
    ...real,
    get isMac() {
      return platform.mac;
    },
  };
});
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
vi.mock("./ToolsPanel", () => ({ ToolsPanel: () => null }));
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null }));
vi.mock("./Composer", () => ({ Composer: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
// The messages are stand-ins, except in the tests that read what a screen reader hears of them
// (0.5.0 A5), which switch the real ones on.
const realMessages = vi.hoisted(() => ({ on: false }));
vi.mock("./MessageItem", async (importOriginal) => {
  const real = await importOriginal<typeof import("./MessageItem")>();
  return {
    MessageItem: (p: ComponentProps<typeof real.MessageItem>) =>
      realMessages.on ? (
        <real.MessageItem {...p} />
      ) : (
        <div data-message={p.message.id}>
          {p.message.text}
          {p.message.error && <p>{p.message.error.message}</p>}
          {/* [0.5.0 B3] The buttons of a too-long chat are the message's, drawn with its error. */}
          {p.errorActions}
        </div>
      ),
  };
});

// jsdom does not scroll.
Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
const { UiProviders } = await import("./ui/UiProviders");
const { ChatView, ContextMeter, ModelSettingsAction, SummaryDivider, contextMeterTitle, summaryDividerAfter } =
  await import("./ChatView");

function message(id: number, role: "user" | "assistant" | "tool", text: string, error: ErrorInfo | null = null): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
    role,
    text,
    reasoning: null,
    status: error ? "error" : "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error,
    createdAt: 0,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
  };
}

const tooLong: ErrorInfo = {
  code: "context_full",
  message: "This chat is too long for the model to remember, even after summarising.",
  nextStep: "Start a new chat, or choose Model settings to let this model remember more.",
  details: "",
};

function detail(modelRef: string, summary: ChatDetail["summary"], messages: MessageDto[]): ChatDetail {
  return {
    chat: {
      id: 1,
      title: "t",
      modelRef,
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: true,
      workingFolder: null,
    },
    messages,
    summary,
  };
}

function show(d: ChatDetail) {
  useApp.setState({ activeChatId: 1, detail: d, generation: null, turnNotes: null, error: null, approvals: [] });
  return render(<ChatView />);
}

describe("the summary's line in the chat", () => {
  afterEach(cleanup);

  it("goes under the last shown message the summary stands for", () => {
    const shown = [message(1, "user", "a"), message(2, "assistant", "b"), message(5, "user", "c"), message(6, "assistant", "d")];
    // The summary ends at a tool result (4): its card is in the row of message 2.
    expect(summaryDividerAfter(shown, 4)).toBe(2);
    expect(summaryDividerAfter(shown, 5)).toBe(5);
    expect(summaryDividerAfter(shown, 100)).toBe(6);
    expect(summaryDividerAfter(shown, 0)).toBeNull();
  });

  it("says what it means and shows the summary as plain text on request", () => {
    render(<SummaryDivider text={"Goal: plan the trip.\n<b>Decisions</b>: <img src=x onerror=alert(1)>"} />);
    expect(screen.getByText(/Above this line, the model sees a summary instead of the messages\./)).toBeTruthy();
    const button = screen.getByRole("button", { name: "Show summary" });
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(document.querySelector("[data-summary-text]")).toBeNull();
    fireEvent.click(button);
    const text = document.querySelector("[data-summary-text]")!;
    // Model output, never markup: the tags are text and nothing is drawn from them.
    expect(text.textContent).toBe("Goal: plan the trip.\n<b>Decisions</b>: <img src=x onerror=alert(1)>");
    expect(text.querySelector("b, img")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Hide summary" }));
    expect(document.querySelector("[data-summary-text]")).toBeNull();
  });

  it("is drawn once, in the chat, under the right message", () => {
    const messages = [
      message(1, "user", "first question"),
      message(2, "assistant", "first answer"),
      message(3, "user", "second question"),
      message(4, "assistant", "second answer"),
    ];
    show(detail("remote:1:m", { lastMessageId: 2, text: "Goal: answer two questions." }, messages));
    const lines = document.querySelectorAll("[data-summary-divider]");
    expect(lines).toHaveLength(1);
    const row = lines[0]!.closest(".message-row")!;
    expect(row.querySelector("[data-message]")!.getAttribute("data-message")).toBe("2");
    fireEvent.click(screen.getByRole("button", { name: "Show summary" }));
    expect(screen.getByText("Goal: answer two questions.")).toBeTruthy();
  });

  it("is not drawn for a chat without a summary", () => {
    show(detail("remote:1:m", null, [message(1, "user", "hi"), message(2, "assistant", "hello")]));
    expect(document.querySelector("[data-summary-divider]")).toBeNull();
    cleanup();
    // An older chat detail without the field.
    const old = detail("remote:1:m", null, [message(1, "user", "hi")]);
    delete old.summary;
    show(old);
    expect(document.querySelector("[data-summary-divider]")).toBeNull();
  });
});

describe("the Model settings button under a too-long error", () => {
  afterEach(cleanup);

  it("opens this chat's model settings when the model is local", () => {
    const opened = vi.fn();
    const listener = (e: Event) => opened((e as CustomEvent<string>).detail);
    window.addEventListener("app:open-model-settings", listener);
    show(detail("local:/models/small.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", tooLong)]));
    fireEvent.click(screen.getByRole("button", { name: "Model settings" }));
    expect(opened).toHaveBeenCalledWith("/models/small.gguf");
    window.removeEventListener("app:open-model-settings", listener);
  });

  it("is offered for every error about the chat no longer fitting, and only those", () => {
    // [0.0.6] Pinned instructions that do not fit get more room with a larger memory too.
    for (const code of ["context_full", "context_overflow", "tools_do_not_fit", "pinned_do_not_fit"]) {
      show(detail("local:/m.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", { ...tooLong, code })]));
      expect(screen.getAllByRole("button", { name: "Model settings" })).toHaveLength(1);
      cleanup();
    }
    show(detail("local:/m.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", { ...tooLong, code: "network" })]));
    expect(screen.queryByRole("button", { name: "Model settings" })).toBeNull();
  });

  it("is not offered for a model on an endpoint, whose size the app does not choose", () => {
    show(detail("remote:1:m", null, [message(1, "user", "hi"), message(2, "assistant", "", tooLong)]));
    expect(screen.queryByRole("button", { name: "Model settings" })).toBeNull();
    // [0.4.0 A3] But what else a too-long chat can do is offered there too.
    expect(screen.getByRole("button", { name: "Start a new chat" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Summarise and continue in a new chat" })).toBeTruthy();
  });

  it("names the model it opens", () => {
    const opened = vi.fn();
    const listener = (e: Event) => opened((e as CustomEvent<string>).detail);
    window.addEventListener("app:open-model-settings", listener);
    render(<ModelSettingsAction path={"C:\\models\\a b.gguf"} />);
    fireEvent.click(screen.getByRole("button", { name: "Model settings" }));
    expect(opened).toHaveBeenCalledWith("C:\\models\\a b.gguf");
    window.removeEventListener("app:open-model-settings", listener);
  });
});

// [0.5.0 B3] The buttons that go with a too-long error are drawn inside its notice (the message's
// own, handed down by ChatView), not as a row of their own after the reply's tool cards.
describe("the buttons of a too-long reply (0.5.0 B3)", () => {
  beforeEach(() => {
    realMessages.on = true;
  });
  afterEach(() => {
    cleanup();
    realMessages.on = false;
  });

  const labels = (root: Element) => [...root.querySelectorAll("button")].map((b) => b.textContent?.trim());

  it("B3: the newest too-long reply's notice holds Summarise, as the main button, and the two links", () => {
    show(detail("local:/models/small.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", tooLong)]));
    const notice = screen.getByRole("status");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(labels(notice)).toEqual(["Summarise and continue in a new chat", "Start a new chat", "Model settings"]);
    expect(notice.querySelectorAll(".btn-primary")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Summarise and continue in a new chat" }).classList.contains("btn-primary")).toBe(true);
    // Drawn once, and inside the notice: no row of its own after the reply.
    const row = document.querySelectorAll("[data-memory-actions]");
    expect(row).toHaveLength(1);
    expect(notice.contains(row[0]!)).toBe(true);
  });

  it("B3: an older too-long reply's notice has no Summarise, and each kind of error keeps its buttons", () => {
    show(
      detail("local:/models/small.gguf", null, [
        message(1, "user", "hi"),
        message(2, "assistant", "", tooLong),
        message(3, "user", "again"),
        message(4, "assistant", "Here is the answer."),
      ]),
    );
    expect(labels(screen.getByRole("status"))).toEqual(["Start a new chat", "Model settings"]);
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(0);
    cleanup();
    show(detail("local:/m.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", { ...tooLong, code: "tools_do_not_fit" })]));
    expect(labels(screen.getByRole("status"))).toEqual(["Choose tools", "Model settings"]);
    cleanup();
    show(detail("remote:1:m", null, [message(1, "user", "hi"), message(2, "assistant", "", { ...tooLong, code: "pinned_do_not_fit" })]));
    expect(labels(screen.getByRole("status"))).toEqual(["Edit pinned instructions"]);
    cleanup();
    // Another error is the red alert and has none of these.
    show(detail("local:/m.gguf", null, [message(1, "user", "hi"), message(2, "assistant", "", { ...tooLong, code: "network" })]));
    expect(screen.getByRole("alert").textContent).toContain(tooLong.message);
    expect(document.querySelector("[data-memory-actions]")).toBeNull();
  });
});

describe("a chat that carries on from another (0.4.0 A3)", () => {
  afterEach(cleanup);

  it("shows its first line as a note of the app, not as a message the person wrote", () => {
    const note = { ...message(1, "user", "This chat carries on from “Report”."), carriedFrom: "Report" };
    show(detail("remote:1:m", null, [note, message(2, "assistant", "Hello")]));
    expect(document.querySelector("[data-carried-note]")?.textContent).toBe(CHAT_WORDS.carriedNote("Report"));
    // No message of its own: nothing to edit or pin.
    expect(document.querySelector('[data-message="1"]')).toBeNull();
    expect(document.querySelector('[data-message="2"]')).toBeTruthy();
  });
});

describe("the meter", () => {
  afterEach(cleanup);

  it("says how much it can remember, in tokens and words", () => {
    expect(contextMeterTitle(1_200, 8_192)).toBe(
      "How much it can remember: 1,200 of 8,192 tokens used (about 900 of 6,000 words)",
    );
    // [0.0.6] Fewer words than the rounding shows: never "about 0".
    expect(contextMeterTitle(120, 8_192)).toBe(
      "How much it can remember: 120 of 8,192 tokens used (fewer than 100 of about 6,000 words)",
    );
    expect(contextMeterTitle(134, 4_096)).toBe(
      "How much it can remember: 134 of 4,096 tokens used (about 100 of 3,000 words)",
    );
    expect(contextMeterTitle(40, null)).toBe("How much it can remember: 40 tokens used");
    expect(contextMeterTitle(2_000, null)).toBe("How much it can remember: 2,000 tokens used (about 1,000 words)");
    render(<ContextMeter used={3_000} nCtx={4_096} />);
    const meterEl = document.querySelector("[data-context-meter]") as HTMLElement;
    expect(meterEl?.getAttribute("data-tip")).toMatch(/^How much it can remember: 3,000 of 4,096 tokens used/);
  });

  it("the context meter shows its hint when focused", async () => {
    render(<ContextMeter used={3_000} nCtx={4_096} />);
    const meterEl = document.querySelector("[data-context-meter]") as HTMLElement;
    await act(async () => {
      meterEl.focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toBe(
      "How much it can remember: 3,000 of 4,096 tokens used (about 2,000 of 3,000 words)",
    );
  });
});

describe("the header (header-layout)", () => {
  afterEach(() => {
    cleanup();
    useApp.setState({ runtime: null });
  });

  // The chat's own model (these chats are on /models/a.gguf), loaded and ready.
  const READY = {
    state: "ready",
    modelPath: "/models/a.gguf",
    nCtx: 4_096,
    thinking: true,
    supportsTools: true,
  } as RuntimeStatus;

  // [0.5.0 B2.1] Thinking moved to data-header-controls; System prompt and Panel moved into More.
  it("keeps the model and its lines in one group and the chat's buttons in another that wraps under it", () => {
    useApp.setState({ runtime: READY });
    const answered: MessageDto = { ...message(2, "assistant", "ok"), promptTokens: 50, completionTokens: 10 };
    show(detail("local:/models/a.gguf", null, [message(1, "user", "hi"), answered]));
    const header = document.querySelector("main header") as HTMLElement;
    // jsdom has no layout: the classes are checked here, the real widths (720 to 1,440 pixels)
    // in the e2e scenario header-layout.
    expect(header.className.split(" ")).toContain("flex-wrap");
    const model = header.querySelector("[data-header-model]") as HTMLElement;
    const controls = header.querySelector("[data-header-controls]") as HTMLElement;
    expect([...header.children]).toEqual([model, controls]);
    // The model's group asks for its parts at their shortest and takes the rest of the row, so
    // the buttons beside it sit at the row's right end; they keep their width and wrap among
    // themselves only when a row of their own is too narrow.
    for (const c of ["w-min", "grow", "min-w-0"]) expect(model.className.split(" ")).toContain(c);
    for (const c of ["flex-wrap", "max-w-full"]) expect(controls.className.split(" ")).toContain(c);
    // [0.3.0 C4 fix 1] On rows of their own (a narrow window) they start at the left edge, in line
    // with the model's name, not right-aligned with a ragged left edge.
    for (const c of ["ml-auto", "justify-end"]) expect(controls.className.split(" ")).not.toContain(c);
    // The meter stays with the model; Thinking, the folder chip and More sit in the buttons.
    expect(model.contains(document.querySelector("[data-context-meter]"))).toBe(true);
    expect(controls.contains(screen.getByRole("button", { name: "Thinking: Model's setting" }))).toBe(true);
    expect(controls.querySelector("[data-folder-chip]")).toBeTruthy();
    expect(controls.contains(screen.getByRole("button", { name: "More for this chat" }))).toBe(true);
    expect(screen.queryByRole("button", { name: "System prompt" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Panel" })).toBeNull();
  });

  // [0.5.0 B2.1, 0.6.0 C18] Thinking and More share the header's ghost look; System prompt and Panel are in More.
  it("draws Thinking and More in the header's one ghost look, only Thinking boxed", () => {
    useApp.setState({ runtime: READY, workbench: { open: true, tab: "artifacts" } });
    const answered: MessageDto = { ...message(2, "assistant", "ok"), promptTokens: 50, completionTokens: 10 };
    show(detail("local:/models/a.gguf", null, [message(1, "user", "hi"), answered]));
    const thinking = screen.getByRole("button", { name: "Thinking: Model's setting" });
    const more = screen.getByRole("button", { name: "More for this chat" });
    const classes = (e: Element) => e.className.split(" ");
    for (const b of [thinking, more]) {
      for (const c of HEADER_CONTROL.split(" ")) expect(classes(b), `${b.getAttribute("aria-label")}: ${c}`).toContain(c);
      expect(b.className).not.toMatch(/(^| )text-accent( |$)/);
    }
    // Thinking keeps its box: the border, the surface and the soft shadow.
    for (const c of ["border", "border-border", "bg-surface", "shadow-soft", "hover:border-border-strong"]) {
      expect(classes(thinking), c).toContain(c);
    }
    // More is a bare icon button: w-7, no border, ground, shadow, or aria-pressed.
    expect(classes(more)).toContain("w-7");
    expect(more.className).not.toMatch(/(^| )(border|border-border|bg-surface|shadow-soft)( |$)/);
    expect(more.hasAttribute("aria-pressed")).toBe(false);
    expect(thinking.getAttribute("aria-label")).toBe("Thinking: Model's setting");
    // The buttons' group starts level with the model's name, and ends with More.
    const controls = document.querySelector("[data-header-controls]") as HTMLElement;
    expect(controls.className.split(" ")).toContain("self-start");
    expect([...controls.querySelectorAll("button")].at(-1)).toBe(more);
  });

  // [0.3.0 C4 fix 1] A failed load's words (or a note under the ready line) take two or three
  // lines in a crowded header, and the model's name was centred against them, half a line below
  // the buttons. While the model's state has lines under its first line (`data-lines-below`), the
  // name, the meter beside it and the buttons all keep to the top row's 32 pixels, and the state
  // puts its first line on that row's centre (RuntimeIndicator.test.tsx).
  it("keeps the name, the meter and the buttons on one line while the state's lines run under it", () => {
    useApp.setState({ runtime: READY });
    const answered: MessageDto = { ...message(2, "assistant", "ok"), promptTokens: 50, completionTokens: 10 };
    show(detail("local:/models/a.gguf", null, [message(1, "user", "hi"), answered]));
    const classes = (selector: string) => (document.querySelector(selector) as HTMLElement).className.split(" ");
    expect(classes("[data-model-line]")).toContain("items-center");
    expect(classes("[data-model-line]")).toContain("has-[[data-lines-below]]:items-start");
    expect(classes("[data-header-model]")).toContain("@2xl:has-[[data-lines-below]]:items-start");
    // The meter's group is as high as that row, so it stays on the row's centre at the top.
    expect(classes("[data-model-status]")).toContain("@2xl:min-h-8");
    expect(classes("[data-header-controls]")).toContain("self-start");
  });

  it("says Thinking level in the same words at every width, never by its colour alone (header-layout r2)", () => {
    const answered: MessageDto = { ...message(2, "assistant", "ok"), promptTokens: 50, completionTokens: 10 };
    for (const on of [true, false]) {
      for (const messages of [[], [message(1, "user", "hi"), answered]]) {
        useApp.setState({ runtime: READY });
        const d = detail("local:/models/a.gguf", null, messages);
        show({ ...d, chat: { ...d.chat, thinking: on } });
        const want = on ? "Thinking: Model's setting" : "Thinking: Off";
        const button = screen.getByRole("button", { name: want });
        // [0.4.0, 0.6.0 C18] The same words at every width, in one piece: no short form, no class hides it.
        expect(button.textContent).toBe(want);
        expect(button.querySelector("[data-thinking]")).toBeNull();
        const meter = document.querySelector("[data-context-meter]");
        expect(!!meter).toBe(messages.length > 0);
        cleanup();
      }
    }
  });

  it("places the model's parts by the header's width only, so nothing moves while a reply streams (header-layout r2)", () => {
    useApp.setState({ runtime: READY });
    const answered: MessageDto = { ...message(2, "assistant", "ok"), promptTokens: 50, completionTokens: 10 };
    show(detail("local:/models/a.gguf", null, [message(1, "user", "hi"), answered]));
    act(() =>
      useApp.setState({
        generation: {
          chatId: 1,
          text: "",
          reasoning: "",
          tools: [],
          notes: [],
          step: 0,
          tokensPerSecond: 12.5,
          promptTokens: 60,
          completionTokens: 5,
          contextUsed: null,
          nCtx: 4_096,
        },
      }),
    );
    const header = document.querySelector("main header") as HTMLElement;
    const model = header.querySelector("[data-header-model]") as HTMLElement;
    const classes = (e: Element | null) => (e as HTMLElement).className.split(" ");
    // Below @2xl a column: the name's row, then the usage line's row with the meter, speed and
    // Thinking at its right. From @2xl a grid: the name's row (`auto`, the rest of the row) with
    // the meter, speed and Thinking (`min-content`) on the first row, the usage line under both.
    // No `fr` column and no part across both that widens one.
    for (const c of ["flex", "flex-col", "@2xl:grid", "@2xl:grid-cols-[auto_min-content]"]) {
      expect(classes(model)).toContain(c);
    }
    const line = model.querySelector("[data-model-line]") as HTMLElement;
    const below = model.querySelector("[data-model-below]") as HTMLElement;
    expect([...model.children]).toEqual([line, below]);
    const usage = below.firstElementChild as HTMLElement;
    const status = below.querySelector("[data-model-status]") as HTMLElement;
    expect([...below.children]).toEqual([usage, status]);
    // (The usage line keeps its row's height while its first reading is on its way.)
    expect(usage.querySelector("[data-usage]")).toBeTruthy();
    // The name and the model's state on the first row; under 22.25rem the state goes under the
    // name.
    for (const c of ["@2xl:col-start-1", "@2xl:row-start-1", "@max-[22.25rem]:flex-wrap"]) {
      expect(classes(line)).toContain(c);
    }
    // The usage line's row: a flex row below @2xl (the meter, speed and Thinking go under the
    // usage line only under @2xs), its parts the grid's own from @2xl.
    for (const c of ["flex", "@max-2xs:flex-wrap", "@2xl:contents"]) expect(classes(below)).toContain(c);
    // The usage line takes the row's room, and from @2xl spans both columns without widening one.
    for (const c of ["grow", "min-w-0", "@2xl:col-span-2", "@2xl:row-start-2", "@2xl:w-0", "@2xl:min-w-full"]) {
      expect(classes(usage)).toContain(c);
    }
    // The meter and speed stay in status; Thinking sits in data-header-controls (B2.1).
    for (const c of ["ml-auto", "shrink-0", "@2xl:col-start-2", "@2xl:row-start-1"]) expect(classes(status)).toContain(c);
    expect(status.querySelector("[data-context-meter]")).toBeTruthy();
    expect(status.contains(screen.getByRole("button", { name: "Thinking: Model's setting" }))).toBe(false);
    expect(
      (header.querySelector("[data-header-controls]") as HTMLElement).contains(
        screen.getByRole("button", { name: "Thinking: Model's setting" }),
      ),
    ).toBe(true);
    // The reply's speed, left out under 22.25rem (the reply shows it when it ends).
    const speed = status.querySelector("[data-speed]") as HTMLElement;
    expect(speed.textContent).toBe("12.5 tokens/s");
    expect(classes(speed)).toContain("hidden");
    expect(classes(speed)).toContain("@min-[22.25rem]:inline");
  });

  it("shows the meter's numbers by the header's width, every one of them in its tooltip", () => {
    render(<ContextMeter used={3_000} nCtx={4_096} />);
    const meter = document.querySelector("[data-context-meter]") as HTMLElement;
    expect(meter.getAttribute("data-tip")).toBe("How much it can remember: 3,000 of 4,096 tokens used (about 2,000 of 3,000 words)");
    const full = meter.querySelector("[data-meter='full']") as HTMLElement;
    const short = meter.querySelector("[data-meter='short']") as HTMLElement;
    expect(full.textContent).toBe("3.0k / 4.1k tokens (73%)");
    expect(short.textContent).toBe("73%");
    // All numbers in a wide header, the share in a middle one, the bar alone in the narrowest.
    expect(full.className).toBe("hidden @6xl:inline");
    expect(short.className).toBe("hidden @md:inline @6xl:hidden");
  });
});

describe("the chat's end while a reply runs", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  // [0.0.6 final pass] A note under the reply (the server's prompt size, a summary) can arrive
  // after the approval card is drawn. At the chat's end the chat follows it, so the card's
  // buttons stay in view instead of half under the message box, where the first click on
  // Deny or Allow scrolled the card and missed (found by the end-to-end run).
  it("follows a note that arrives while it is at the end", () => {
    const scrolled = vi.spyOn(Element.prototype, "scrollTo");
    const generation = {
      chatId: 1,
      text: "",
      reasoning: "",
      tools: [],
      notes: [] as string[],
      step: 1,
      tokensPerSecond: null,
      promptTokens: null,
      completionTokens: null,
      contextUsed: null,
      nCtx: null,
    };
    useApp.setState({
      activeChatId: 1,
      detail: detail("remote:1:m", null, [message(1, "user", "delete")]),
      generation,
      turnNotes: null,
      error: null,
      approvals: [],
    });
    render(<ChatView />);
    scrolled.mockClear();
    act(() => useApp.setState({ generation: { ...generation, notes: ["The server reported a prompt of 50 tokens."] } }));
    expect(screen.getByText("The server reported a prompt of 50 tokens.")).toBeTruthy();
    expect(scrolled).toHaveBeenCalled();
  });
});

// [0.3.0 P1 items 1 and 2] A chat's rows start at a guessed height (`content-visibility: auto`)
// and take their real ones once drawn, after the jump to the end: the chat follows them while it
// is at its end, and stops for a person who scrolls up. The welcome screen and an empty chat are
// not message lists: they open at their top. jsdom has no layout, so the scroller's sizes are
// set here and the column's ResizeObserver is called by hand.
describe("where a chat opens (0.3.0 P1)", () => {
  /** The scroller's sizes, as a browser would report them. */
  const g = { height: 0, client: 400, top: 0 };
  const isScroller = (el: Element) => el.hasAttribute("data-chat-scroller");
  const observers: { callback: ResizeObserverCallback; targets: Element[] }[] = [];

  beforeEach(() => {
    Object.assign(g, { height: 1000, client: 400, top: 0 });
    observers.length = 0;
    vi.stubGlobal(
      "ResizeObserver",
      class {
        targets: Element[] = [];
        constructor(callback: ResizeObserverCallback) {
          observers.push({ callback, targets: this.targets });
        }
        observe(target: Element) {
          this.targets.push(target);
        }
        unobserve() {}
        disconnect() {
          this.targets.length = 0;
        }
      },
    );
    vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) {
      return isScroller(this) ? g.height : 0;
    });
    vi.spyOn(Element.prototype, "clientHeight", "get").mockImplementation(function (this: Element) {
      return isScroller(this) ? g.client : 0;
    });
    vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(function (this: Element) {
      return isScroller(this) ? g.top : 0;
    });
    vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation(function (this: Element, top: number) {
      if (isScroller(this)) g.top = Math.max(0, Math.min(top, g.height - g.client));
    });
    vi.spyOn(Element.prototype, "scrollTo").mockImplementation(function (this: Element, options?: ScrollToOptions | number) {
      if (isScroller(this) && typeof options === "object") g.top = Math.max(0, Math.min(options.top ?? g.top, g.height - g.client));
    });
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    useApp.setState({ generation: null });
  });

  const scroller = () => document.querySelector<HTMLElement>("[data-chat-scroller]")!;
  /** The rows took their real heights: the browser calls the observers of what changed size. */
  const resized = () =>
    act(() => {
      for (const o of observers) {
        if (o.targets.some((t) => scroller().contains(t))) o.callback([], {} as ResizeObserver);
      }
    });
  /** A scroll, by a person or by the page, to `top`. */
  const scrollTo = (top: number) => {
    g.top = top;
    fireEvent.scroll(scroller());
  };
  const jump = () => screen.queryByRole("button", { name: "Jump to the latest message" });
  const chat = () => detail("remote:1:m", null, Array.from({ length: 12 }, (_, i) => message(i + 1, i % 2 ? "assistant" : "user", `m${i + 1}`)));
  const writing = {
    chatId: 1,
    text: "It is",
    reasoning: "",
    tools: [],
    notes: [] as string[],
    step: 1,
    tokensPerSecond: null,
    promptTokens: null,
    completionTokens: null,
    contextUsed: null,
    nCtx: null,
  };

  it("lands at a chat's end once its rows have their real heights", () => {
    show(chat());
    expect(g.top).toBe(600);
    // The rows drawn at the end are taller than their guess: the chat goes on to its new end.
    g.height = 1800;
    resized();
    expect(g.top).toBe(1400);
    // Rows above the view grow too, and the browser keeps what is on screen in place (scroll
    // anchoring): its move down, short of the new end, is not a person scrolling up.
    g.height = 2000;
    scrollTo(1500);
    expect(jump()).toBeNull();
    resized();
    expect(g.top).toBe(1600);
    // Rows that turn out shorter than their guess: still at the end.
    g.height = 1500;
    g.top = 1000;
    resized();
    scrollTo(g.top);
    expect(g.top).toBe(1100);
    expect(jump()).toBeNull();
  });

  it("stays at its end when the box under it grows (0.4.1 T5: the talk panel takes the box's place)", () => {
    show(chat());
    expect(g.top).toBe(600);
    // The scroller itself is shorter now: the browser calls the observers watching it.
    g.client = 330;
    act(() => {
      for (const o of observers) if (o.targets.includes(scroller())) o.callback([], {} as ResizeObserver);
    });
    expect(g.top).toBe(670);
  });

  it("stops following for a person who scrolls up while a reply is written, even a little", () => {
    useApp.setState({ activeChatId: 1, detail: chat(), generation: writing, turnNotes: null, error: null, approvals: [] });
    render(<ChatView />);
    expect(g.top).toBe(600);
    // A small move up, as a touchpad makes: the reader wants to read, not to be pulled back.
    scrollTo(570);
    expect(jump()).toBeTruthy();
    act(() => useApp.setState({ generation: { ...writing, text: "It is the missing semicolon" } }));
    g.height = 1200;
    resized();
    expect(g.top).toBe(570);
    // Back at the end, the chat follows again.
    scrollTo(800);
    expect(jump()).toBeNull();
    g.height = 1300;
    resized();
    expect(g.top).toBe(900);
  });

  it("opens the welcome screen at its top in a short window", () => {
    g.height = 810;
    g.client = 480;
    useApp.setState({ activeChatId: null, detail: null, generation: null, turnNotes: null, error: null, approvals: [] });
    render(<ChatView />);
    expect(g.top).toBe(0);
    resized();
    expect(g.top).toBe(0);
  });

  it("opens an empty chat at its top, with no jump button", () => {
    g.height = 760;
    g.client = 480;
    show(detail("remote:1:m", null, []));
    expect(g.top).toBe(0);
    resized();
    expect(g.top).toBe(0);
    scrollTo(200);
    scrollTo(100);
    expect(jump()).toBeNull();
  });

  it("goes back to the top for the welcome screen after a chat", () => {
    show(chat());
    expect(g.top).toBe(600);
    act(() => useApp.setState({ activeChatId: null, detail: null }));
    expect(g.top).toBe(0);
  });
});

// [0.3.0 C2] Above a reply, a small line says who wrote it: the app's mark and, when the stored
// reply names its model, that model as the chat's list names it. Never the chat's model of now:
// a chat can change models, and an older reply was written by the one it had then.
describe("who wrote a reply (0.3.0 C2)", () => {
  afterEach(() => {
    cleanup();
    useApp.setState({ modelOptions: [], generation: null });
  });

  const QWEN = "local:/models/Qwen3-8B-Q4_K_M.gguf";
  const GEMMA = "local:C:\\models\\gemma-4-12b-it-Q4_K_M.gguf";
  const OPUS = "remote:2:claude-opus-5-5";
  const LISTED: ModelOption[] = [
    { ref: QWEN, label: "Qwen3-8B-Q4_K_M.gguf", source: "local", contextLength: null },
    { ref: OPUS, label: "Claude Opus 5.5 · Anthropic", source: "provider", contextLength: 200_000 },
  ];

  function reply(id: number, text: string, modelRef: string | null, calls: string[] = []): MessageDto {
    const toolCalls: ToolCallDto[] = calls.map((name) => ({ id: `${name}-${id}`, name, arguments: {}, recovered: false }));
    return { ...message(id, "assistant", text), modelRef, toolCalls };
  }

  const lines = () => [...document.querySelectorAll<HTMLElement>("[data-reply-author]")];
  const rowOf = (id: number) => document.querySelector(`[data-message="${id}"]`)!.closest(".message-row") as HTMLElement;
  /** The app's mark in a line: the brand mark at 18 px, not read aloud. */
  const markOf = (line: HTMLElement) => line.querySelector<HTMLElement>(".brand-gradient[aria-hidden]");
  /** [WW2 R2-23] What a line says only to a screen reader: who wrote the reply. */
  const said = (line: HTMLElement) => line.querySelector<HTMLElement>(".sr-only")!;
  /** What a line shows: the model's name, if any. */
  const shown = (line: HTMLElement) => line.querySelector("bdi")?.textContent ?? "";

  it("shows a catalog model's name, with its file name as the tooltip (0.4.0)", () => {
    useApp.setState({ modelOptions: [{ ...LISTED[0]!, friendlyName: "Qwen3 8B" }, LISTED[1]!] });
    show(detail(QWEN, null, [message(1, "user", "hi"), reply(2, "hello", QWEN)]));
    expect(shown(lines()[0]!)).toBe("Qwen3 8B");
    expect(lines()[0]!.querySelector("bdi")!.title).toBe("Qwen3-8B-Q4_K_M.gguf");
  });

  it("names the model that wrote the reply, as the chat's list names it", () => {
    useApp.setState({ modelOptions: LISTED });
    show(detail(QWEN, null, [message(1, "user", "hi"), reply(2, "hello", QWEN), message(3, "user", "again"), reply(4, "yes", OPUS)]));
    // [WW2 R2-23] Read as the app and the model; the app's name is out of sight.
    expect(lines().map((l) => l.textContent)).toEqual([
      "harnessUI, Qwen3-8B-Q4_K_M.gguf",
      "harnessUI, Claude Opus 5.5 · Anthropic",
    ]);
    for (const line of lines()) expect(said(line).className.split(" ")).toContain("sr-only");
    // Each is the first thing in its reply's row, above the reply, with the mark.
    expect(rowOf(2).firstElementChild).toBe(lines()[0]);
    expect(rowOf(4).firstElementChild).toBe(lines()[1]);
    for (const line of lines()) {
      expect(markOf(line)?.style.width).toBe("18px");
      expect(markOf(line)?.style.height).toBe("18px");
    }
    // My own messages have none.
    expect(rowOf(1).querySelector("[data-reply-author]")).toBeNull();
  });

  it("names a model the list no longer holds by its file name, or by its id on an endpoint", () => {
    show(
      detail(QWEN, null, [
        message(1, "user", "a"),
        reply(2, "b", "local:/old models/Mistral-7B.Q5_K_M.gguf"),
        message(3, "user", "c"),
        reply(4, "d", GEMMA),
        message(5, "user", "e"),
        reply(6, "f", "remote:9:org/model:free"),
      ]),
    );
    expect(lines().map(shown)).toEqual(["Mistral-7B.Q5_K_M.gguf", "gemma-4-12b-it-Q4_K_M.gguf", "org/model:free"]);
  });

  it("shows only the mark when the reply does not say which model wrote it", () => {
    useApp.setState({ modelOptions: LISTED });
    show(detail(QWEN, null, [message(1, "user", "hi"), reply(2, "hello", null)]));
    expect(lines()).toHaveLength(1);
    expect(markOf(lines()[0]!)).toBeTruthy();
    // [WW2 R2-23] Only the app's name, out of sight, for a screen reader.
    expect(lines()[0]!.textContent).toBe(CHAT_WORDS.app);
    // Not the chat's model of now, as if it had written this reply.
    expect(document.body.textContent).not.toContain("Qwen3");
  });

  // [0.3.0 P1 item 5] A reference of a shape the app does not know (or a broken one) is never
  // shown raw: only the mark, as for a reply that names no model.
  it("shows only the mark for a reference it cannot read", () => {
    const odd = ["provider:2:claude-opus-5-5", "local:", "local:/models/", "remote:2:", "remote:x:model", "gpt-4o"];
    show(detail(QWEN, null, odd.flatMap((ref, i) => [message(2 * i + 1, "user", `q${i}`), reply(2 * i + 2, `a${i}`, ref)])));
    expect(lines()).toHaveLength(odd.length);
    for (const line of lines()) {
      expect(markOf(line)).toBeTruthy();
      expect(line.textContent).toBe(CHAT_WORDS.app);
    }
    for (const ref of odd) expect(document.body.textContent).not.toContain(ref);
  });

  it("keeps an older reply's own model after the chat changed to another", () => {
    useApp.setState({ modelOptions: LISTED });
    show(detail(OPUS, null, [message(1, "user", "hi"), reply(2, "hello", QWEN)]));
    expect(lines().map(shown)).toEqual(["Qwen3-8B-Q4_K_M.gguf"]);
    expect(document.body.textContent).not.toContain("Claude Opus");
  });

  it("says it once for a reply of several steps, above the first", () => {
    show(
      detail(QWEN, null, [
        message(1, "user", "read it"),
        reply(2, "I'll read it first.", QWEN, ["read_file"]),
        reply(3, "", QWEN, ["run_command"]),
        reply(4, "Done.", QWEN),
        message(5, "user", "thanks"),
        reply(6, "Any time.", QWEN),
      ]),
    );
    expect(lines()).toHaveLength(2);
    expect(rowOf(2).firstElementChild).toBe(lines()[0]);
    expect(rowOf(4).querySelector("[data-reply-author]")).toBeNull();
    expect(rowOf(6).firstElementChild).toBe(lines()[1]);
  });

  it("goes above a reply that starts with a tool call and no words", () => {
    show(detail(QWEN, null, [message(1, "user", "read it"), reply(2, "", QWEN, ["read_file"]), reply(3, "Done.", QWEN)]));
    expect(lines()).toHaveLength(1);
    const row = lines()[0]!.closest(".message-row") as HTMLElement;
    expect(row.firstElementChild).toBe(lines()[0]);
    expect(row.textContent).toContain("Read a file");
    expect(row.querySelector("[data-message]")).toBeNull();
  });

  it("is said for a long chat whose shown part starts in the middle of a reply", () => {
    // Only the latest 80 messages are drawn at first: here the first two are left out.
    const steps = Array.from({ length: 81 }, (_, i) => reply(i + 2, `step ${i + 2}`, QWEN));
    show(detail(QWEN, null, [message(1, "user", "go"), ...steps]));
    expect(document.querySelector('[data-message="2"]')).toBeNull();
    expect(lines()).toHaveLength(1);
    expect(rowOf(3).firstElementChild).toBe(lines()[0]);
  });

  const writing = {
    chatId: 1,
    text: "It is the missing",
    reasoning: "",
    tools: [],
    notes: [] as string[],
    step: 1,
    tokensPerSecond: null,
    promptTokens: null,
    completionTokens: null,
    contextUsed: null,
    nCtx: null,
  };

  it("the reply being written has the mark and no name: it is known when the reply is stored", () => {
    useApp.setState({ modelOptions: LISTED });
    useApp.setState({
      activeChatId: 1,
      detail: detail(QWEN, null, [message(1, "user", "what is wrong?")]),
      generation: writing,
      turnNotes: null,
      error: null,
      approvals: [],
    });
    render(<ChatView />);
    expect(lines()).toHaveLength(1);
    expect(markOf(lines()[0]!)).toBeTruthy();
    // [WW2 R2-23] The reply being written is said to be the app's too.
    expect(lines()[0]!.textContent).toBe(CHAT_WORDS.app);
    // Above the words being written.
    expect(lines()[0]!.parentElement!.textContent).toContain("It is the missing");
    expect(lines()[0]!.parentElement!.firstElementChild).toBe(lines()[0]);
  });

  it("a later step being written goes on under the reply's line, without a second one", () => {
    useApp.setState({
      activeChatId: 1,
      detail: detail(QWEN, null, [message(1, "user", "read it"), reply(2, "I'll read it first.", QWEN, ["read_file"])]),
      generation: writing,
      turnNotes: null,
      error: null,
      approvals: [],
    });
    render(<ChatView />);
    expect(lines()).toHaveLength(1);
    expect(rowOf(2).firstElementChild).toBe(lines()[0]);
    expect(screen.getByText("It is the missing")).toBeTruthy();
  });
});

// Task WW5 (Q-1): once the chat list was folded (Ctrl/⌘ B, or by the Panel in a narrow window)
// nothing on screen brought it back, so a person who uses only the mouse lost their chats.
describe("Show chats, while the chat list is folded (Task WW5, Q-1)", () => {
  afterEach(() => {
    cleanup();
    platform.mac = false;
  });
  const NAME = "Show chats (Ctrl+B)";
  const view = (folded: boolean, onShow: () => void) => (
    <UiProviders>
      <ChatView chatListFolded={folded} onShowChatList={onShow} />
    </UiProviders>
  );

  it("is the first control of the top bar, a quiet icon button with the shortcut in its name and tooltip, and shows the list", async () => {
    useApp.setState({ activeChatId: 1, detail: detail("remote:1:m", null, [message(1, "user", "hi")]), generation: null, turnNotes: null, error: null, approvals: [] });
    const onShow = vi.fn();
    const { rerender } = render(view(true, onShow));
    const header = document.querySelector("main header") as HTMLElement;
    const button = screen.getByRole("button", { name: NAME });
    // At the start of the bar, before the model's group, level with the model's name.
    expect(header.firstElementChild).toBe(button);
    expect(header.querySelector("button")).toBe(button);
    expect(button.className.split(" ")).toContain("self-start");
    // The header's quiet look and the app's one focus ring; the keyboard reaches it.
    for (const c of HEADER_CONTROL.split(" ")) expect(button.className.split(" ")).toContain(c);
    expect(button.className).toContain("focus-visible:ring-2");
    expect(button.tabIndex).toBe(0);
    // Its tooltip says what it does and its shortcut, as its name does.
    act(() => button.focus());
    expect((await screen.findByRole("tooltip")).textContent).toBe(NAME);
    fireEvent.click(button);
    expect(onShow).toHaveBeenCalledTimes(1);
    // Gone while the list shows.
    rerender(view(false, onShow));
    expect(screen.queryByRole("button", { name: NAME })).toBeNull();
    expect([...header.children].map((c) => c.hasAttribute("data-header-model") || c.hasAttribute("data-header-controls"))).toEqual([true, true]);
  });

  it("is there too before any chat is opened", () => {
    useApp.setState({ activeChatId: null, detail: null, generation: null, turnNotes: null, error: null, approvals: [] });
    render(view(true, () => undefined));
    expect(screen.getByRole("button", { name: NAME })).toBeTruthy();
  });

  // [0.5.0 B20.3] Its name and tooltip carry the key as the computer writes it: ⌘B on a Mac.
  it("says ⌘B on a Mac, in its name and in its tooltip", async () => {
    platform.mac = true;
    useApp.setState({ activeChatId: null, detail: null, generation: null, turnNotes: null, error: null, approvals: [] });
    render(view(true, () => undefined));
    const button = screen.getByRole("button", { name: "Show chats (⌘B)" });
    expect(screen.queryByRole("button", { name: NAME })).toBeNull();
    act(() => button.focus());
    expect((await screen.findByRole("tooltip")).textContent).toBe("Show chats (⌘B)");
  });

  // Task WW6 (R-2): at 720 px with the list folded, Show chats (28 px and its gap) pushed the
  // chat's buttons onto a second row by 12 px: the row held Show chats, the model's chip at its
  // narrowest (9.75rem), a "Not loaded · Load" state and the five buttons. jsdom has no layout:
  // the spacing that makes room is checked here, the real widths in the preview harness and the
  // e2e scenario header-layout.
  it("leaves room for the chat's buttons on its row at 720 px: no gap kept for a status that is not there, and narrower gaps in a header under 48rem", () => {
    useApp.setState({ activeChatId: 1, detail: detail("remote:1:m", null, [message(1, "user", "hi")]), generation: null, turnNotes: null, error: null, approvals: [] });
    render(view(true, () => undefined));
    const header = document.querySelector("main header") as HTMLElement;
    const classes = (e: Element) => e.className.split(" ");
    // The header's parts (Show chats, the model's group, the buttons) 4 px apart.
    expect(classes(header)).toContain("gap-x-1");
    expect(classes(header)).not.toContain("gap-x-1.5");
    // The model's group keeps a column for the meter, the speed and Thinking from @2xl, and its
    // gap only while they are there (6 px wasted on an empty column).
    const model = header.querySelector("[data-header-model]") as HTMLElement;
    expect(document.querySelector("[data-model-status]")).toBeNull();
    expect(classes(model)).toContain("@2xl:has-[[data-model-status]]:gap-x-1.5");
    expect(classes(model)).not.toContain("@2xl:gap-x-1.5");
    // The chat's five buttons 4 px apart in a header under 48rem, 6 px from there.
    const controls = header.querySelector("[data-header-controls]") as HTMLElement;
    expect(classes(controls)).toContain("gap-1");
    expect(classes(controls)).toContain("@3xl:gap-1.5");
    expect(classes(controls)).not.toContain("@md:gap-1.5");
  });
});

// [0.5.0 A5] ChatView stays mounted when another chat is opened, so a message list that was a live
// region made a screen reader read up to 80 messages aloud on every switch, and parts of a reply
// twice while it was written. Now only two hidden status lines are live: the approval one (WW2
// R2-18) and one that says, once, how this chat's own reply ended. Opening another chat says
// nothing. Each message's author is a level-2 heading, so the heading keys of a screen reader move
// from message to message.
describe("what a screen reader hears of the chat (0.5.0 A5)", () => {
  beforeEach(() => {
    realMessages.on = true;
  });
  afterEach(() => {
    cleanup();
    realMessages.on = false;
    useApp.setState({ generation: null, runningTurn: null, carrying: null, stoppedTurns: {}, error: null, chats: [], modelOptions: [] });
  });

  /** The reply of chat `chatId` being written. */
  const writing = (chatId: number) => ({
    chatId,
    text: "It is",
    reasoning: "",
    tools: [],
    notes: [] as string[],
    step: 1,
    tokensPerSecond: null,
    promptTokens: null,
    completionTokens: null,
    contextUsed: null,
    nCtx: null,
  });
  /** Chat `chatId` with these messages. */
  function chatOf(chatId: number, messages: MessageDto[]): ChatDetail {
    const d = detail("remote:1:m", null, messages);
    return { ...d, chat: { ...d.chat, id: chatId, title: `Chat ${chatId}` } };
  }
  const talk = [message(1, "user", "hi"), message(2, "assistant", "hello")];
  /** Shows chat 1, with a reply being written when `busy`. */
  function open(messages: MessageDto[] = talk, busy = false) {
    useApp.setState({
      activeChatId: 1,
      detail: chatOf(1, messages),
      generation: busy ? writing(1) : null,
      turnNotes: null,
      error: null,
      approvals: [],
    });
    return render(<ChatView />);
  }
  const status = () => document.querySelector<HTMLElement>("[data-chat-status]")!;
  const ends = () => act(() => useApp.setState({ generation: null }));
  const starts = (chatId = 1) => act(() => useApp.setState({ generation: writing(chatId) }));

  const cutOff: ErrorInfo = {
    code: "cut_off",
    message: "The reply was cut off: the model engine stopped.",
    nextStep: "Choose Continue to pick up where it stopped, or regenerate to start again.",
    details: "",
  };
  const refused: ErrorInfo = {
    code: "unauthorized",
    message: "The key was refused.",
    nextStep: "Check the API key in Settings → Endpoints, then regenerate.",
    details: "",
  };
  const summaryFailed: ErrorInfo = {
    code: "summary_failed",
    message: "Could not summarise this chat.",
    nextStep: "Start a new chat instead.",
    details: "",
  };

  it("keeps the message list out of the live regions", () => {
    // A chat with a reply being written, and a message of it still empty ("…"): the two places that
    // were live regions of their own, beside the list itself.
    open(
      [
        message(1, "user", "hi"),
        message(2, "assistant", "hello"),
        message(3, "user", "and now"),
        { ...message(4, "assistant", ""), status: "streaming" },
      ],
      true,
    );
    expect(screen.getByText("…")).toBeTruthy();
    expect(document.querySelector("[data-chat-scroller] .enter-fade")).toBeTruthy();
    const live = [...document.querySelectorAll("[aria-live]")].filter((el) => el.getAttribute("aria-live") !== "off");
    expect(live).toHaveLength(2);
    for (const el of live) expect(el.matches("[data-chat-status], [data-approval-status]"), el.className).toBe(true);
    // The scroller says neither that it is live nor that it is busy: busy hides what is in it from
    // the heading keys of some screen readers while a reply is written.
    const scroller = document.querySelector("[data-chat-scroller]")!;
    expect(scroller.hasAttribute("aria-live")).toBe(false);
    expect(scroller.hasAttribute("aria-busy")).toBe(false);
    expect(document.querySelector("[aria-busy]")).toBeNull();
    // The two lines are polite and atomic, out of sight, outside the list, and there before
    // anything is said (so that what they say next is heard).
    for (const line of [status(), document.querySelector<HTMLElement>("[data-approval-status]")!]) {
      expect(line.getAttribute("aria-live")).toBe("polite");
      expect(line.getAttribute("aria-atomic")).toBe("true");
      expect(line.className.split(" ")).toContain("sr-only");
      expect(line.closest("[data-chat-scroller]")).toBeNull();
      expect(line.textContent).toBe("");
    }
    // The new one sits beside the approval line, which is as it was. Neither takes the `status` role:
    // the chat's notices (a turn that stopped, a message kept) are the ones found by it.
    expect(status().previousElementSibling).toBe(document.querySelector("[data-approval-status]"));
    expect(status().hasAttribute("role")).toBe(false);
  });

  it("says nothing when you switch to another chat", () => {
    // A listed chat 1, so the line that names the reply running elsewhere needs no lookup.
    useApp.setState({ chats: [{ id: 1, title: "Chat 1", updatedAt: 0, snippet: null }] });
    open();
    starts();
    ends();
    // Its reply ended here and said so; chat 2 opens: the line is cleared, and says nothing.
    expect(status().textContent).toBe("Reply finished.");
    act(() => useApp.setState({ activeChatId: 2, detail: chatOf(2, talk) }));
    expect(status().textContent).toBe("");
    // Back in chat 1 (its reply ended before): still nothing.
    act(() => useApp.setState({ activeChatId: 1, detail: chatOf(1, talk) }));
    expect(status().textContent).toBe("");
    // A reply is being written in chat 1 when chat 2 opens: it goes on there, and when it ends
    // chat 2 hears nothing of it.
    starts();
    act(() => useApp.setState({ activeChatId: 2, detail: chatOf(2, talk) }));
    expect(status().textContent).toBe("");
    ends();
    expect(status().textContent).toBe("");
    // The same when the chat opened is the welcome screen, or a chat that is not there any more.
    open();
    cleanup();
    open();
    starts();
    act(() => useApp.setState({ activeChatId: null, detail: null }));
    ends();
    expect(status().textContent).toBe("");
  });

  it("says Reply finished once when this chat's reply ends", () => {
    open();
    expect(status().textContent).toBe("");
    // Every change of the line, as a screen reader would see it.
    const seen = new MutationObserver(() => undefined);
    seen.observe(status(), { childList: true, characterData: true, subtree: true });
    const changes = () => seen.takeRecords().length;
    starts();
    // Nothing is said while the reply is written, not even by a new message of it being stored.
    expect(status().textContent).toBe("");
    act(() => useApp.setState({ detail: chatOf(1, [...talk, message(3, "user", "more"), message(4, "assistant", "yes")]) }));
    expect(status().textContent).toBe("");
    expect(changes()).toBe(0);
    ends();
    expect(status().textContent).toBe("Reply finished.");
    expect(status().textContent).toBe(CHAT_WORDS.statusFinished);
    // Once: one change, and nothing else the chat does says it again.
    expect(changes()).toBe(1);
    act(() => useApp.setState({ turnNotes: { chatId: 1, notes: ["The server reported a prompt of 50 tokens."] } }));
    act(() => useApp.setState({ detail: chatOf(1, [...talk, message(3, "user", "more"), message(4, "assistant", "yes")]) }));
    expect(status().textContent).toBe("Reply finished.");
    expect(changes()).toBe(0);
    // A new reply starts: the line is empty again, so the next end is heard as a change.
    starts();
    expect(status().textContent).toBe("");
    expect(changes()).toBe(1);
    ends();
    expect(status().textContent).toBe("Reply finished.");
    expect(changes()).toBe(1);
    seen.disconnect();
  });

  it("says nothing when a reply this window did not start ends", () => {
    // The app went on writing a reply while the window reloaded: the window hears no event of it, and
    // reads the chat again only after the app says the turn is over. The chat in hand is then the one
    // from before the reply's end was stored, whose newest reply is an older one, so the words would
    // be that older reply's ("finished" for a reply that stopped or failed is untrue). The chat says
    // "The reply is still being written" until it is read again, and shows the end then.
    const [old, asked] = [message(2, "assistant", "hello"), message(3, "user", "go")];
    for (const [name, end] of [
      ["stopped", { ...message(4, "assistant", "It is the"), status: "stopped" } as MessageDto],
      ["failed", message(4, "assistant", "", refused)],
    ] as const) {
      open([message(1, "user", "hi"), old, asked]);
      act(() => useApp.setState({ runningTurn: 1 }));
      expect(status().textContent, `${name}: while it is written`).toBe("");
      act(() => useApp.setState({ runningTurn: null }));
      expect(status().textContent, `${name}: the turn is over, the chat is not read again yet`).toBe("");
      // Read again: the end of the reply is in the chat now. Still nothing said.
      act(() => useApp.setState({ detail: chatOf(1, [message(1, "user", "hi"), old, asked, end]) }));
      expect(status().textContent, `${name}: read again`).toBe("");
      cleanup();
    }
  });

  it("says nothing when 'Summarise and continue in a new chat' ends or fails", () => {
    // The button holds the app's one turn for the chat while the summary is written, so the chat is
    // "running" with no reply of its own being written. The newest reply is the one that was too long
    // (that is where the button is), or an older one: neither is a reply that has just ended.
    const tooLongReply = [message(1, "user", "a"), message(2, "assistant", "", tooLong)];
    for (const [name, messages] of [
      ["the newest reply failed", tooLongReply],
      ["the newest reply finished", talk],
    ] as const) {
      // It worked: the app gives the turn back, then the new chat opens.
      open(messages);
      act(() => useApp.setState({ carrying: 1, runningTurn: 1 }));
      expect(status().textContent, `${name}: while it is written`).toBe("");
      act(() => useApp.setState({ runningTurn: null }));
      expect(status().textContent, `${name}: the turn is given back`).toBe("");
      act(() => useApp.setState({ carrying: null, activeChatId: 2, detail: chatOf(2, [message(1, "user", "Summary of chat 1")]) }));
      expect(status().textContent, `${name}: the new chat opens`).toBe("");
      cleanup();
      // It failed: the old chat stays, with the alert that says why.
      open(messages);
      act(() => useApp.setState({ carrying: 1, runningTurn: 1 }));
      act(() => useApp.setState({ runningTurn: null }));
      act(() => useApp.setState({ carrying: null, error: summaryFailed }));
      expect(status().textContent, `${name}: it failed`).toBe("");
      expect(screen.getAllByRole("alert").map((a) => a.textContent).join(" ")).toContain(summaryFailed.message);
      cleanup();
      useApp.setState({ error: null });
    }
  });

  it("says nothing beside the notice of a turn that stopped for a reason of its own", () => {
    // A turn that ends at the step limit, on too many invalid tool calls or on a repeated one leaves
    // its last reply complete and a notice under the chat that says why it stopped (the notice is a
    // status, the other two an alert). "Reply finished." beside it would say the opposite of the
    // notice, as it would beside an error line.
    const stops: [string, string][] = [
      ["stepCap", "The model reached the step limit for one turn."],
      ["mistakes", "The model made too many invalid tool calls in a row."],
      ["loop", "The model kept repeating the same tool call."],
    ];
    for (const [code, said] of stops) {
      open(talk, true);
      act(() => useApp.setState({ stoppedTurns: { 1: { code, message: said, nextStep: "Ask the model to continue.", details: "" } } }));
      act(() => useApp.setState({ generation: null }));
      expect(status().textContent, code).toBe("");
      expect(screen.getByText(said), `${code}: the notice is there`).toBeTruthy();
      cleanup();
      useApp.setState({ stoppedTurns: {} });
    }
    // The next reply that ends without one says how it ended, as before.
    open(talk, true);
    ends();
    expect(status().textContent).toBe("Reply finished.");
  });

  it("says Reply stopped / Reply cut off / the error", () => {
    const cases: [string, MessageDto, string][] = [
      ["stopped", { ...message(2, "assistant", "It is the"), status: "stopped" }, "Reply stopped."],
      ["cut off", message(2, "assistant", "It is the missing comma, and", cutOff), "Reply cut off."],
      ["another error", message(2, "assistant", "", refused), "Error: The key was refused."],
    ];
    for (const [name, newest, said] of cases) {
      open([message(1, "user", "go"), newest], true);
      expect(status().textContent, `${name}: while it is written`).toBe("");
      ends();
      expect(status().textContent, name).toBe(said);
      cleanup();
    }
    expect(CHAT_WORDS.statusStopped).toBe("Reply stopped.");
    expect(CHAT_WORDS.statusCutOff).toBe("Reply cut off.");
    expect(CHAT_WORDS.statusError("The key was refused.")).toBe("Error: The key was refused.");
  });

  it("goes by the newest reply, and says nothing while that one is still being written", () => {
    // The newest reply decides, not an older one that failed.
    open([message(1, "user", "a"), message(2, "assistant", "", refused), message(3, "user", "b"), message(4, "assistant", "fine")], true);
    ends();
    expect(status().textContent).toBe("Reply finished.");
    cleanup();
    // A reply the chat still holds as being written (its end is not stored yet) is not said.
    open([message(1, "user", "a"), { ...message(2, "assistant", "It is"), status: "streaming" }], true);
    ends();
    expect(status().textContent).toBe("");
  });

  it("does not say Reply finished when the app refused the reply: its error line says why", () => {
    // A message the app refuses (or a reply that breaks off before its end is stored): the reply is
    // cleared and the error line shown in one change. Nothing was written, so "finished" would be
    // untrue beside the alert.
    open(talk, true);
    act(() => useApp.setState({ generation: null, error: refused }));
    expect(status().textContent).toBe("");
    // The same words are still said for a reply that ends beside an error line shown earlier (a Stop
    // the app could not do leaves its error up while the reply goes on to its end).
    starts();
    act(() => useApp.setState({ error: cutOff }));
    ends();
    expect(status().textContent).toBe("Reply finished.");
  });

  it("makes each author a heading", () => {
    useApp.setState({
      modelOptions: [{ ref: "local:/models/Qwen3-8B-Q4_K_M.gguf", label: "Qwen3-8B-Q4_K_M.gguf", source: "local", contextLength: null }],
    });
    // Mine, a reply of the model with a name, and the reply being written.
    const answer: MessageDto = { ...message(2, "assistant", "hello"), modelRef: "local:/models/Qwen3-8B-Q4_K_M.gguf" };
    open([message(1, "user", "hi"), answer, message(3, "user", "again")], true);
    const headings = screen.getAllByRole("heading", { level: 2 });
    expect(headings.map((h) => h.textContent)).toEqual([
      CHAT_WORDS.you,
      `${CHAT_WORDS.app}, Qwen3-8B-Q4_K_M.gguf`,
      CHAT_WORDS.you,
      CHAT_WORDS.app,
    ]);
    expect(screen.getAllByRole("heading", { level: 2, name: "You" })).toHaveLength(2);
    expect(screen.getByRole("heading", { level: 2, name: /^harnessUI,\s*Qwen3-8B-Q4_K_M\.gguf$/ })).toBeTruthy();
    // The line above the reply being written is one too: the app's name, no model yet.
    expect(screen.getByRole("heading", { level: 2, name: "harnessUI" }).closest("[data-chat-scroller] .enter-fade")).toBeTruthy();
    // Out of sight: nothing about a heading draws, for the person who sees the chat.
    for (const h of headings.filter((h) => h.textContent === CHAT_WORDS.you)) expect(h.className.split(" ")).toContain("sr-only");
    // No other heading takes level 1 or 3 in the chat's own parts.
    expect(screen.queryAllByRole("heading", { level: 1 })).toHaveLength(0);
    expect(screen.queryAllByRole("heading", { level: 3 })).toHaveLength(0);
  });
});

// [0.5.0 A7] A model server that turns the tools of connected servers down is asked once, not on
// every reply. The app remembers the model until it quits and says so above the message box (with
// the other notices, not in the header, which B1 reworks), with *Try tools again*, which forgets it.
describe("the line about tools a model's server turned down (0.5.0 A7)", () => {
  const REF = "remote:3:llama3.2";
  const talk = () => [message(1, "user", "hi"), message(2, "assistant", "hello")];
  const row = () => document.querySelector<HTMLElement>("[data-tools-refused]");
  afterEach(() => {
    cleanup();
    forgetRefusal.mockReset();
    useApp.setState({ toolsRefused: [], error: null });
  });

  it("says when tools from connected servers are off for this model", () => {
    forgetRefusal.mockResolvedValue(undefined);
    useApp.setState({ toolsRefused: [REF] });
    show(detail(REF, null, talk()));
    const line = row()!;
    expect(line).toBeTruthy();
    expect(line.textContent).toContain(TOOLS_REFUSED.line);
    // With the chat's other notices above the message box, never in the header.
    expect(line.closest("header")).toBeNull();
    const scroller = document.querySelector("[data-chat-scroller]")!;
    expect(scroller.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The button is the way out: it forgets this model's refusal, and nothing else.
    fireEvent.click(within(line).getByRole("button", { name: "Try tools again" }));
    expect(forgetRefusal).toHaveBeenCalledTimes(1);
    expect(forgetRefusal).toHaveBeenCalledWith(REF);
  });

  it("shows no tools line for another model", () => {
    useApp.setState({ toolsRefused: [REF] });
    // The model that is remembered shows it (the control: the line can show at all)...
    show(detail(REF, null, talk()));
    expect(row()).toBeTruthy();
    cleanup();
    // ...and no other does: another model on the same endpoint, the same model on another
    // endpoint, an endpoint whose number only starts the same way, a model on this computer.
    for (const ref of ["remote:3:qwen3", "remote:4:llama3.2", "remote:33:llama3.2", "local:/models/llama3.2.gguf"]) {
      show(detail(ref, null, talk()));
      expect(row(), ref).toBeNull();
      cleanup();
    }
    // A chat with no model yet.
    const none = detail(REF, null, talk());
    show({ ...none, chat: { ...none.chat, modelRef: null } });
    expect(row()).toBeNull();
    expect(forgetRefusal).not.toHaveBeenCalled();
  });

  it("comes and goes as the app says which models are remembered", () => {
    show(detail(REF, null, talk()));
    expect(row()).toBeNull();
    // A reply found the server turning the tools down: the app says the model is remembered.
    act(() => useApp.getState().setToolsRefused([REF]));
    expect(row()).toBeTruthy();
    // Try tools again (or saving the endpoint's settings) forgets it: the app says so, the line goes.
    act(() => useApp.getState().setToolsRefused([]));
    expect(row()).toBeNull();
  });

  it("goes as soon as the app has forgotten the model, and says why when it could not", async () => {
    forgetRefusal.mockResolvedValueOnce(undefined);
    useApp.setState({ toolsRefused: [REF, "remote:4:qwen3"] });
    show(detail(REF, null, talk()));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Try tools again" }));
    });
    // Whether or not the app's own message about it has come yet, only this model's refusal went.
    expect(useApp.getState().toolsRefused).toEqual(["remote:4:qwen3"]);
    expect(row()).toBeNull();
    cleanup();
    // The app could not forget it: the line stays, and the chat shows the error.
    const failed = { code: "unexpected", message: "Could not do that.", nextStep: "Try again.", details: "" };
    forgetRefusal.mockRejectedValueOnce(failed);
    useApp.setState({ toolsRefused: [REF] });
    show(detail(REF, null, talk()));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Try tools again" }));
    });
    expect(useApp.getState().toolsRefused).toEqual([REF]);
    expect(row()).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toContain("Could not do that.");
  });

  // [0.5.0 A7.2, review] The button goes away with the line, so the keyboard must not fall to the
  // page: the message box takes it, as it does for Continue and Regenerate. Not before the app has
  // forgotten the model, and not at all when it could not (the line and its button stay, and so
  // does the keyboard).
  it("hands the keyboard to the message box once the app has forgotten the model, and not when it could not", async () => {
    const focus = vi.fn();
    window.addEventListener("app:focus-input", focus);
    try {
      let forgotten: () => void = () => undefined;
      forgetRefusal.mockReturnValueOnce(new Promise<void>((resolve) => (forgotten = resolve)));
      useApp.setState({ toolsRefused: [REF] });
      show(detail(REF, null, talk()));
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Try tools again" }));
      });
      // The app has not answered: the line is still there, and the keyboard has not moved.
      expect(row()).toBeTruthy();
      expect(focus).not.toHaveBeenCalled();
      await act(async () => forgotten());
      expect(row()).toBeNull();
      expect(focus).toHaveBeenCalledTimes(1);
      cleanup();

      // The app could not forget it: nothing is handed over.
      focus.mockClear();
      const failed = { code: "unexpected", message: "Could not do that.", nextStep: "Try again.", details: "" };
      forgetRefusal.mockRejectedValueOnce(failed);
      useApp.setState({ toolsRefused: [REF] });
      show(detail(REF, null, talk()));
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Try tools again" }));
      });
      expect(row()).toBeTruthy();
      expect(focus).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("app:focus-input", focus);
    }
  });

  // [0.5.0 A7.2, review] The line stays until Try tools again, so in a window made short by a zoom
  // (480 px high at 150% is 320, with next to 70 px for the messages) it must not stand as two lines
  // and a button above the message box: that left the messages no room and pushed the box under the
  // window's edge. Under 28rem high (no window at 100% is) the sentence and the button share one
  // row; the sentence is cut with an ellipsis where it is too long for what the button leaves (its
  // tooltip and its words for a screen reader keep the whole sentence), and the button, which is
  // never cut, is 8 px less tall. Where the row has room for it all, as in every window at 100%,
  // nothing changes. (jsdom draws no media query: the classes are what is asserted here, and the
  // 150% pictures of the preview page, `e1-zoom150-toolsrefused-*`, what they draw.)
  it("in a short window puts the sentence and Try tools again on one row, the sentence cut with an ellipsis", () => {
    useApp.setState({ toolsRefused: [REF] });
    show(detail(REF, null, talk()));
    const short = "[@media(max-height:28rem)]";
    expect(row()!.className.split(/\s+/)).toContain(`${short}:flex-nowrap`);
    const sentence = screen.getByText(TOOLS_REFUSED.line);
    const classes = sentence.className.split(/\s+/);
    // It shrinks below its words (a flex item does not by itself) and draws the ellipsis.
    expect(classes).toContain(`${short}:min-w-0`);
    expect(classes).toContain(`${short}:truncate`);
    // The whole sentence is still there for the pointer and for a screen reader.
    expect(sentence.getAttribute("title")).toBe(TOOLS_REFUSED.line);
    expect(sentence.textContent).toBe(TOOLS_REFUSED.line);
    // The button keeps its words whole, and takes a little less height.
    const button = screen.getByRole("button", { name: "Try tools again" }).className.split(/\s+/);
    expect(button).toContain(`${short}:shrink-0`);
    expect(button).toContain(`${short}:py-0.5`);
    // Nothing is stretched or hidden: the sentence is not left out of the picture, as the gate's is.
    expect(classes).not.toContain(`${short}:sr-only`);
  });

  it("B3: the chat column never shows two main buttons at once", () => {
    const mainButtons = () =>
      [...document.querySelectorAll("main .btn-primary")].filter(
        (b) => b.getAttribute("aria-label") !== "Send" && !(b.getAttribute("type") === "submit" && b.closest("form")),
      );
    const stepCap = {
      code: "stepCap",
      message: "The model reached the step limit for one turn.",
      nextStep: "Choose Continue.",
      details: "",
    };
    const A = "/models/a.gguf";
    const B = "/models/b.gguf";
    const readyA = { state: "ready", modelPath: A, modelName: "a.gguf" } as RuntimeStatus;

    // Card + too-long newest reply + stopped turn -> only "Load it" is primary.
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:${B}`,
          systemPrompt: null,
          leafMessageId: 2,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [message(1, "user", "hi"), message(2, "assistant", "", tooLong)],
        summary: null,
      },
      runtime: readyA,
      stoppedTurns: { 1: stepCap },
      generation: null,
      runningTurn: null,
      error: null,
      approvals: [],
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    expect(mainButtons().map((b) => b.textContent?.trim())).toEqual(["Load it"]);
    cleanup();

    // Chat moved to A (no card), still too-long + stopped turn -> only "Summarise and continue in a new chat" is primary.
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:${A}`,
          systemPrompt: null,
          leafMessageId: 2,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [message(1, "user", "hi"), message(2, "assistant", "", tooLong)],
        summary: null,
      },
      runtime: readyA,
      stoppedTurns: { 1: stepCap },
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    expect(mainButtons().map((b) => b.textContent?.trim())).toEqual(["Summarise and continue in a new chat"]);
    cleanup();

    // No error, only stopped turn -> only "Continue" is primary.
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:${A}`,
          systemPrompt: null,
          leafMessageId: 2,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [message(1, "user", "hi"), message(2, "assistant", "done")],
        summary: null,
      },
      runtime: readyA,
      stoppedTurns: { 1: stepCap },
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    expect(mainButtons().map((b) => b.textContent?.trim())).toEqual(["Continue"]);
    useApp.setState({ stoppedTurns: {} });
  });

  it("B12: sets the chat column to 45rem and marks it with data-chat-column", () => {
    const modelPath = "/models/a.gguf";
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:${modelPath}`,
          systemPrompt: null,
          leafMessageId: 2,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [message(1, "user", "hi"), message(2, "assistant", "hello")],
        summary: null,
      },
      runtime: null,
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    const col = document.querySelector<HTMLElement>("[data-chat-column]");
    expect(col).toBeTruthy();
    expect(col!.className.split(/\s+/)).toContain("max-w-[45rem]");
  });

  it("B21.1: Show chats warns that the Panel closes to make room when showingClosesPanel is true", () => {
    const { rerender } = render(
      <UiProviders>
        <ChatView chatListFolded showingClosesPanel={false} />
      </UiProviders>,
    );
    const btn = screen.getByRole("button", { name: /Show chats/ });
    expect(btn.getAttribute("aria-description")).toBeNull();
    fireEvent.focus(btn);
    expect(screen.getAllByRole("tooltip")[0]!.textContent).toBe("Show chats (Ctrl+B)");
    fireEvent.blur(btn);

    rerender(
      <UiProviders>
        <ChatView chatListFolded showingClosesPanel />
      </UiProviders>,
    );
    const btn2 = screen.getByRole("button", { name: /Show chats/ });
    expect(btn2.getAttribute("aria-description")).toBe("The Panel closes to make room.");
    fireEvent.focus(btn2);
    expect(screen.getAllByRole("tooltip")[0]!.textContent).toBe(
      "Show chats (Ctrl+B). The Panel closes to make room.",
    );
  });

  it("More has Export chat… in both layouts", async () => {
    const measure = stubMeasure(1100);
    try {
      const chat = {
        id: 1,
        title: "Trip plans",
        modelRef: "local:/models/a.gguf",
        systemPrompt: null,
        leafMessageId: 2,
        createdAt: 0,
        updatedAt: 0,
        thinking: false,
        workingFolder: null,
      };
      useApp.setState({
        detail: { chat, messages: [message(1, "user", "hi"), message(2, "assistant", "hello")], summary: null },
      });

      for (const width of [1100, 700]) {
        measure.setWidth(width);
        const { unmount } = render(
          <UiProviders>
            <ChatView />
          </UiProviders>,
        );
        await act(async () => {
          fireEvent.pointerDown(screen.getByRole("button", { name: "More for this chat" }), { button: 0, ctrlKey: false });
        });
        const item = await screen.findByRole("menuitem", { name: "Export chat…" });
        await act(async () => {
          fireEvent.click(item);
        });
        expect(await screen.findByRole("heading", { name: "Export this chat" })).toBeTruthy();
        unmount();
      }
      } finally {
      measure.restore();
    }
  });

  it("B9: a call waiting for an answer shows only its approval card, not its tool card", () => {
    const chat = {
      id: 1,
      title: "Approval test",
      modelRef: "local:/models/a.gguf",
      systemPrompt: null,
      leafMessageId: 2,
      createdAt: 0,
      updatedAt: 0,
      thinking: false,
      workingFolder: null,
    };
    const call = { id: "call-1", name: "write_file", arguments: { path: "a.txt" }, recovered: false };
    const assistant = { ...message(2, "assistant", ""), toolCalls: [call] };
    useApp.setState({
      activeChatId: 1,
      detail: { chat, messages: [message(1, "user", "write a.txt"), assistant], summary: null },
      generation: {
        chatId: 1,
        since: 1,
        text: "",
        reasoning: "",
        tools: [
          {
            callId: "call-1",
            name: "write_file",
            arguments: call.arguments,
            recovered: false,
            status: "running",
            decision: null,
            text: "",
            durationMs: null,
            progress: "",
          },
        ],
        notes: [],
        step: 1,
        promptTokens: null,
        completionTokens: null,
        tokensPerSecond: null,
        contextUsed: null,
        nCtx: null,
      },
      approvals: [
        {
          id: "req-1",
          chatId: 1,
          callId: "call-1",
          server: "files",
          tool: "write_file",
          summary: "Create a.txt",
          preview: "+hi",
          card: "grantable",
          reason: "normal",
        },
      ],
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    expect(screen.getByRole("alertdialog")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Write a file|write_file/ })).toBeNull();
  });

  it("B9: once answered, the tool card shows again with its status", () => {
    const chat = {
      id: 1,
      title: "Approval test",
      modelRef: "local:/models/a.gguf",
      systemPrompt: null,
      leafMessageId: 2,
      createdAt: 0,
      updatedAt: 0,
      thinking: false,
      workingFolder: null,
    };
    const call = { id: "call-1", name: "write_file", arguments: { path: "a.txt" }, recovered: false };
    const assistant = { ...message(2, "assistant", ""), toolCalls: [call] };
    const resultMsg = {
      ...message(3, "tool", ""),
      toolResult: { callId: "call-1", name: "write_file", status: "ok" as const, text: "saved", imageCount: 0 },
    };
    useApp.setState({
      activeChatId: 1,
      detail: { chat, messages: [message(1, "user", "write a.txt"), assistant, resultMsg], summary: null },
      generation: null,
      approvals: [],
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByRole("button", { name: /Write a file|Wrote a file|write_file/i })).toBeTruthy();
  });

  it("B6: the dots carry the wait line as their name and show it beside them", () => {
    const chat = {
      id: 1,
      title: "Wait test",
      modelRef: "local:/models/a.gguf",
      systemPrompt: null,
      leafMessageId: 1,
      createdAt: 0,
      updatedAt: 0,
      thinking: false,
      workingFolder: null,
    };
    useApp.setState({
      activeChatId: 1,
      detail: { chat, messages: [message(1, "user", "hello")], summary: null },
      generation: {
        chatId: 1,
        since: 1,
        text: "",
        reasoning: "",
        tools: [],
        notes: [],
        step: 0,
        promptTokens: null,
        completionTokens: null,
        tokensPerSecond: null,
        contextUsed: null,
        nCtx: null,
      },
      approvals: [],
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    const status = screen.getByRole("status", { name: "Reading your message" });
    expect(status.classList.contains("typing-dots")).toBe(true);
    expect(document.querySelector("[data-wait-line]")?.textContent).toBe("Reading your message");
  });

  it("the Thinking menu ticks the chat's level and calls set_chat_thinking_level", async () => {
    setChatThinkingLevel.mockClear();
    const chat = {
      id: 1,
      title: "Thinking test",
      modelRef: "local:/models/a.gguf",
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: true,
      thinkingLevel: "medium" as const,
      workingFolder: null,
    };
    useApp.setState({
      activeChatId: 1,
      detail: { chat, messages: [], summary: null },
      generation: null,
      approvals: [],
      runtime: {
        state: "ready",
        modelPath: "/models/a.gguf",
        thinking: true,
        supportsTools: true,
        nCtx: 4_096,
      } as RuntimeStatus,
    });
    render(
      <UiProviders>
        <ChatView />
      </UiProviders>,
    );
    const trigger = screen.getByRole("button", { name: "Thinking: Medium" });
    await act(async () => {
      fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
      fireEvent.click(trigger);
    });
    const medium = await screen.findByRole("menuitemradio", { name: "Medium" });
    expect(medium.getAttribute("aria-checked")).toBe("true");
    const longItem = screen.getByRole("menuitemradio", { name: "Long" });
    expect(longItem.getAttribute("aria-checked")).toBe("false");
    await act(async () => {
      fireEvent.click(longItem);
    });
    expect(setChatThinkingLevel).toHaveBeenCalledWith(1, "long");
  });
});


describe("Find in a long chat", () => {
  afterEach(cleanup);

  it("keeps the message it found on the page after it is closed, or its word matches nothing", () => {
    const messages = Array.from({ length: 200 }, (_, i) =>
      message(i + 1, i % 2 === 0 ? "user" : "assistant", i === 9 ? "the needle" : `text ${i + 1}`),
    );
    show(detail("remote:1:m", null, messages));
    const found = () => document.querySelector('[data-message="10"]');
    expect(found()).toBeNull();
    act(() => void window.dispatchEvent(new Event("app:find-in-chat")));
    const box = () => document.querySelector<HTMLInputElement>("[data-chat-find-bar] input")!;
    fireEvent.change(box(), { target: { value: "needle" } });
    expect(found()).not.toBeNull();
    fireEvent.change(box(), { target: { value: "needles" } });
    expect(found()).not.toBeNull();
    fireEvent.keyDown(box(), { key: "Escape" });
    expect(document.querySelector("[data-chat-find-bar]")).toBeNull();
    expect(found()).not.toBeNull();
    // Another chat starts at its newest messages as before.
    act(() => useApp.setState({ activeChatId: 2, detail: { ...detail("remote:1:m", null, messages), chat: { ...detail("remote:1:m", null, []).chat, id: 2 } } }));
    expect(found()).toBeNull();
  });
});
