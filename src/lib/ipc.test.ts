import { afterEach, describe, expect, it, vi } from "vitest";

const core = vi.hoisted(() => ({ invoke: vi.fn(), Channel: class {} }));
vi.mock("@tauri-apps/api/core", () => core);
const events = vi.hoisted(() => ({
  listen: vi.fn<(name: string, handler: (event: { payload: unknown }) => void) => Promise<() => void>>(
    async () => () => undefined,
  ),
}));
vi.mock("@tauri-apps/api/event", () => events);

import {
  chatUsageStats,
  countChats,
  killCommand,
  listChats,
  loadLocalModel,
  modelLoadInfo,
  onToolsRefusalChanged,
  previewModelLoadSettings,
  reloadLocalModel,
  setChatArchived,
  toolsRefusalForget,
  toolsRefusedModels,
  undoReplyChanges,
  unloadModel,
} from "./ipc";

const replaced = { code: "load_replaced", message: "Replaced.", hint: "", details: "" };

describe("changes of what is loaded", () => {
  afterEach(() => core.invoke.mockReset());

  it("send whenIdle only as given, and null settings for the model's own", async () => {
    core.invoke.mockResolvedValue(undefined);
    await expect(loadLocalModel("/m/a.gguf")).resolves.toBe(true);
    expect(core.invoke).toHaveBeenLastCalledWith("load_local_model", {
      path: "/m/a.gguf",
      settings: null,
      whenIdle: null,
    });
    await loadLocalModel("/m/a.gguf", null, true);
    expect(core.invoke).toHaveBeenLastCalledWith("load_local_model", {
      path: "/m/a.gguf",
      settings: null,
      whenIdle: true,
    });
    await expect(unloadModel()).resolves.toBe(true);
    expect(core.invoke).toHaveBeenLastCalledWith("unload_model", { whenIdle: null });
    await unloadModel(true);
    expect(core.invoke).toHaveBeenLastCalledWith("unload_model", { whenIdle: true });
    await expect(reloadLocalModel(true, false)).resolves.toBe(true);
    expect(core.invoke).toHaveBeenLastCalledWith("reload_local_model", { force: true, whenIdle: false });
  });

  it("resolve to false when replaced or cancelled, and pass other errors on", async () => {
    core.invoke.mockRejectedValue(replaced);
    await expect(loadLocalModel("/m/a.gguf", null, true)).resolves.toBe(false);
    await expect(unloadModel(true)).resolves.toBe(false);
    await expect(reloadLocalModel(false, true)).resolves.toBe(false);
    const failed = { code: "model_missing", message: "Missing.", hint: "", details: "" };
    core.invoke.mockRejectedValue(failed);
    await expect(loadLocalModel("/m/a.gguf")).rejects.toBe(failed);
    await expect(unloadModel()).rejects.toBe(failed);
  });
});

describe("one model's settings", () => {
  afterEach(() => core.invoke.mockReset());

  it("ask for the saved settings, or preview unsaved ones with the same command", async () => {
    core.invoke.mockResolvedValue({});
    await modelLoadInfo("/m/a.gguf");
    expect(core.invoke).toHaveBeenLastCalledWith("model_load_info", { path: "/m/a.gguf" });
    const draft = {
      context: "auto" as const,
      gpu: "off" as const,
      saveMemory: "on" as const,
      keepInMemory: "default" as const,
      device: "default" as const,
      thinkingLimit: "default" as const,
      // 0.5.0 D1: Faster replies goes to the backend with the rest, as typed.
      fasterReplies: "on" as const,
    };
    await previewModelLoadSettings("/m/a.gguf", draft);
    expect(core.invoke).toHaveBeenLastCalledWith("model_load_info", { path: "/m/a.gguf", overrides: draft });
  });
});

describe("the backend check", () => {
  afterEach(() => core.invoke.mockReset());

  it("sends the D3 answer, and resolves to null when its wait was cancelled", async () => {
    const { runDiagnostics } = await import("./ipc");
    core.invoke.mockResolvedValue({ text: "report", savedTo: null });
    await expect(runDiagnostics("/m/a.gguf", true)).resolves.toEqual({ text: "report", savedTo: null });
    expect(core.invoke).toHaveBeenLastCalledWith("run_diagnostics", { modelPath: "/m/a.gguf", whenIdle: true });
    await runDiagnostics(null, false);
    expect(core.invoke).toHaveBeenLastCalledWith("run_diagnostics", { modelPath: null, whenIdle: false });
    core.invoke.mockRejectedValue(replaced);
    await expect(runDiagnostics("/m/a.gguf", true)).resolves.toBeNull();
    const failed = { code: "model_missing", message: "Missing.", hint: "", details: "" };
    core.invoke.mockRejectedValue(failed);
    await expect(runDiagnostics("/m/a.gguf", false)).rejects.toBe(failed);
  });
});

