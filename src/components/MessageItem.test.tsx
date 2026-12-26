// [0.0.7 P6] Edit and resend dropped the message's images, files and mentions without a word,
// and a message with only an image could not be resent. The edit box shows them now, each
// with a way to remove it, and the new message keeps the rest.
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ErrorInfo, MentionRef, MessageDto } from "../lib/types";
import { CHAT_WORDS } from "../lib/words";
import { LOCAL, MODELS } from "./studio/fixtures/models";
import type { MediaModel, RefItem } from "./studio/types";
import type { VoiceEngineStatus } from "./voice/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: vi.fn(() => false),
  getAttachment: vi.fn(async (id: number) => `data:image/png;base64,${id}`),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));
// The pin button talks to the backend; here it is a button in its place.
vi.mock("./context/PinMessageButton", () => ({
  PinMessageButton: () => <button type="button" aria-label="Pin for this chat" />,
}));
vi.mock("./studio/api");
vi.mock("./voice/api");

const { MessageItem } = await import("./MessageItem");
const studioApi = await import("./studio/api");
const voiceApi = await import("./voice/api");
const { useStudio } = await import("../store/studio");
const { useReadAloud } = await import("../store/readAloud");
const { useVoice } = await import("../store/voice");
const { INPUT_DELAY_MS } = await import("../lib/useInputDelay");

const mention: MentionRef = {
  attachmentId: 7,
  label: "calc.py:add",
  kind: "function",
  path: "/work/calc.py",
  symbol: "add",
  startLine: 4,
  endLine: 5,
  truncated: false,
};

function user(over: Partial<MessageDto> = {}): MessageDto {
  return {
    id: 12,
    parentId: 11,
    role: "user",
    text: "What's wrong here?",
    reasoning: null,
    status: "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: 0,
    siblingIds: [12],
    imageIds: [5],
    documents: [{ id: 6, name: "notes.txt" }],
    toolCalls: [],
    toolResult: null,
    mentions: [mention],
    ...over,
  };
}

async function edit(m: MessageDto, onEditResend = vi.fn()) {
  await act(async () => {
    render(
      <MessageItem
        message={m}
        isLastAssistant={false}
        busy={false}
        onRegenerate={() => undefined}
        onEditResend={onEditResend}
        onSwitchBranch={() => undefined}
      />,
    );
  });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
  });
  return onEditResend;
}

