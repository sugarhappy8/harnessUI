import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { render } from "../../lib/testing/renderWithUi";
import type { SavedPrompt, ToolDto } from "../../lib/types";

const ipcMock = vi.hoisted(() => ({
  listSavedPrompts: vi.fn<() => Promise<SavedPrompt[]>>(),
  saveSavedPrompt: vi.fn<(p: SavedPrompt) => Promise<SavedPrompt>>(),
  deleteSavedPrompt: vi.fn<(id: string) => Promise<void>>(),
  restoreStarterPrompts: vi.fn<() => Promise<SavedPrompt[]>>(),
  listPromptTools: vi.fn<() => Promise<ToolDto[]>>(),
  listModelOptions: vi.fn(async () => []),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { SavedPrompts } = await import("./SavedPrompts");
const { SAVED_PROMPT_WORDS } = await import("../../lib/words");

const STARTERS: SavedPrompt[] = [
  { id: "sp_1", name: "Summarise", text: "Summarise this:", modelRef: null, systemPrompt: null, tools: null, starterKey: "summarise" },
  { id: "sp_2", name: "Translate", text: "Translate into {language}:", modelRef: null, systemPrompt: null, tools: null, starterKey: "translate" },
];

const TOOLS: ToolDto[] = [
  {
    exposed: "read_file",
    server: "files",
    original: "read_file",
    description: "Read a file",
    enabledInChat: true,
    available: true,
    ready: true,
    builtin: true,
    companion: false,
    changed: false,
    shown: true,
    tokenEstimate: 100,
    guideTokens: 0,
    schemaError: null,
    allowAnyArgs: false,
    alwaysAsk: false,
    destructive: false,
  },
];

describe("SavedPrompts settings page (0.6.5 C5.3a)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listSavedPrompts.mockResolvedValue(STARTERS);
    ipcMock.listPromptTools.mockResolvedValue(TOOLS);
    ipcMock.saveSavedPrompt.mockImplementation(async (p) => ({ ...p, id: p.id || "sp_new" }));
    ipcMock.deleteSavedPrompt.mockResolvedValue(undefined);
    ipcMock.restoreStarterPrompts.mockResolvedValue(STARTERS);
  });
  afterEach(cleanup);

  it("shows the difference from pinned instructions and lists starters", async () => {
    render(<SavedPrompts />);
    expect(screen.getByText(SAVED_PROMPT_WORDS.lead)).toBeTruthy();
    expect(await screen.findByText("Summarise")).toBeTruthy();
    expect(screen.getByText("Translate")).toBeTruthy();
  });

  it("refuses a sixth blank with the store's sentence and offers tools from listPromptTools", async () => {
    render(<SavedPrompts />);
    await screen.findByText("Summarise");
    fireEvent.click(screen.getByRole("button", { name: SAVED_PROMPT_WORDS.add }));
    const toolsToggle = await screen.findByLabelText(SAVED_PROMPT_WORDS.toolsLabel);
    fireEvent.click(toolsToggle);
    expect(await screen.findByText("read_file")).toBeTruthy();
    expect(ipcMock.listPromptTools).toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText(SAVED_PROMPT_WORDS.nameLabel), { target: { value: "Too many" } });
    fireEvent.change(screen.getByLabelText(SAVED_PROMPT_WORDS.textLabel), {
      target: { value: "{a} {b} {c} {d} {e} {f}" },
    });
    expect(screen.getByText(SAVED_PROMPT_WORDS.tooManyBlanks)).toBeTruthy();
    expect((screen.getByRole("button", { name: SAVED_PROMPT_WORDS.save }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("restores starter prompts", async () => {
    render(<SavedPrompts />);
    await screen.findByText("Summarise");
    fireEvent.click(screen.getByRole("button", { name: SAVED_PROMPT_WORDS.restoreStarters }));
    await waitFor(() => expect(ipcMock.restoreStarterPrompts).toHaveBeenCalledTimes(1));
  });

  it("keeps a persona's empty tools list when something else about it is changed", async () => {
    const persona: SavedPrompt = { id: "sp_3", name: "Reviewr", text: "Review this:", tools: [] } as unknown as SavedPrompt;
    ipcMock.listSavedPrompts.mockResolvedValue([persona, STARTERS[0]!]);
    render(<SavedPrompts />);
    await screen.findByText("Reviewr");
    async function rename(n: number, name: string) {
      fireEvent.click(screen.getAllByRole("button", { name: new RegExp(`^${SAVED_PROMPT_WORDS.edit}`) })[n]!);
      fireEvent.change(await screen.findByLabelText(SAVED_PROMPT_WORDS.nameLabel), { target: { value: name } });
      fireEvent.click(screen.getByRole("button", { name: SAVED_PROMPT_WORDS.save }));
    }
    await rename(0, "Reviewer");
    await waitFor(() => expect(ipcMock.saveSavedPrompt).toHaveBeenCalledWith(expect.objectContaining({ name: "Reviewer", tools: [] })));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await rename(1, "Shorten");
    await waitFor(() => expect(ipcMock.saveSavedPrompt).toHaveBeenLastCalledWith(expect.objectContaining({ name: "Shorten", tools: null })));
  });
});