describe("ending one command", () => {
  afterEach(() => core.invoke.mockReset());

  it("killCommand invokes kill_command with chatId and callId", async () => {
    core.invoke.mockResolvedValue(true);
    await expect(killCommand(4, "c1")).resolves.toBe(true);
    expect(core.invoke).toHaveBeenLastCalledWith("kill_command", { chatId: 4, callId: "c1" });
  });
});

describe("undoing a reply's file changes", () => {
  afterEach(() => core.invoke.mockReset());

  it("calls undo_reply_changes with the chat and the reply's first message", async () => {
    core.invoke.mockResolvedValue({ restored: [], removed: [], skipped: [] });
    await undoReplyChanges(4, 12);
    expect(core.invoke).toHaveBeenLastCalledWith("undo_reply_changes", { chatId: 4, firstMessageId: 12 });
  });
});

// [0.5.0 A6] The chat list asks for as many chats as it shows, and the search box says how many
// there are.
describe("the chat list's size", () => {
  afterEach(() => core.invoke.mockReset());

  it("listChats sends a limit only when it is given, and never when searching", async () => {
    core.invoke.mockResolvedValue([]);
    await listChats(null);
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", { query: null });
    await listChats("ferry");
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", { query: "ferry" });
    await listChats(null, 700);
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", { query: null, limit: 700 });
    // The key itself is absent, not a null the app would read as a number.
    expect(core.invoke.mock.calls.at(0)?.[1]).not.toHaveProperty("limit");
  });

  it("countChats calls count_chats and gives the number", async () => {
    core.invoke.mockResolvedValue(734);
    await expect(countChats()).resolves.toBe(734);
    expect(core.invoke).toHaveBeenLastCalledWith("count_chats");
  });
});

// [1.1.0 V1] Archived chats, and what the models have written.
describe("archived chats and usage", () => {
  afterEach(() => core.invoke.mockReset());

  it("listChats asks for archived chats only when told to, with a search, a limit and a project", async () => {
    core.invoke.mockResolvedValue([]);
    await listChats(null, undefined, undefined, true);
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", { query: null, archived: true });
    await listChats("ferry lisbon", 20, 4, true);
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", {
      query: "ferry lisbon",
      limit: 20,
      projectId: 4,
      archived: true,
    });
    // Left out, the call is the one it was.
    await listChats(null, 500, 4);
    expect(core.invoke.mock.lastCall).toEqual(["list_chats", { query: null, limit: 500, projectId: 4 }]);
  });

  it("countChats counts the archived chats when asked", async () => {
    core.invoke.mockResolvedValue(3);
    await expect(countChats(true)).resolves.toBe(3);
    expect(core.invoke).toHaveBeenLastCalledWith("count_chats", { archived: true });
    await countChats(false);
    expect(core.invoke.mock.lastCall).toEqual(["count_chats"]);
  });

  it("setChatArchived invokes set_chat_archived with the chat and the state", async () => {
    core.invoke.mockResolvedValue(undefined);
    await setChatArchived(42, true);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_archived", { chatId: 42, archived: true });
    await setChatArchived(42, false);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_archived", { chatId: 42, archived: false });
  });

  it("chatUsageStats sends the days, or null for all time", async () => {
    const stats = { replies: 0, promptTokens: 0, completionTokens: 0, thinkingMs: 0, models: [] };
    core.invoke.mockResolvedValue(stats);
    await expect(chatUsageStats(7)).resolves.toEqual(stats);
    expect(core.invoke).toHaveBeenLastCalledWith("chat_usage_stats", { sinceDays: 7 });
    await chatUsageStats(null);
    expect(core.invoke).toHaveBeenLastCalledWith("chat_usage_stats", { sinceDays: null });
  });
});

// [0.5.0 A7] A model server that turned the tools of connected servers down is not asked again
// until the person says so (the list is the app's, in memory).
describe("models whose server turned the tools down", () => {
  afterEach(() => core.invoke.mockReset());

  it("toolsRefusedModels calls tools_refused_models and gives the model references", async () => {
    core.invoke.mockResolvedValue(["remote:3:llama3.2", "remote:4:qwen3"]);
    await expect(toolsRefusedModels()).resolves.toEqual(["remote:3:llama3.2", "remote:4:qwen3"]);
    expect(core.invoke).toHaveBeenLastCalledWith("tools_refused_models");
  });

  it("toolsRefusalForget calls tools_refusal_forget with the model's reference", async () => {
    core.invoke.mockResolvedValue(null);
    await toolsRefusalForget("remote:3:llama3.2");
    expect(core.invoke).toHaveBeenLastCalledWith("tools_refusal_forget", { modelRef: "remote:3:llama3.2" });
  });
});