describe("edit and resend (0.0.7 P6)", () => {
  afterEach(cleanup);

  it("shows the message's image, file and mention in the edit box, and resends them with the new text", async () => {
    const onEditResend = await edit(user());
    const form = screen.getByRole("textbox", { name: "Edit message" }).closest("form") as HTMLElement;
    expect(form.querySelector("img")?.getAttribute("src")).toBe("data:image/png;base64,5");
    expect(form.textContent).toContain("notes.txt");
    expect(form.textContent).toContain("calc.py:add");
    fireEvent.change(screen.getByRole("textbox", { name: "Edit message" }), {
      target: { value: "What is wrong in this picture?" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onEditResend).toHaveBeenCalledWith(expect.objectContaining({ id: 12 }), "What is wrong in this picture?", [
      5, 6, 7,
    ]);
  });

  it("lets each attachment be removed before sending", async () => {
    const onEditResend = await edit(user());
    fireEvent.click(screen.getByRole("button", { name: "Remove notes.txt" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove mention calc.py:add" }));
    const form = screen.getByRole("textbox", { name: "Edit message" }).closest("form") as HTMLElement;
    expect(form.textContent).not.toContain("notes.txt");
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onEditResend).toHaveBeenCalledWith(expect.objectContaining({ id: 12 }), "What's wrong here?", [5]);
  });

  it("resends a message that has only an image, and needs text once nothing is left", async () => {
    const onEditResend = await edit(user({ text: "", documents: [], mentions: [] }));
    const send = screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;
    expect(send.disabled).toBe(false);
    fireEvent.click(send);
    expect(onEditResend).toHaveBeenCalledWith(expect.objectContaining({ id: 12 }), "", [5]);
    cleanup();
    const nothing = await edit(user({ text: "", documents: [], mentions: [] }));
    fireEvent.click(screen.getByRole("button", { name: "Remove image 1" }));
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.submit(screen.getByRole("textbox", { name: "Edit message" }).closest("form")!);
    expect(nothing).not.toHaveBeenCalled();
  });

  it("starts again from all of the message's attachments each time it is edited", async () => {
    await edit(user());
    fireEvent.click(screen.getByRole("button", { name: "Remove notes.txt" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    const form = screen.getByRole("textbox", { name: "Edit message" }).closest("form") as HTMLElement;
    expect(form.textContent).toContain("notes.txt");
  });
});

// [0.0.7 P6a review] An edit box opened before a reply started stayed open with Send on. The app
// refused that send as busy, and on the way the running reply's text and tool cards vanished.
describe("the edit box while a reply is being written", () => {
  afterEach(cleanup);

  it("can't send until the reply is done, and keeps what was written", async () => {
    const onEditResend = vi.fn();
    const props = {
      message: user(),
      isLastAssistant: false,
      onRegenerate: () => undefined,
      onEditResend,
      onSwitchBranch: () => undefined,
    };
    let view!: ReturnType<typeof render>;
    await act(async () => {
      view = render(<MessageItem {...props} busy={false} />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Edit message" }), { target: { value: "Look again" } });
    // A reply starts (sent from the message box) while the edit box is open.
    await act(async () => {
      view.rerender(<MessageItem {...props} busy />);
    });
    const send = screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    fireEvent.click(send);
    fireEvent.submit(send.closest("form")!);
    expect(onEditResend).not.toHaveBeenCalled();
    // Still open with the new text, to send when the reply is done.
    expect((screen.getByRole("textbox", { name: "Edit message" }) as HTMLTextAreaElement).value).toBe("Look again");
    await act(async () => {
      view.rerender(<MessageItem {...props} busy={false} />);
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onEditResend).toHaveBeenCalledTimes(1);
    expect(onEditResend).toHaveBeenCalledWith(expect.objectContaining({ id: 12 }), "Look again", [5, 6, 7]);
  });
});

// [0.3.0 F3] The edit box closed the moment Send was pressed. When the app refused the new
// message (a different model loaded, a model that reads no pictures), the edit was gone.
describe("an edit the app refuses (0.3.0 F3)", () => {
  afterEach(cleanup);

  const box = () => screen.queryByRole("textbox", { name: "Edit message" }) as HTMLTextAreaElement | null;

  it("keeps the edit box open with the edited text and what is attached", async () => {
    const onEditResend = await edit(user(), vi.fn().mockResolvedValue(false));
    fireEvent.change(box()!, { target: { value: "What is wrong in this picture?" } });
    fireEvent.click(screen.getByRole("button", { name: "Remove notes.txt" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    expect(onEditResend).toHaveBeenCalledWith(expect.objectContaining({ id: 12 }), "What is wrong in this picture?", [
      5, 7,
    ]);
    expect(box()?.value).toBe("What is wrong in this picture?");
    const form = box()!.closest("form") as HTMLElement;
    expect(form.querySelector("img")).toBeTruthy();
    expect(form.textContent).not.toContain("notes.txt");
    expect(form.textContent).toContain("calc.py:add");
    // It can be sent again as it is.
    onEditResend.mockResolvedValue(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    expect(onEditResend).toHaveBeenCalledTimes(2);
    expect(onEditResend.mock.calls[1]).toEqual(onEditResend.mock.calls[0]);
    expect(box()).toBeNull();
  });

  it("closes the box only once the app has taken the message", async () => {
    let answer: (taken: boolean) => void = () => undefined;
    await edit(
      user(),
      vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve))),
    );
    fireEvent.change(box()!, { target: { value: "Look again" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    expect(box()?.value).toBe("Look again");
    await act(async () => {
      answer(true);
    });
    expect(box()).toBeNull();
  });
});

// [0.1.0 B11] *Open in Studio* on a picture attached in a chat: the picture is kept as an added
// picture (`studio_add_ref`, the same checks as a picture dropped on Studio's tray) and goes
// into the Pictures tab's tray as a reference, and Studio is shown there.
describe("Open in Studio", () => {
  const INITIAL = useStudio.getState();
  const KEPT: RefItem = { sha256: "d".repeat(64), mime: "image/png", sizeBytes: 1200, role: null };
  /** The fixture's first picture model, which takes up to 16 references. */
  const flare = MODELS[0]!;
  /** A picture model that takes no pictures. */
  const noRefs: MediaModel = {
    ...flare,
    id: "test/no-refs",
    params: flare.params.filter((p) => p.kind.type !== "images"),
  };

  /** Studio read once, its Pictures tab on `model` at OpenRouter. */
  function studioOn(model: MediaModel | null) {
    const draft = useStudio.getState().drafts.image;
    useStudio.setState({
      loaded: true,
      endpoints: [
        {
          providerId: 1,
          name: "OpenRouter",
          company: "openrouter",
          host: "openrouter.ai",
          cloud: true,
          hasKey: true,
          fetchedAt: 1,
          models: model ? [model] : [],
        },
      ],
      drafts: {
        ...useStudio.getState().drafts,
        image: { ...draft, target: model ? { endpoint: 1 } : null, model: model?.id ?? null },
      },
    });
  }

  async function shown(m: MessageDto) {
    await act(async () => {
      render(
        <MessageItem
          message={m}
          isLastAssistant={false}
          busy={false}
          onRegenerate={() => undefined}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
        />,
      );
    });
  }

  async function click(el: HTMLElement) {
    await act(async () => {
      fireEvent.click(el);
    });
    await act(async () => {
      for (let i = 0; i < 10; i++) await Promise.resolve();
    });
  }

  beforeEach(() => {
    vi.clearAllMocks();
    useStudio.setState(INITIAL, true);
    vi.mocked(studioApi.studioAddRef).mockResolvedValue(KEPT);
  });
  afterEach(cleanup);

  it("Open in Studio puts an attached picture in the tray", async () => {
    studioOn(flare);
    // Get models was left open in Studio: the picture's tray is shown, not that view.
    useStudio.setState({ localView: true });
    ipcMock.getAttachment.mockResolvedValueOnce("data:image/webp;base64,UklGRg==");
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    expect(studioApi.studioAddRef).toHaveBeenCalledWith({
      mime: "image/webp",
      fileName: "This picture",
      data: "UklGRg==",
    });
    expect(useStudio.getState().drafts.image.refs).toEqual([{ ...KEPT, role: "reference" }]);
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "image", localView: false });
  });

  it("Open in Studio puts the cursor in Studio's prompt (the button is hidden now)", async () => {
    studioOn(flare);
    await shown(user({ documents: [], mentions: [] }));
    const frame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
    await frame();
    const focused = vi.fn();
    window.addEventListener("app:focus-studio-prompt", focused);
    try {
      await click(screen.getByRole("button", { name: "Open in Studio" }));
      await frame();
      expect(focused).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:focus-studio-prompt", focused);
    }
  });

  it("with several pictures, each says which it is", async () => {
    studioOn(flare);
    await shown(user({ imageIds: [5, 8], documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open picture 2 in Studio" }));
    expect(studioApi.studioAddRef).toHaveBeenCalledWith({ mime: "image/png", fileName: "This picture", data: "8" });
    screen.getByRole("button", { name: "Open picture 1 in Studio" });
  });

  it("is not offered in the edit box", async () => {
    await edit(user());
    expect(screen.queryByRole("button", { name: /in Studio/ })).toBeNull();
  });

  it("a model that takes no pictures keeps it out, says why, and stays in the chat", async () => {
    studioOn(noRefs);
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    screen.getByText("Not added to Studio. This model takes no added pictures.");
    expect(studioApi.studioAddRef).not.toHaveBeenCalled();
    expect(useStudio.getState().view).toBe("chat");
    expect(useStudio.getState().drafts.image.refs).toEqual([]);
  });

  it("with no picture model in Studio yet, says so", async () => {
    studioOn(null);
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    screen.getByText("Not added to Studio. There is no picture model yet: open Studio to get one.");
    expect(useStudio.getState().view).toBe("chat");
  });

  it("a picture the backend refuses says why and stays in the chat", async () => {
    studioOn(flare);
    vi.mocked(studioApi.studioAddRef).mockRejectedValue({
      code: "bad_request",
      message: "This picture is larger than 20 MB.",
      nextStep: "",
      details: "",
    });
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    screen.getByText("Not added to Studio. This picture is larger than 20 MB.");
    expect(useStudio.getState().view).toBe("chat");
  });

  it("a refusal with a next step says what to do", async () => {
    studioOn(flare);
    vi.mocked(studioApi.studioAddRef).mockRejectedValue({
      code: "studio_disk_full",
      message: "The disk is full.",
      nextStep: "Free up some space, then try again.",
      details: "",
    });
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    screen.getByText("Not added to Studio. The disk is full.");
    screen.getByText("Free up some space, then try again.");
  });

  it("reads what Studio has saved first when Studio was never opened, and sends nothing", async () => {
    vi.mocked(studioApi.studioModels).mockResolvedValue({
      endpoints: [
        {
          providerId: 1,
          name: "OpenRouter",
          company: "openrouter",
          host: "openrouter.ai",
          cloud: true,
          hasKey: true,
          fetchedAt: 1,
          models: [flare],
        },
      ],
    });
    vi.mocked(studioApi.studioLocalModels).mockResolvedValue({ ...LOCAL, installed: [] });
    vi.mocked(studioApi.studioRuns).mockResolvedValue({ runs: [], next: null });
    vi.mocked(studioApi.studioLive).mockResolvedValue([]);
    vi.mocked(studioApi.studioGetPrefs).mockResolvedValue({
      lastModel: { image: { target: { endpoint: 1 }, model: flare.id } },
      advancedOpen: false,
      settingsOpen: false,
      prefsVersion: 1,
      confirmEveryVideo: true,
      confirmUnknownPrice: false,
      confirmAtUsd: 1,
      dailyLimitUsd: 10,
      setups: [],
      galleryDir: null,
      gpuPolicy: "unload",
      reloadChatAfter: false,
      suggestionDismissed: true,
      localNoticeAcceptedAt: null,
      lastImportMode: null,
    });
    vi.mocked(studioApi.studioUsage).mockResolvedValue({
      spentTodayUsd: 0,
      pendingUsd: 0,
      limitUsd: 10,
      folder: "/home/me/harnessUI/studio",
      bytes: 0,
      pictures: 0,
      videos: 0,
    });
    await shown(user({ documents: [], mentions: [] }));
    await click(screen.getByRole("button", { name: "Open in Studio" }));
    expect(useStudio.getState().loaded).toBe(true);
    expect(useStudio.getState().drafts.image).toMatchObject({ model: flare.id, refs: [{ ...KEPT, role: "reference" }] });
    expect(useStudio.getState().view).toBe("studio");
    expect(studioApi.studioRefreshModels).not.toHaveBeenCalled();
    expect(studioApi.studioModelPrice).not.toHaveBeenCalled();
  });
});

// [0.3.0 C2] A message's small buttons are out of the way until they are wanted. They must
// never be out of reach: see-through at rest, never `display: none`, and shown while the pointer
// is over the message or focus is anywhere inside it.
describe("a message's actions (0.3.0 C2)", () => {
  afterEach(cleanup);

  function reply(over: Partial<MessageDto> = {}): MessageDto {
    return user({
      id: 13,
      parentId: 12,
      role: "assistant",
      text: "It is the missing comma.",
      modelRef: "local:/models/Qwen3-8B-Q4_K_M.gguf",
      tokensPerSecond: 40.6,
      siblingIds: [13],
      imageIds: [],
      documents: [],
      mentions: [],
      ...over,
    });
  }

  async function shown(m: MessageDto, isLastAssistant = false) {
    await act(async () => {
      render(
        <MessageItem
          message={m}
          isLastAssistant={isLastAssistant}
          busy={false}
          onRegenerate={() => undefined}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
        />,
      );
    });
  }

  /** The box that holds `buttons`: see-through at rest, shown on hover, while focus is in the
   *  message `inside` is part of, and always where nothing can hover. */
  function expectShownWhenWanted(buttons: HTMLElement[], inside: HTMLElement) {
    const box = buttons[0]!.parentElement as HTMLElement;
    for (const b of buttons) {
      expect(b.tagName).toBe("BUTTON");
      // In the tab order, and never `display: none`: a button that is not drawn takes no focus.
      expect(b.getAttribute("tabindex")).not.toBe("-1");
      expect(b.classList.contains("hidden"), "display: none").toBe(false);
      expect(b.closest("[hidden], [inert], [aria-hidden='true']")).toBeNull();
      expect(b.parentElement).toBe(box);
    }
    expect(box.classList.contains("hidden"), "display: none").toBe(false);
    expect(box.classList.contains("opacity-0")).toBe(true);
    expect(box.className).toContain("group-hover:opacity-100");
    expect(box.className).toContain("group-focus-within:opacity-100");
    // Where nothing can hover (a touch screen) they are always shown.
    expect(box.className).toContain("[@media(hover:none)]:opacity-100");
    // The message is the group: the pointer over its text, or focus on any of its buttons.
    const message = box.closest(".group") as HTMLElement;
    expect(message).toBeTruthy();
    expect(message.contains(inside)).toBe(true);
    for (const b of buttons) {
      b.focus();
      expect(document.activeElement).toBe(b);
      expect(message.contains(document.activeElement)).toBe(true);
    }
  }

  it("an older reply's Copy shows while the pointer is over the reply or focus is in it", async () => {
    await shown(reply());
    const copy = screen.getByRole("button", { name: "Copy message" });
    expectShownWhenWanted([copy], screen.getByText("It is the missing comma."));
    // Only the newest reply can be asked for again.
    expect(screen.queryByRole("button", { name: "Regenerate" })).toBeNull();
  });

  it("the newest reply's Copy and Regenerate stay in sight", async () => {
    // It is the reply a person copies or asks for again; after a reply that failed, Regenerate
    // is the way to try again, and must not have to be found by hovering.
    await shown(reply(), true);
    const copy = screen.getByRole("button", { name: "Copy message" });
    const again = screen.getByRole("button", { name: "Regenerate" });
    const box = copy.parentElement as HTMLElement;
    expect(again.parentElement).toBe(box);
    expect(box.classList.contains("opacity-0")).toBe(false);
    expect(box.classList.contains("hidden")).toBe(false);
    expect(copy.closest(".opacity-0, .hidden, [hidden], [inert], [aria-hidden='true']")).toBeNull();
    // Their names and their order stay: [0.3.0 W4] Read aloud comes after Copy.
    expect(again.getAttribute("aria-label")).toBe("Regenerate");
    // [0.4.0 A3] And the word is visible beside the icon.
    expect(again.textContent).toContain("Regenerate");
    expect(screen.getByText("Regenerate", { selector: "span" })).toBeTruthy();
    const read = screen.getByRole("button", { name: "Read aloud" });
    expect(read.parentElement).toBe(box);
    const order = screen.getAllByRole("button");
    expect([order.indexOf(read), order.indexOf(again)]).toEqual([order.indexOf(copy) + 1, order.indexOf(copy) + 2]);
  });

  it("a reply that failed with nothing written still offers Regenerate, in sight", async () => {
    const failed = { code: "network", message: "The model did not answer.", nextStep: "Try again.", details: "" };
    await shown(reply({ text: "", status: "error", error: failed, tokensPerSecond: null }), true);
    const again = screen.getByRole("button", { name: "Regenerate" });
    expect(again.closest(".opacity-0, .hidden, [hidden], [inert], [aria-hidden='true']")).toBeNull();
    expect(screen.queryByRole("button", { name: "Copy message" })).toBeNull();
  });

  it("my message's Edit and Pin show while the pointer is over the message or focus is in it", async () => {
    await shown(user({ imageIds: [], documents: [], mentions: [] }));
    const edit = screen.getByRole("button", { name: "Edit and resend" });
    const pin = screen.getByRole("button", { name: "Pin for this chat" });
    expectShownWhenWanted([edit, pin], screen.getByText("What's wrong here?"));
    expect(edit.getAttribute("data-tip")).toBe("Edit and resend");
    const order = screen.getAllByRole("button");
    expect(order.indexOf(pin)).toBe(order.indexOf(edit) + 1);
  });

  it("keeps in sight what is not an action: the versions, Stopped and the speed", async () => {
    await shown(reply({ status: "stopped", siblingIds: [9, 13] }));
    const hidden = (screen.getByRole("button", { name: "Copy message" }).parentElement as HTMLElement);
    expect(hidden.classList.contains("opacity-0")).toBe(true);
    // [0.4.0 A2] The speed is a tooltip on a small gauge, not a number under the reply.
    const tip = "Speed: about 30 words a second (40.6 tokens/s)";
    const speed = screen.getByLabelText(tip);
    expect(screen.queryByText("40.6 tokens/s")).toBeNull();
    for (const said of [screen.getByText("Stopped"), speed, screen.getByText(/2\s*\/\s*2/)]) {
      expect(hidden.contains(said)).toBe(false);
      expect(said.closest(".opacity-0")).toBeNull();
    }
    // The version buttons are beside their count, in sight too, and still named.
    for (const name of ["Previous version", "Next version"]) {
      const b = screen.getByRole("button", { name });
      expect(hidden.contains(b)).toBe(false);
      expect(b.closest(".opacity-0")).toBeNull();
    }
    expect(speed.getAttribute("data-tip")).toBe(tip);
  });

  it("my message's versions stay in sight beside its hidden actions", async () => {
    await shown(user({ siblingIds: [10, 12], imageIds: [], documents: [], mentions: [] }));
    const hidden = screen.getByRole("button", { name: "Edit and resend" }).parentElement as HTMLElement;
    expect(hidden.classList.contains("opacity-0")).toBe(true);
    for (const name of ["Previous version", "Next version"]) {
      expect(hidden.contains(screen.getByRole("button", { name }))).toBe(false);
    }
    expect(screen.getByText(/2\s*\/\s*2/).closest(".opacity-0")).toBeNull();
  });

  it("lets my message in a right-to-left language read from the right, in the bubble and in its edit box", async () => {
    // The bubble and the edit box take their direction from the text's own first letters
    // (`dir="auto"`): Arabic reads right to left, and a word in English inside it stays in place.
    const arabic = "بالعربية؟ وماذا تعني path هنا؟";
    await shown(user({ text: arabic, imageIds: [], documents: [], mentions: [] }));
    expect(screen.getByText(arabic).getAttribute("dir")).toBe("auto");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    expect(screen.getByRole("textbox", { name: "Edit message" }).getAttribute("dir")).toBe("auto");
  });
});

// [0.3.0 P1 items 3 and 4] The version arrows when they are off, and the keyboard's way through
// my message's buttons.
describe("my message's buttons (0.3.0 P1)", () => {
  afterEach(cleanup);

  async function mine(busy: boolean, siblingIds = [10, 12]) {
    await act(async () => {
      render(
        <MessageItem
          message={user({ siblingIds, imageIds: [], documents: [], mentions: [] })}
          isLastAssistant={false}
          busy={busy}
          onRegenerate={() => undefined}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
        />,
      );
    });
  }

  it("draws an arrow that is off clearly fainter than one that works", async () => {
    // The last of two versions: Next is off, Previous works.
    await mine(false);
    const previous = screen.getByRole("button", { name: "Previous version" }) as HTMLButtonElement;
    const next = screen.getByRole("button", { name: "Next version" }) as HTMLButtonElement;
    expect(previous.disabled).toBe(false);
    expect(next.disabled).toBe(true);
    // Was `disabled:opacity-60` (ICON_BUTTON's), too close to a working arrow; now 30 %.
    for (const arrow of [previous, next]) {
      expect(arrow.classList.contains("disabled:opacity-30")).toBe(true);
      expect(arrow.classList.contains("disabled:opacity-60")).toBe(false);
    }
  });

  it("turns both arrows off while a reply is written, with the same faint look", async () => {
    await mine(true, [10, 12, 14]);
    for (const name of ["Previous version", "Next version"]) {
      const arrow = screen.getByRole("button", { name }) as HTMLButtonElement;
      expect(arrow.disabled).toBe(true);
      expect(arrow.classList.contains("disabled:opacity-30")).toBe(true);
    }
  });

  it("is reached by Tab in the order it is drawn: Edit, Pin, then the versions", async () => {
    await mine(false, [12, 14]);
    const names = screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual(["Edit and resend", "Pin for this chat", "Previous version", "Next version"]);
    // The row that holds them is not drawn reversed, so the screen's order is the document's.
    const row = screen.getByRole("button", { name: "Previous version" }).closest(".group > div:last-child") as HTMLElement;
    expect(row.contains(screen.getByRole("button", { name: "Edit and resend" }))).toBe(true);
    expect(row.classList.contains("flex-row-reverse")).toBe(false);
    expect(row.classList.contains("flex")).toBe(true);
  });
});

// [0.3.0 W4] A finished reply's speaker button, after Copy (design 6.6): Read aloud, then
// "Getting the voice ready…" with a spinner, then Stop reading; a failure is said under the reply
// in the engine's words with Try again; with no voice model, it opens Voice.
describe("Read aloud (0.3.0 W4)", () => {
  let asked: { text: string; answer(): void; refuse(e: unknown): void }[] = [];
  // jsdom does no layout and has no scrollIntoView: what is brought into sight is recorded.
  let brought: Element[] = [];

  beforeEach(() => {
    asked = [];
    brought = [];
    Element.prototype.scrollIntoView = function (this: Element) {
      brought.push(this);
    };
    vi.mocked(voiceApi.voiceSpeak).mockImplementation(
      (_id, text) =>
        new Promise<ArrayBuffer>((resolve, reject) => {
          asked.push({ text, answer: () => resolve(new ArrayBuffer(8)), refuse: reject });
        }),
    );
    vi.mocked(voiceApi.voiceSpeakCancel).mockResolvedValue(undefined);
    URL.createObjectURL = vi.fn(() => "blob:read-1");
    URL.revokeObjectURL = vi.fn();
    vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue(undefined);
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => undefined);
  });
  afterEach(() => {
    act(() => useReadAloud.getState().stop());
    useReadAloud.setState({ failed: {} });
    cleanup();
    vi.restoreAllMocks();
    delete (Element.prototype as Partial<Element>).scrollIntoView;
  });

  function reply(over: Partial<MessageDto> = {}): MessageDto {
    return user({
      id: 13,
      parentId: 12,
      role: "assistant",
      text: "It is the **missing comma**. Add it after `b`.",
      siblingIds: [13],
      imageIds: [],
      documents: [],
      mentions: [],
      ...over,
    });
  }

  async function shown(m: MessageDto, isLastAssistant = false) {
    await act(async () => {
      render(
        <MessageItem
          message={m}
          isLastAssistant={isLastAssistant}
          busy={false}
          onRegenerate={() => undefined}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
        />,
      );
    });
  }

  async function press(name: string) {
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name }));
    });
    await act(async () => {
      for (let i = 0; i < 20; i++) await Promise.resolve();
    });
  }

  it("sits after Copy with Copy's look, focus and touch rules", async () => {
    await shown(reply());
    const copy = screen.getByRole("button", { name: "Copy message" });
    const read = screen.getByRole("button", { name: "Read aloud" });
    expect(read.parentElement).toBe(copy.parentElement);
    expect(read.className).toBe(copy.className);
    expect(read.getAttribute("data-tip")).toBe("Read aloud");
    const order = screen.getAllByRole("button");
    expect(order.indexOf(read)).toBe(order.indexOf(copy) + 1);
    const box = read.parentElement as HTMLElement;
    expect(box.classList.contains("opacity-0")).toBe(true);
    expect(box.className).toContain("group-focus-within:opacity-100");
    expect(box.className).toContain("[@media(hover:none)]:opacity-100");
  });

  it("is not on a reply being written, nor on one with no words", async () => {
    await shown(reply({ status: "streaming" }));
    expect(screen.queryByRole("button", { name: "Read aloud" })).toBeNull();
    cleanup();
    await shown(reply({ text: "", status: "error", error: { code: "x", message: "No answer.", nextStep: "", details: "" } }), true);
    expect(screen.queryByRole("button", { name: "Read aloud" })).toBeNull();
  });

  it("reads the reply's plain words: getting ready with a spinner, then Stop reading, which stops it", async () => {
    await shown(reply());
    await press("Read aloud");
    expect(asked.map((a) => a.text)).toEqual(["It is the missing comma."]);
    const ready = screen.getByRole("button", { name: "Getting the voice ready…" });
    expect(ready.querySelector(".animate-spin")).toBeTruthy();
    // While it is read, its buttons stay in sight, though it is not the newest reply.
    expect((ready.parentElement as HTMLElement).classList.contains("opacity-0")).toBe(false);
    await act(async () => asked[0]!.answer());
    await act(async () => {
      for (let i = 0; i < 20; i++) await Promise.resolve();
    });
    const stop = screen.getByRole("button", { name: "Stop reading" });
    expect(stop.getAttribute("data-tip")).toBe("Stop reading");
    await press("Stop reading");
    expect(voiceApi.voiceSpeakCancel).toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Read aloud" })).toBeTruthy();
  });

  it("says a failure under the reply in the engine's words, in sight, and Try again reads it again", async () => {
    await shown(reply());
    await press("Read aloud");
    await act(async () =>
      asked[0]!.refuse({
        code: "voice_engine_failed",
        message: "The voice engine stopped while it was speaking.",
        nextStep: "Try again. If it keeps happening, try a smaller model.",
        details: "",
      }),
    );
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("The voice engine stopped while it was speaking.");
    expect(alert.textContent).toContain("Try again. If it keeps happening, try a smaller model.");
    // Under the reply's buttons, not in place of the reply, and scrolled into sight (under the
    // newest reply it would else be hidden below the chat's edge).
    const read = screen.getByRole("button", { name: "Read aloud" });
    expect(read.compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(brought.some((el) => el.contains(alert))).toBe(true);
    await press("Try again");
    expect(asked).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
    screen.getByRole("button", { name: "Getting the voice ready…" });
  });

  it("a reply with no words to read says so in a plain note, with no Try again (0.3.0 VP2)", async () => {
    await shown(reply({ text: "<br>\n\n---" }));
    await press("Read aloud");
    expect(asked).toEqual([]);
    const note = screen.getByText("This reply has no words to read aloud.");
    // A note, not a failure: nothing went wrong, and reading it again would find nothing again.
    expect(note.closest("[role=alert]")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("says why Voice runs on the processor under the reply from the moment it gets ready (design 6.2)", async () => {
    // In the app, where the engine's status can be read.
    ipcMock.isTauri.mockReturnValue(true);
    vi.mocked(voiceApi.voiceEngineStatus).mockResolvedValue({
      state: "ready",
      modelId: "catalog:kokoro-82m",
      onProcessor: true,
      note: "studioWorking",
      error: null,
      behindClip: false,
    });
    try {
      await shown(reply());
      await press("Read aloud");
      screen.getByRole("button", { name: "Getting the voice ready…" });
      expect(screen.getByRole("status").textContent).toBe("Voice runs on the processor while Studio is working.");
      await press("Getting the voice ready…");
      expect(screen.queryByRole("status")).toBeNull();
    } finally {
      ipcMock.isTauri.mockReturnValue(false);
      useVoice.setState({ engine: null });
    }
  });

  it("says under the reply that it waits for the clip being made in Voice, and no longer once it is read (Task RW1)", async () => {
    ipcMock.isTauri.mockReturnValue(true);
    const behind: VoiceEngineStatus = {
      state: "ready",
      modelId: "catalog:qwen3-tts",
      onProcessor: true,
      note: "studioWorking",
      error: null,
      behindClip: true,
    };
    vi.mocked(voiceApi.voiceEngineStatus).mockResolvedValue(behind);
    try {
      await shown(reply());
      await press("Read aloud");
      screen.getByRole("button", { name: "Getting the voice ready…" });
      // Said before the processor note: the voice is not being made yet.
      const status = screen.getByRole("status");
      expect(status.textContent).toBe("Waiting for the clip being made in Voice to finish.");
      expect(status.hasAttribute("data-behind-clip")).toBe(true);
      await act(async () => useVoice.setState({ engine: { ...behind, behindClip: false } }));
      expect(screen.getByRole("status").textContent).toBe("Voice runs on the processor while Studio is working.");
      await press("Getting the voice ready…");
      expect(screen.queryByRole("status")).toBeNull();
    } finally {
      ipcMock.isTauri.mockReturnValue(false);
      useVoice.setState({ engine: null });
    }
  });

  it("says nothing of a clip under a reply already playing, while its next part waits behind one (Task RW3)", async () => {
    ipcMock.isTauri.mockReturnValue(true);
    const engine: VoiceEngineStatus = {
      state: "ready",
      modelId: "catalog:qwen3-tts",
      onProcessor: false,
      note: null,
      error: null,
      behindClip: false,
    };
    vi.mocked(voiceApi.voiceEngineStatus).mockResolvedValue(engine);
    try {
      await shown(reply());
      await press("Read aloud");
      await act(async () => asked[0]!.answer());
      await act(async () => {
        for (let i = 0; i < 20; i++) await Promise.resolve();
      });
      screen.getByRole("button", { name: "Stop reading" });
      // The reply's next part waits behind a clip: the part being played is not waiting.
      await act(async () => useVoice.setState({ engine: { ...engine, behindClip: true } }));
      expect(screen.queryByText("Waiting for the clip being made in Voice to finish.")).toBeNull();
      expect(screen.queryByRole("status")).toBeNull();
    } finally {
      ipcMock.isTauri.mockReturnValue(false);
      useVoice.setState({ engine: null });
    }
  });

  it("with no voice model, opens Voice", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    await shown(reply());
    await press("Read aloud");
    await act(async () => asked[0]!.refuse({ code: "voice_no_model", message: "No voice model.", nextStep: "", details: "" }));
    await act(async () => {
      for (let i = 0; i < 20; i++) await Promise.resolve();
    });
    expect(opened).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).toBeNull();
    screen.getByRole("button", { name: "Read aloud" });
    window.removeEventListener("app:open-voice", opened);
  });
});

// WW2 R2-19: Edit and resend hid its own button and focused nothing, so the keyboard's place
// fell to the page. The edit box takes the focus; Cancel gives it back to Edit, and a message
// the app took sends it to the message box (Edit is off while the new reply is written).
describe("the focus around Edit and resend (WW2 R2-19)", () => {
  afterEach(cleanup);
  const editBox = () => screen.getByRole("textbox", { name: "Edit message" }) as HTMLTextAreaElement;

  it("goes to the edit box, at the end of its text, when it opens", async () => {
    await edit(user());
    expect(document.activeElement).toBe(editBox());
    expect(editBox().selectionStart).toBe("What's wrong here?".length);
  });

  it("goes back to Edit after Cancel, and after a send with nothing left to send", async () => {
    await edit(user());
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Edit and resend" }));
    fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    for (const name of ["Remove image 1", "Remove notes.txt", "Remove mention calc.py:add"]) {
      fireEvent.click(screen.getByRole("button", { name }));
    }
    fireEvent.change(editBox(), { target: { value: "  " } });
    fireEvent.submit(editBox().closest("form")!);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Edit and resend" }));
  });

  // [WW4 P-4] The message box takes the focus from the resend path itself (ChatView's
  // `editResend`, tested with the real store in ChatView.send.test.tsx), as this row may have
  // left the list by then: the row only closes its box, and gives the focus nowhere else.
  it("closes the box once the app took the edited message, leaving the focus to the resend path, and stays in a box it refused", async () => {
    const asked = vi.fn();
    window.addEventListener("app:focus-input", asked);
    try {
      const onEditResend = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
      await edit(user(), onEditResend);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Send" }));
      });
      expect(screen.getByRole("textbox", { name: "Edit message" })).toBeTruthy();
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Send" }));
      });
      expect(screen.queryByRole("textbox", { name: "Edit message" })).toBeNull();
      // Not back on Edit (off while the new reply is written), and not asked twice.
      expect(document.activeElement).not.toBe(screen.getByRole("button", { name: "Edit and resend" }));
      expect(asked).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("app:focus-input", asked);
    }
  });
});

// WW2 R2-23: the person's messages had nothing that said who wrote them, for a screen reader.
describe("who wrote my message (WW2 R2-23)", () => {
  afterEach(cleanup);

  it("says You before the message, out of sight and outside its text's own direction", async () => {
    await act(async () => {
      render(
        <MessageItem
          message={user({ text: "مرحبا", imageIds: [], documents: [], mentions: [] })}
          isLastAssistant={false}
          busy={false}
          onRegenerate={() => undefined}
          onEditResend={vi.fn()}
          onSwitchBranch={() => undefined}
        />,
      );
    });
    const said = screen.getByText("You");
    expect(said.className.split(" ")).toContain("sr-only");
    const bubble = screen.getByText("مرحبا");
    // Read first, and not inside the bubble whose direction its first letters set.
    expect(said.compareDocumentPosition(bubble) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(bubble.contains(said)).toBe(false);
    expect(bubble.textContent).toBe("مرحبا");
  });
});

// [0.5.0 A3.2] A reply that broke after some text (code `cut_off`, A3.1) offers Continue under the
// newest reply, while no reply runs, with Regenerate beside it. Every other error keeps the plain box.
describe("a reply cut off part-way (0.5.0 A3.2)", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  const cutOff: ErrorInfo = {
    code: "cut_off",
    message: "The reply was cut off: the model engine stopped.",
    nextStep: "Choose Continue to pick up where it stopped, or regenerate to start again.",
    details: "the stream ended: connection reset",
  };

  function reply(over: Partial<MessageDto> = {}): MessageDto {
    return user({
      id: 13,
      parentId: 12,
      role: "assistant",
      text: "It is the missing comma, and the rest of the answer",
      modelRef: "local:/models/Qwen3-8B-Q4_K_M.gguf",
      status: "error",
      error: cutOff,
      tokensPerSecond: null,
      siblingIds: [13],
      imageIds: [],
      documents: [],
      mentions: [],
      ...over,
    });
  }

  function shown(
    m: MessageDto,
    over: { isLastAssistant?: boolean; busy?: boolean; onContinue?: () => void; onRegenerate?: (id: number) => void } = {},
  ) {
    act(() => {
      render(
        <MessageItem
          message={m}
          isLastAssistant={over.isLastAssistant ?? true}
          busy={over.busy ?? false}
          onRegenerate={over.onRegenerate ?? (() => undefined)}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
          onContinue={over.onContinue}
        />,
      );
    });
  }

  it("offers Continue under the newest cut-off reply", () => {
    vi.useFakeTimers();
    const onContinue = vi.fn();
    shown(reply(), { onContinue });
    // A notice, not an alert: the words say why the reply stopped, and the text that arrived stays.
    const notice = screen.getByRole("status");
    expect(notice.textContent).toContain("The reply was cut off: the model engine stopped.");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("It is the missing comma, and the rest of the answer")).toBeTruthy();
    // Continue ignores a click for a moment after it appears, as the other Continue buttons do.
    const cont = screen.getByRole("button", { name: "Continue" });
    fireEvent.click(cont);
    expect(onContinue).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(INPUT_DELAY_MS + 10);
    });
    fireEvent.click(cont);
    expect(onContinue).toHaveBeenCalledTimes(1);
    // Regenerate is beside it in the box, and only once: the reply's own row does not repeat it.
    const again = screen.getByRole("button", { name: "Regenerate" });
    expect(notice.contains(again)).toBe(true);
    expect(screen.getAllByRole("button", { name: "Regenerate" })).toHaveLength(1);
  });

  it("offers no Continue while a reply is running or under an older reply", () => {
    // A reply is running: the newest reply's box is the plain one, with no Continue or Regenerate.
    shown(reply(), { busy: true, onContinue: vi.fn() });
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Regenerate" })).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("The reply was cut off");
    cleanup();
    // A newer message came after it: it is no longer the newest reply.
    shown(reply(), { isLastAssistant: false, onContinue: vi.fn() });
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Regenerate" })).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("The reply was cut off");
  });

  it("keeps the plain error box for other errors", () => {
    const refused: ErrorInfo = {
      code: "unauthorized",
      message: "The key was refused.",
      nextStep: "Check the API key in Settings → Endpoints, then regenerate.",
      details: "",
    };
    // With no text: the plain box, and Regenerate where it always was, once, under the reply.
    shown(reply({ text: "", error: refused }), { onContinue: vi.fn() });
    expect(screen.getByRole("alert").textContent).toContain("The key was refused.");
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.getAllByRole("button", { name: "Regenerate" })).toHaveLength(1);
    cleanup();
    // With some text as well: still the plain box, with no Continue.
    shown(reply({ error: refused }), { onContinue: vi.fn() });
    expect(screen.getByRole("alert").textContent).toContain("The key was refused.");
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });

  it("starts the reply again from the box's Regenerate", () => {
    const onRegenerate = vi.fn();
    shown(reply(), { onContinue: vi.fn(), onRegenerate });
    fireEvent.click(screen.getByRole("button", { name: "Regenerate" }));
    expect(onRegenerate).toHaveBeenCalledWith(13);
  });

  it("offers no Continue when nothing can ask for the rest, and keeps Regenerate under the reply", () => {
    // Without onContinue there is nothing for a Continue to do: the box stays plain, and the
    // reply's own row keeps its Regenerate.
    shown(reply());
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("The reply was cut off");
    expect(screen.getAllByRole("button", { name: "Regenerate" })).toHaveLength(1);
  });
});

// [0.5.0 B3] A chat that no longer fits the model's memory is not a failure: the app stopped on
// purpose. Its error is the amber notice, not the red alert, and the buttons that go with it are
// drawn inside the notice (ChatView hands them to the message as `errorActions`).
describe("the error of a chat that is too long (0.5.0 B3)", () => {
  afterEach(cleanup);

  const tooLong: ErrorInfo = {
    code: "context_full",
    message: "This chat no longer fits in what the model can remember.",
    nextStep: "Start a new chat, or let the model remember more in Model settings.",
    details: "",
  };

  function reply(over: Partial<MessageDto> = {}): MessageDto {
    return user({
      id: 13,
      parentId: 12,
      role: "assistant",
      text: "",
      modelRef: "local:/models/Qwen3-8B-Q4_K_M.gguf",
      status: "error",
      error: tooLong,
      tokensPerSecond: null,
      siblingIds: [13],
      imageIds: [],
      documents: [],
      mentions: [],
      ...over,
    });
  }

  function shown(m: MessageDto, errorActions?: ReactNode) {
    act(() => {
      render(
        <MessageItem
          message={m}
          isLastAssistant
          busy={false}
          onRegenerate={() => undefined}
          onEditResend={async () => true}
          onSwitchBranch={() => undefined}
          errorActions={errorActions}
        />,
      );
    });
  }

  it("B3: a too-long chat's error shows in the notice tone", () => {
    // Each of the four errors about the chat no longer fitting: a status with the warning tile.
    for (const code of ["context_full", "context_overflow", "tools_do_not_fit", "pinned_do_not_fit"]) {
      shown(reply({ error: { ...tooLong, code } }));
      const notice = screen.getByRole("status");
      expect(notice.textContent, code).toContain(tooLong.message);
      expect(screen.queryByRole("alert"), code).toBeNull();
      const tile = notice.querySelector("span.grid") as HTMLElement;
      expect(tile.className, code).toContain("bg-warning/10");
      expect(tile.className, code).not.toContain("bg-danger/10");
      cleanup();
    }
    // Any other error stays the alert.
    shown(reply({ error: { code: "network", message: "The server did not answer.", nextStep: "", details: "" } }));
    expect(screen.getByRole("alert").textContent).toContain("The server did not answer.");
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("B3: a memory error draws the actions it is given inside its card", () => {
    shown(reply(), <button type="button">Summarise</button>);
    const notice = screen.getByRole("status");
    expect(notice.contains(screen.getByRole("button", { name: "Summarise" }))).toBe(true);
    // Regenerate stays where it was, in the reply's own row under the notice.
    expect(notice.contains(screen.getByRole("button", { name: "Regenerate" }))).toBe(false);
  });
});

// [0.5.0 A5] A message being written drew its "…" as a live region of its own, which said the
// reply's progress aloud twice over (ChatView's own status line says how a reply ended), and the
// person's name above a message was text, not a heading: a screen reader's heading keys had
// nothing to jump between.
describe("what a screen reader hears of a message (0.5.0 A5)", () => {
  afterEach(cleanup);

  const props = {
    isLastAssistant: true,
    busy: true,
    onRegenerate: () => undefined,
    onEditResend: async () => true,
    onSwitchBranch: () => undefined,
  };

  it("has no live region in a message being written", () => {
    const writing = user({
      id: 13,
      parentId: 12,
      role: "assistant",
      text: "",
      status: "streaming",
      siblingIds: [13],
      imageIds: [],
      documents: [],
      mentions: [],
    });
    const { container } = render(<MessageItem message={writing} {...props} />);
    // The "…" is still there for whoever sees the message...
    expect(screen.getByText("…")).toBeTruthy();
    // ...and nothing in it is a live region.
    expect(container.querySelector("[aria-live]")).toBeNull();
    expect(container.querySelector("[aria-busy]")).toBeNull();
  });

  it("makes You a level-2 heading, out of sight, before the message", () => {
    render(<MessageItem message={user({ text: "Hello", imageIds: [], documents: [], mentions: [] })} {...props} busy={false} />);
    const you = screen.getByRole("heading", { level: 2, name: "You" });
    expect(you.tagName).toBe("H2");
    expect(you.className.split(" ")).toContain("sr-only");
    // The same words the rest of the app uses for it, said before the message's own words.
    expect(you.textContent).toBe(CHAT_WORDS.you);
    expect(you.compareDocumentPosition(screen.getByText("Hello")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The message's own text is no heading, and a reply's author is ChatView's (the reply has none).
    expect(screen.getAllByRole("heading")).toHaveLength(1);
  });
});

describe("how long it thought (0.6.0 C18.3)", () => {
  afterEach(cleanup);

  function renderReply(thinkingMs: number | null | undefined) {
    const m = user({
      id: 21,
      parentId: 20,
      role: "assistant",
      text: "Done.",
      reasoning: "Let me check step by step.",
      thinkingMs,
      siblingIds: [21],
      imageIds: [],
      documents: [],
      mentions: [],
    });
    return render(
      <MessageItem
        message={m}
        isLastAssistant={true}
        busy={false}
        onRegenerate={() => undefined}
        onEditResend={async () => true}
        onSwitchBranch={() => undefined}
      />,
    );
  }

  it("says Thought for 12 seconds", () => {
    renderReply(12_000);
    expect(screen.getByText("Thought for 12 seconds")).toBeTruthy();
  });

  it("says Thought for a moment under one second", () => {
    renderReply(400);
    expect(screen.getByText("Thought for a moment")).toBeTruthy();
  });

  it("says Thought for 2 min 5 s from a minute up", () => {
    renderReply(125_000);
    expect(screen.getByText("Thought for 2 min 5 s")).toBeTruthy();
  });

  it("keeps Thinking for an old reply", () => {
    renderReply(null);
    expect(screen.getByText("Thinking")).toBeTruthy();
  });
});

describe("branch to new chat button", () => {
  afterEach(cleanup);

  function renderAssistant(opts: {
    status?: MessageDto["status"];
    busy?: boolean;
    readOnly?: boolean;
    onFork?: (id: number) => void;
  }) {
    const m = user({
      id: 99,
      parentId: 98,
      role: "assistant",
      text: "Here is a plan.",
      status: opts.status ?? "complete",
      siblingIds: [99],
      imageIds: [],
      documents: [],
      mentions: [],
    });
    return render(
      <MessageItem
        message={m}
        isLastAssistant={true}
        busy={opts.busy ?? false}
        readOnly={opts.readOnly}
        onRegenerate={() => undefined}
        onEditResend={async () => true}
        onSwitchBranch={() => undefined}
        onFork={opts.onFork}
      />,
    );
  }

  it("renders on completed assistant replies and calls onFork with message id", () => {
    const onFork = vi.fn();
    renderAssistant({ onFork });
    fireEvent.click(screen.getByRole("button", { name: CHAT_WORDS.fork }));
    expect(onFork).toHaveBeenCalledWith(99);
  });

  it("stays hidden while streaming, busy, or readOnly", () => {
    const onFork = vi.fn();
    renderAssistant({ onFork, status: "streaming" });
    expect(screen.queryByRole("button", { name: CHAT_WORDS.fork })).toBeNull();
    cleanup();
    renderAssistant({ onFork, busy: true });
    expect(screen.queryByRole("button", { name: CHAT_WORDS.fork })).toBeNull();
    cleanup();
    renderAssistant({ onFork, readOnly: true });
    expect(screen.queryByRole("button", { name: CHAT_WORDS.fork })).toBeNull();
  });
});