describe("the app's word that the models whose server turned the tools down changed", () => {
  it("onToolsRefusalChanged listens to tools-refusal-changed and hands on the list the app sends", async () => {
    let send: (models: string[]) => void = () => undefined;
    const unlisten = vi.fn();
    events.listen.mockImplementationOnce(async (_name, handler) => {
      send = (models) => handler({ payload: models });
      return unlisten;
    });
    const heard = vi.fn();
    await expect(onToolsRefusalChanged(heard)).resolves.toBe(unlisten);
    expect(events.listen).toHaveBeenLastCalledWith("tools-refusal-changed", expect.any(Function));
    send(["remote:3:llama3.2"]);
    send([]);
    expect(heard.mock.calls).toEqual([[["remote:3:llama3.2"]], [[]]]);
  });
});

// [0.5.0 C2.1] Chat export commands and export-progress event.
describe("chat export commands (0.5.0 C2.1)", () => {
  afterEach(() => core.invoke.mockReset());

  const opts = { attachments: true, reasoning: false, tools: false };
  const words = {
    you: "You",
    assistant: "Assistant",
    thinking: "Thinking",
    tool: "Tool",
    sources: "Sources",
    artifacts: "Artifacts",
    model: "Model:",
    started: "Started",
    attached: "Attached:",
    notKept: "(no longer kept)",
    pictureTooBig: "Picture left out (too big):",
    appFolder: "(the app's folder)",
    untitled: "Chat",
    allFolder: "harnessUI chats",
    toolNames: {},
  };

  it("calls export_chat, export_chat_html, export_all_chats and open_export_in_browser", async () => {
    const { exportAllChats, exportChat, exportChatHtml, openExportInBrowser } = await import("./ipc");
    core.invoke.mockResolvedValueOnce("/out/Trip plans.md");
    await expect(exportChat(7, "markdown", opts, words, "/out/Trip plans.md")).resolves.toBe("/out/Trip plans.md");
    expect(core.invoke).toHaveBeenLastCalledWith("export_chat", {
      chatId: 7,
      format: "markdown",
      options: opts,
      words,
      path: "/out/Trip plans.md",
    });

    core.invoke.mockResolvedValueOnce("<!DOCTYPE html>");
    await expect(exportChatHtml(7, opts, words)).resolves.toBe("<!DOCTYPE html>");
    expect(core.invoke).toHaveBeenLastCalledWith("export_chat_html", { chatId: 7, options: opts, words });

    core.invoke.mockResolvedValueOnce({ folder: "/out/all", saved: 2, failed: [] });
    await expect(exportAllChats("html", opts, words, "/out")).resolves.toEqual({
      folder: "/out/all",
      saved: 2,
      failed: [],
    });
    expect(core.invoke).toHaveBeenLastCalledWith("export_all_chats", {
      format: "html",
      options: opts,
      words,
      folder: "/out",
    });

    core.invoke.mockResolvedValueOnce(undefined);
    await expect(openExportInBrowser(7, opts, words)).resolves.toBeUndefined();
    expect(core.invoke).toHaveBeenLastCalledWith("open_export_in_browser", { chatId: 7, options: opts, words });
  });

  it("onExportProgress listens to export-progress and forwards done/total", async () => {
    const { onExportProgress } = await import("./ipc");
    let send: (p: { done: number; total: number }) => void = () => undefined;
    const unlisten = vi.fn();
    events.listen.mockImplementationOnce(async (_name, handler) => {
      send = (p) => handler({ payload: p });
      return unlisten;
    });
    const heard = vi.fn();
    await expect(onExportProgress(heard)).resolves.toBe(unlisten);
    expect(events.listen).toHaveBeenLastCalledWith("export-progress", expect.any(Function));
    send({ done: 12, total: 40 });
    expect(heard).toHaveBeenCalledWith({ done: 12, total: 40 });
  });
});

describe("per-chat thinking level (0.6.0 C18)", () => {
  afterEach(() => core.invoke.mockReset());

  it("setChatThinkingLevel invokes set_chat_thinking_level with chatId and level", async () => {
    const { setChatThinkingLevel } = await import("./ipc");
    core.invoke.mockResolvedValue(undefined);
    await setChatThinkingLevel(5, "medium");
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_thinking_level", { chatId: 5, level: "medium" });
    await setChatThinkingLevel(5, "off");
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_thinking_level", { chatId: 5, level: "off" });
    await setChatThinkingLevel(5, null);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_thinking_level", { chatId: 5, level: null });
  });
});

describe("network contacts (0.6.0 E6.4)", () => {
  afterEach(() => core.invoke.mockReset());

  it("listNetworkContacts invokes list_network_contacts", async () => {
    const { listNetworkContacts } = await import("./ipc");
    core.invoke.mockResolvedValue([]);
    await expect(listNetworkContacts()).resolves.toEqual([]);
    expect(core.invoke).toHaveBeenLastCalledWith("list_network_contacts");
  });
});

describe("browser sign-ins (0.6.0 E4.2)", () => {
  afterEach(() => core.invoke.mockReset());

  it("setChatBrowserKeepSignins and clearBrowserSignins invoke their commands", async () => {
    const { setChatBrowserKeepSignins, clearBrowserSignins } = await import("./ipc");
    core.invoke.mockResolvedValue(undefined);
    await setChatBrowserKeepSignins(9, true);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_browser_keep_signins", { chatId: 9, keep: true });
    await clearBrowserSignins();
    expect(core.invoke).toHaveBeenLastCalledWith("clear_browser_signins");
  });
});

describe("speed-up file and engine speed commands (0.6.0 D1.4b, D1.4c, D5.3a)", () => {
  afterEach(() => core.invoke.mockReset());

  it("downloadSpeedupFile and forgetUnreadableSpeedupFile send modelId only", async () => {
    const { downloadSpeedupFile, forgetUnreadableSpeedupFile } = await import("./ipc");
    core.invoke.mockResolvedValue(undefined);
    await downloadSpeedupFile(42);
    expect(core.invoke).toHaveBeenLastCalledWith("download_speedup_file", { modelId: 42 });
    await forgetUnreadableSpeedupFile(42);
    expect(core.invoke).toHaveBeenLastCalledWith("forget_unreadable_speedup_file", { modelId: 42 });
  });

  it("testEngineSpeeds, stopEngineSpeedTest, and onEngineSpeedProgress wire cleanly", async () => {
    const { testEngineSpeeds, stopEngineSpeedTest, onEngineSpeedProgress } = await import("./ipc");
    core.invoke.mockResolvedValue({
      path: "/m/a.gguf",
      results: [],
      repliesVerdict: { kind: "none" },
      readingVerdict: { kind: "none" },
      stopped: false,
    });
    await testEngineSpeeds("/m/a.gguf");
    expect(core.invoke).toHaveBeenLastCalledWith("test_engine_speeds", { path: "/m/a.gguf" });
    await stopEngineSpeedTest();
    expect(core.invoke).toHaveBeenLastCalledWith("stop_engine_speed_test");

    let send: (p: { backend: string; step: number; total: number }) => void = () => undefined;
    const unlisten = vi.fn();
    events.listen.mockImplementationOnce(async (_name, handler) => {
      send = (p) => handler({ payload: p });
      return unlisten;
    });
    const heard = vi.fn();
    await expect(onEngineSpeedProgress(heard)).resolves.toBe(unlisten);
    expect(events.listen).toHaveBeenLastCalledWith("engine-speed-progress", expect.any(Function));
    send({ backend: "vulkan", step: 1, total: 2 });
    expect(heard).toHaveBeenCalledWith({ backend: "vulkan", step: 1, total: 2 });
  });
});

describe("Connect Part 1 commands and events (0.6.0 CN1.9)", () => {
  afterEach(() => core.invoke.mockReset());

  it("wires all 18 connect IPC commands with their exact names and payloads", async () => {
    const mod = await import("./ipc");
    core.invoke.mockResolvedValue({});

    await mod.connectStatus();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_status");

    await mod.setConnectSharing(true);
    expect(core.invoke).toHaveBeenLastCalledWith("set_connect_sharing", { on: true });

    await mod.setConnectName("Gaming PC");
    expect(core.invoke).toHaveBeenLastCalledWith("set_connect_name", { name: "Gaming PC" });

    await mod.setConnectOptions({ allowRemoteLoad: true, autoStopMinutes: 60, keepAwake: false });
    expect(core.invoke).toHaveBeenLastCalledWith("set_connect_options", {
      allowRemoteLoad: true,
      autoStopMinutes: 60,
      keepAwake: false,
    });

    await mod.setConnectRelay({ kind: "n0", region: "euc1" });
    expect(core.invoke).toHaveBeenLastCalledWith("set_connect_relay", {
      kind: "n0",
      region: "euc1",
    });

    await mod.connectPairOpen();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_open");

    await mod.connectPairCancel();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_cancel");
    await mod.connectPairCancel(true);
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_cancel", { windowOnly: true });

    await mod.connectPairAnswer(true);
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_answer", { accept: true });

    await mod.connectPairListNearby();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_list_nearby");

    await mod.connectPairWithCode("a".repeat(64), "123 456");
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_with_code", {
      id: "a".repeat(64),
      code: "123 456",
    });

    await mod.connectPairWithQr("HUI1-TEST");
    expect(core.invoke).toHaveBeenLastCalledWith("connect_pair_with_qr", { text: "HUI1-TEST" });

    await mod.connectScanBegin();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_scan_begin");

    const raw = new Uint8Array([2, 0, 2, 0, 0, 255, 255, 0]);
    await mod.connectScanFrame(raw);
    expect(core.invoke).toHaveBeenLastCalledWith("connect_scan_frame", raw);

    await mod.connectScanEnd();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_scan_end");

    await mod.connectRemove("a".repeat(64));
    expect(core.invoke).toHaveBeenLastCalledWith("connect_remove", { id: "a".repeat(64) });

    await mod.connectSetDeviceAllowed({ id: "a".repeat(64), canUseMine: false, iUseTheirs: true });
    expect(core.invoke).toHaveBeenLastCalledWith("connect_set_device_allowed", {
      id: "a".repeat(64),
      canUseMine: false,
      iUseTheirs: true,
    });

    await mod.connectSetDeviceAllowed({ id: "a".repeat(64), lendMemory: true, borrowMemory: false });
    expect(core.invoke).toHaveBeenLastCalledWith("connect_set_device_allowed", {
      id: "a".repeat(64),
      lendMemory: true,
      borrowMemory: false,
    });

    await mod.connectListEngines("a".repeat(64));
    expect(core.invoke).toHaveBeenLastCalledWith("connect_list_engines", { id: "a".repeat(64) });

    await mod.connectClearRpcCache();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_clear_rpc_cache");

    await mod.connectStopNow();
    expect(core.invoke).toHaveBeenLastCalledWith("connect_stop_now");

    await mod.connectLoadOn("a".repeat(64), "KEY123");
    expect(core.invoke).toHaveBeenLastCalledWith("connect_load_on", {
      id: "a".repeat(64),
      key: "KEY123",
    });
  });

  it("listens to connect:status, connect:pair-request, and connect:pair-result", async () => {
    const { onConnectStatus, onConnectPairRequest, onConnectPairResult } = await import("./ipc");
    const unlisten = vi.fn();
    events.listen.mockResolvedValue(unlisten);

    const h1 = vi.fn();
    await onConnectStatus(h1);
    expect(events.listen).toHaveBeenLastCalledWith("connect:status", expect.any(Function));

    const h2 = vi.fn();
    await onConnectPairRequest(h2);
    expect(events.listen).toHaveBeenLastCalledWith("connect:pair-request", expect.any(Function));

    const h3 = vi.fn();
    await onConnectPairResult(h3);
    expect(events.listen).toHaveBeenLastCalledWith("connect:pair-result", expect.any(Function));
  });
});

describe("Wave 1B commands (0.6.5 B13, A1.7)", () => {
  afterEach(() => {
    core.invoke.mockReset();
    events.listen.mockClear();
  });

  it("invokes set_chat_pinned and take_start_notices and listens to db-problem", async () => {
    const { setChatPinned, takeStartNotices, onDbProblem } = await import("./ipc");
    core.invoke.mockResolvedValue(undefined);
    await setChatPinned(42, true);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_pinned", { chatId: 42, pinned: true });

    core.invoke.mockResolvedValue({ crashed: null, notices: [], dbProblem: false });
    await expect(takeStartNotices()).resolves.toEqual({ crashed: null, notices: [], dbProblem: false });
    expect(core.invoke).toHaveBeenLastCalledWith("take_start_notices");

    const onProb = vi.fn();
    await onDbProblem(onProb);
    expect(events.listen).toHaveBeenLastCalledWith("db-problem", expect.any(Function));
  });
});

describe("Wave 2 commands (0.6.5 C2 step 2, B8)", () => {
  afterEach(() => {
    core.invoke.mockReset();
    events.listen.mockClear();
  });

  it("invokes backup, restore, redo, and diff commands and listens to progress events", async () => {
    const mod = await import("./ipc");
    core.invoke.mockResolvedValueOnce({ galleryBytes: 100, galleryFiles: 2 });
    await mod.backupOverview();
    expect(core.invoke).toHaveBeenLastCalledWith("backup_overview");

    core.invoke.mockResolvedValueOnce({ path: "/tmp/b.zip", bytes: 123, files: 4, missing: 0 });
    await mod.backupCreate(true);
    expect(core.invoke).toHaveBeenLastCalledWith("backup_create", { includeGallery: true });

    core.invoke.mockResolvedValueOnce({ token: "t1", info: { chats: 1 } });
    await mod.backupInspect();
    expect(core.invoke).toHaveBeenLastCalledWith("backup_inspect");

    core.invoke.mockResolvedValueOnce(undefined);
    await mod.backupRestore("t1");
    expect(core.invoke).toHaveBeenLastCalledWith("backup_restore", { token: "t1" });

    core.invoke.mockResolvedValueOnce({ restored: ["/a"], removed: [], skipped: [] });
    await mod.redoReplyChanges(4, 12);
    expect(core.invoke).toHaveBeenLastCalledWith("redo_reply_changes", { chatId: 4, firstMessageId: 12 });

    core.invoke.mockResolvedValueOnce("+line");
    await mod.replyChangeDiff(4, 12, "/a");
    expect(core.invoke).toHaveBeenLastCalledWith("reply_change_diff", {
      chatId: 4,
      firstMessageId: 12,
      path: "/a",
    });

    const unlisten = vi.fn();
    events.listen.mockResolvedValue(unlisten);
    await mod.onBackupProgress(vi.fn());
    expect(events.listen).toHaveBeenLastCalledWith("backup-progress", expect.any(Function));
    await mod.onRestoreProgress(vi.fn());
    expect(events.listen).toHaveBeenLastCalledWith("restore-progress", expect.any(Function));
  });
});

describe("Wave 3 commands (0.6.5 C5, C3)", () => {
  afterEach(() => {
    core.invoke.mockReset();
    events.listen.mockClear();
  });

  it("invokes saved prompt, MCP prompt/resource, and project commands with expected payloads", async () => {
    const mod = await import("./ipc");

    core.invoke.mockResolvedValueOnce([]);
    await mod.listSavedPrompts();
    expect(core.invoke).toHaveBeenLastCalledWith("list_saved_prompts");

    const prompt = {
      id: "",
      name: "Translate",
      text: "Translate to {language}:",
      modelRef: null,
      systemPrompt: null,
      tools: null,
      starterKey: null,
    };
    core.invoke.mockResolvedValueOnce({ ...prompt, id: "sp_1" });
    await mod.saveSavedPrompt(prompt);
    expect(core.invoke).toHaveBeenLastCalledWith("save_saved_prompt", { prompt });

    core.invoke.mockResolvedValueOnce(undefined);
    await mod.deleteSavedPrompt("sp_1");
    expect(core.invoke).toHaveBeenLastCalledWith("delete_saved_prompt", { id: "sp_1" });

    core.invoke.mockResolvedValueOnce([]);
    await mod.restoreStarterPrompts();
    expect(core.invoke).toHaveBeenLastCalledWith("restore_starter_prompts");

    core.invoke.mockResolvedValueOnce([]);
    await mod.listPromptTools();
    expect(core.invoke).toHaveBeenLastCalledWith("list_prompt_tools");

    core.invoke.mockResolvedValueOnce({ id: 9 });
    await mod.startChatWithPrompt("sp_1", "local:/m.gguf");
    expect(core.invoke).toHaveBeenLastCalledWith("start_chat_with_prompt", {
      id: "sp_1",
      fallbackModelRef: "local:/m.gguf",
    });

    core.invoke.mockResolvedValueOnce([]);
    await mod.listMcpPrompts();
    expect(core.invoke).toHaveBeenLastCalledWith("list_mcp_prompts");

    core.invoke.mockResolvedValueOnce({ previewId: "p1", server: "s", name: "n", text: "t", truncated: false });
    await mod.previewMcpPrompt("s", "n", { k: "v" });
    expect(core.invoke).toHaveBeenLastCalledWith("preview_mcp_prompt", { server: "s", name: "n", arguments: { k: "v" } });

    core.invoke.mockResolvedValueOnce([]);
    await mod.listMcpResources("guide");
    expect(core.invoke).toHaveBeenLastCalledWith("list_mcp_resources", { query: "guide" });

    core.invoke.mockResolvedValueOnce({ previewId: "p2", server: "s", name: "u", text: "t", truncated: false });
    await mod.previewMcpResource("s", "docs://u");
    expect(core.invoke).toHaveBeenLastCalledWith("preview_mcp_resource", { server: "s", uri: "docs://u" });

    core.invoke.mockResolvedValueOnce([]);
    await mod.listProjects();
    expect(core.invoke).toHaveBeenLastCalledWith("list_projects");

    core.invoke.mockResolvedValueOnce({ id: 1, name: "Book" });
    await mod.createProject("Book");
    expect(core.invoke).toHaveBeenLastCalledWith("create_project", { name: "Book" });

    core.invoke.mockResolvedValueOnce({ id: 1, name: "Novel" });
    await mod.updateProject(1, { name: "Novel", ownLibrary: true });
    expect(core.invoke).toHaveBeenLastCalledWith("update_project", {
      id: 1,
      patch: { name: "Novel", ownLibrary: true },
    });

    core.invoke.mockResolvedValueOnce(undefined);
    await mod.deleteProject(1);
    expect(core.invoke).toHaveBeenLastCalledWith("delete_project", { id: 1 });

    core.invoke.mockResolvedValueOnce({ id: 3, projectId: 1 });
    await mod.setChatProject(3, 1);
    expect(core.invoke).toHaveBeenLastCalledWith("set_chat_project", { chatId: 3, projectId: 1 });

    core.invoke.mockResolvedValueOnce({ id: 1, folder: "/book" });
    await mod.approveProjectFolder(1);
    expect(core.invoke).toHaveBeenLastCalledWith("approve_project_folder", { id: 1 });

    core.invoke.mockResolvedValueOnce({ id: 1, folder: null });
    await mod.removeProjectFolder(1);
    expect(core.invoke).toHaveBeenLastCalledWith("remove_project_folder", { id: 1 });

    core.invoke.mockResolvedValueOnce([]);
    await mod.listProjectTools(1);
    expect(core.invoke).toHaveBeenLastCalledWith("list_project_tools", { projectId: 1 });

    core.invoke.mockResolvedValueOnce(undefined);
    await mod.setProjectTools(1, ["read_file"]);
    expect(core.invoke).toHaveBeenLastCalledWith("set_project_tools", { projectId: 1, enabled: ["read_file"] });

    core.invoke.mockResolvedValueOnce([]);
    await mod.listChats(null, 500, 1);
    expect(core.invoke).toHaveBeenLastCalledWith("list_chats", { query: null, limit: 500, projectId: 1 });

    core.invoke.mockResolvedValueOnce({ id: 10 });
    await mod.createChat("local:/a.gguf", 1);
    expect(core.invoke).toHaveBeenLastCalledWith("create_chat", { modelRef: "local:/a.gguf", projectId: 1 });

    const unlisten = vi.fn();
    events.listen.mockResolvedValueOnce(unlisten);
    await mod.onProjectsChanged(vi.fn());
    expect(events.listen).toHaveBeenLastCalledWith("projects-changed", expect.any(Function));
  });
});

describe("Wave 4 commands (0.6.5 C1 Ask my folder)", () => {
  afterEach(() => {
    core.invoke.mockReset();
    events.listen.mockClear();
  });

  it("invokes all 13 library_* commands and listens to library-changed", async () => {
    const mod = await import("./ipc");
    core.invoke.mockResolvedValue({ libraryId: 1 });

    await mod.libraryStatus(2);
    expect(core.invoke).toHaveBeenLastCalledWith("library_status", { libraryId: 2 });
    await mod.libraryStatus(undefined, false);
    expect(core.invoke).toHaveBeenLastCalledWith("library_status", { rescan: false });

    await mod.libraryAddFolder(1);
    expect(core.invoke).toHaveBeenLastCalledWith("library_add_folder", { libraryId: 1 });

    await mod.libraryRemoveFolder(5);
    expect(core.invoke).toHaveBeenLastCalledWith("library_remove_folder", { folderId: 5 });

    await mod.libraryRescan();
    expect(core.invoke).toHaveBeenLastCalledWith("library_rescan");

    await mod.librarySetPaused(true);
    expect(core.invoke).toHaveBeenLastCalledWith("library_set_paused", { paused: true });

    await mod.libraryFiles("skipped", 0, 200, 1);
    expect(core.invoke).toHaveBeenLastCalledWith("library_files", {
      libraryId: 1,
      filter: "skipped",
      offset: 0,
      limit: 200,
    });

    await mod.libraryDeleteIndex();
    expect(core.invoke).toHaveBeenLastCalledWith("library_delete_index");

    await mod.libraryCreate("Research");
    expect(core.invoke).toHaveBeenLastCalledWith("library_create", { name: "Research" });

    await mod.libraryDelete(3);
    expect(core.invoke).toHaveBeenLastCalledWith("library_delete", { libraryId: 3 });

    await mod.libraryOpenFile(7, 2);
    expect(core.invoke).toHaveBeenLastCalledWith("library_open_file", { chatId: 7, n: 2 });

    await mod.libraryShowInFolder(7, 2);
    expect(core.invoke).toHaveBeenLastCalledWith("library_show_in_folder", { chatId: 7, n: 2 });

    await mod.libraryModelDownload("embed");
    expect(core.invoke).toHaveBeenLastCalledWith("library_model_download", { which: "embed" });

    await mod.libraryModelRemove("rerank");
    expect(core.invoke).toHaveBeenLastCalledWith("library_model_remove", { which: "rerank" });

    const unlisten = vi.fn();
    events.listen.mockResolvedValueOnce(unlisten);
    await mod.onLibraryChanged(vi.fn());
    expect(events.listen).toHaveBeenLastCalledWith("library-changed", expect.any(Function));
  });
});

describe("idle unload and incremental long chats (0.6.5 D3.2, D6.2)", () => {
  afterEach(() => core.invoke.mockReset());

  it("calls keep_chat_model_awake and get_messages_after with camelCase args", async () => {
    const { keepChatModelAwake, getMessagesAfter } = await import("./ipc");
    core.invoke.mockResolvedValueOnce(undefined);
    await expect(keepChatModelAwake()).resolves.toBeUndefined();
    expect(core.invoke).toHaveBeenLastCalledWith("keep_chat_model_awake");

    core.invoke.mockResolvedValueOnce({ messages: [], parentSiblingIds: [1] });
    await expect(getMessagesAfter(7, 42)).resolves.toEqual({ messages: [], parentSiblingIds: [1] });
    expect(core.invoke).toHaveBeenLastCalledWith("get_messages_after", { chatId: 7, afterId: 42 });
  });
});

describe("Wave 6 commands (0.6.5 E3, E5, E9)", () => {
  afterEach(() => {
    core.invoke.mockReset();
    events.listen.mockClear();
  });

  it("invokes resolveApproval(allowInternetOnce), confinement, preview_network_status, and test_clicks", async () => {
    const mod = await import("./ipc");

    core.invoke.mockResolvedValueOnce(undefined);
    await mod.resolveApproval("req-internet", "allowInternetOnce", null);
    expect(core.invoke).toHaveBeenLastCalledWith("resolve_approval", {
      id: "req-internet",
      decision: "allowInternetOnce",
      note: null,
    });

    core.invoke.mockResolvedValueOnce({ available: true, unconfined: false });
    await expect(mod.getTerminalConfinement()).resolves.toEqual({ available: true, unconfined: false });
    expect(core.invoke).toHaveBeenLastCalledWith("get_terminal_confinement");

    core.invoke.mockResolvedValueOnce({ available: true, unconfined: true });
    await expect(mod.setTerminalUnconfined(true)).resolves.toEqual({ available: true, unconfined: true });
    expect(core.invoke).toHaveBeenLastCalledWith("set_terminal_unconfined", { on: true });

    const unlisten = vi.fn();
    events.listen.mockResolvedValueOnce(unlisten);
    await mod.onTerminalConfinementChanged(vi.fn());
    expect(events.listen).toHaveBeenLastCalledWith("terminal-confinement-changed", expect.any(Function));

    core.invoke.mockResolvedValueOnce({ sealed: true });
    await expect(mod.previewNetworkStatus()).resolves.toEqual({ sealed: true });
    expect(core.invoke).toHaveBeenLastCalledWith("preview_network_status");

    const round = {
      answered: true,
      hits: { pixels: false, grid1000: true, box1000: false, box1000Yx: false },
    };
    core.invoke.mockResolvedValueOnce(round);
    await expect(mod.testClicks("remote:3:model", 2, true)).resolves.toEqual(round);
    expect(core.invoke).toHaveBeenLastCalledWith("test_clicks", {
      modelRef: "remote:3:model",
      round: 2,
      confirmedRemote: true,
    });
  });
});

describe("thisComputer command (0.6.5 B17.1)", () => {
  afterEach(() => core.invoke.mockReset());

  it("thisComputer invokes this_computer", async () => {
    const { thisComputer } = await import("./ipc");
    const hw = {
      device: "AMD Radeon RX 7600",
      graphicsBytes: 8e9,
      sharedMemory: false,
      ramBytes: 32e9,
      freeDiskBytes: 500e9,
    };
    core.invoke.mockResolvedValueOnce(hw);
    await expect(thisComputer()).resolves.toEqual(hw);
    expect(core.invoke).toHaveBeenLastCalledWith("this_computer");
  });
});
