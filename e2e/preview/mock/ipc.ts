// The mocked backend: every Tauri command the app invokes goes through `handle`. Commands it
// does not know answer `null` and are recorded in `window.__preview.unhandled` (and logged once),
// so a screen that needs a new command shows up there; add a case below for it.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Lora, Run, RunsFilter, SearchFilter, StudioPrefs } from "../../../src/components/studio/types";
import {
  CHATS,
  ENDPOINTS,
  estimateFor,
  INSTALLED_CHAT_MODELS,
  liveRun,
  LOCAL_MODELS,
  MODEL_OPTIONS,
  PREFS,
  priced,
  filesOf,
  planFor,
  repoFor,
  REVERSE_STATUS,
  RUNS,
  RUNTIME,
  sameNamedDownloads,
  SCENE_OF_RUN,
  searchFor,
  USAGE,
  zimageDownload,
  chatUsage,
} from "./data";
import { pictureBytes } from "./pictures";
import { getArtifact, listArtifacts, notFound as artifactNotFound } from "./artifacts";
import { answerApproval, branchInto, chatFor, messagesAfter, REFUSED_MODELS, resolveMentions, searchMentions, setReplyUndone, snippetIn, stopReply, writeReply } from "./chats";
// [1.1.0 V7] The answers of Compare answers, with `?compare=reasoning` (compare.ts).
import { answerWithPreview } from "./compare";
import type { MentionInput, ModelLoadSettings, PackInfo } from "../../../src/lib/types";
import {
  type ChecksMode,
  compareFacts,
  fileChecksFor,
  INSTALLED_CANT_OPEN,
  PREVIEW_MEASURED_SPEEDS,
  recommendedList,
  repoViewFor,
  searchPage,
} from "./chatModels";
import {
  forgetPreviewSpeedupUnreadable,
  markPreviewSpeedupDownloaded,
  modelLoadInfoFor,
  resetModelOverrides,
  saveModelOverrides,
} from "./modelSettings";
import type {
  SuggestedVoiceModel,
  Voice,
  VoiceChoice,
  VoiceClip,
  VoiceEngineStatus,
  VoiceModel,
  VoiceModels,
  VoicePrefs,
  VoiceRepoDetail,
  VoiceSearchResult,
} from "../../../src/components/voice/types";
import {
  analysis as voiceAnalysis,
  APACHE,
  CHATTERBOX,
  CONSENT as VOICE_CONSENT,
  CLIPS as VOICE_CLIPS,
  download as voiceDownload,
  ENGINE as VOICE_ENGINE,
  inspection as voiceInspection,
  KOKORO,
  PREFS as VOICE_PREFS,
  QWEN,
  QWEN_READY,
  repoDetail as voiceRepoDetail,
  RESULTS as VOICE_RESULTS,
  SOPRANO,
  SUGGESTED,
  VOICES,
} from "../../../src/components/voice/testing/fixtures";

type RealRepo = { repo: string; files: { file: string; plan: { slots: unknown } | null }[] };
/** `?real=1`: Get models answers with real backend answers captured from Hugging Face
 *  (src/components/studio/fixtures/real/): the search for "qwen image uncensored", and the
 *  repositories and plans saved there; any other repository is the mock's own. */
const real = new URLSearchParams(location.search).get("real") === "1";
/** `?crash=detail` (with `real=1`): every real repository's plans lose their parts, so a
 *  model's page throws while it is drawn, to show the panel's error notice (0.2.1). */
const crashDetail = new URLSearchParams(location.search).get("crash") === "detail";
const REAL = "../../../src/components/studio/fixtures/real/";
const realFiles = import.meta.glob("../../../src/components/studio/fixtures/real/**/*.json", {
  eager: true,
  import: "default",
}) as Record<string, unknown>;
function realRepo(repo: string): RealRepo | undefined {
  const found = realFiles[`${REAL}${repo.replace("/", "__")}/repo.json`] as RealRepo | undefined;
  if (!found || !crashDetail) return found;
  return { ...found, files: found.files.map((f) => ({ ...f, plan: f.plan && { ...f.plan, slots: null } })) };
}

type Args = Record<string, unknown> | undefined;

/** `?cantopen=1`: Models -> Browse, Installed and Compare hold a model whose kind this version
 *  does not know (the owner's Inkling 2 repository, with its real file list), beside one that
 *  opens. Models are opened from the page with `app:open-models` (detail: the tab). */
const cantOpen = new URLSearchParams(location.search).get("cantopen") === "1";
/** `?checks=` (with `cantopen=1`): how the checks of a repository page's files answer once the page
 *  shows (0.3.0 F7, fix round 1). Left out: at once, every file opens. `slow`: never, so the rows
 *  say "Checking…". `mixed`: one file in an early layout and one not read in time. `limited`: no
 *  verdict at all, as under a Hugging Face rate limit, so the rows say "Not checked yet". */
const checksFlag = new URLSearchParams(location.search).get("checks");
const checksMode: ChecksMode = checksFlag === "slow" || checksFlag === "mixed" || checksFlag === "limited" ? checksFlag : null;

/** [1.1.0 V8] `?engine=missing|partial|downloading|unpacking`: the Windows engine pack's states
 *  (30 MB to download, 13 MB of it here when partial or downloading, all of it when unpacking,
 *  which reads as downloading), which a Mac never has. */
const engineFlag = new URLSearchParams(location.search).get("engine");
/** `?empty=1`: Studio as a new user finds it: nothing installed, no endpoint, no runs. */
const empty = new URLSearchParams(location.search).get("empty") === "1";
/** `?fits=0` (with `empty=1`): nothing in the catalog fits this computer either, so the empty
 *  state is "No models on this computer yet" with *Get models* (Task U9). */
const nothingFits = new URLSearchParams(location.search).get("fits") === "0";
/** `?pictures=1` (with `empty=1`): the picture models stay installed, and no video model is
 *  installed or fits, so the Video tab says "No video models on this computer yet" (U9 fix
 *  round 1). */
const picturesOnly = new URLSearchParams(location.search).get("pictures") === "1";
/** `?approval=fullAccess` (or `allowAll`): every chat starts in that approval mode, so the chat
 *  header shows "Whole computer" and "Full access" in words, its widest buttons. */
const approval = new URLSearchParams(location.search).get("approval") ?? "ask";
/** `?cloud=1` (0.5.0 E1.1): every chat goes to a server on the internet, so the chat header shows
 *  the Cloud mark beside the model's name: with `?approval=fullAccess`, the widest header there is,
 *  for the screens that look at a zoomed window. */
const cloudChats = new URLSearchParams(location.search).get("cloud") === "1";
/** `?dropped=1`: rea is installed and the chat's Reverse engineering group is off, so a program
 *  file dropped on the window (`window.__preview.emit("tauri://drag-drop", { paths, position })`)
 *  is put in the message box with a note to turn the group on, and a second one, outside the
 *  chat's folders, gets a note with *Add a folder…* (0.3.0 Task P1, item 9). */
const dropped = new URLSearchParams(location.search).get("dropped") === "1";
/** `?catalog=newer-app` (0.5.0 F3.3): Settings -> General -> Model catalog's Refresh catalog finds
 *  a release whose catalog is made for a newer harnessUI, and refuses it as `hub.rs`
 *  (`refused_refresh`) does. Left out, the release's catalog is the one the app has. */
const catalogFlag = new URLSearchParams(location.search).get("catalog");
/** `?artifacts=1` (0.5.0 B21.2): the Panel's Artifacts tab holds documents. The first chat ("Refactor
 *  the download queue") has three, with versions to step through, and "Lisbon in March" has two
 *  (mock/artifacts.ts). Left out, the tab says nothing has been made yet, as it always did. */
const artifacts = new URLSearchParams(location.search).get("artifacts") === "1";
/** `?loaded=long` (0.5.0 B3.3): the model that is loaded is the one with the long file name, which
 *  *Vulkan or ROCm on a 7600?* is on, so that chat's own model is the loaded one and no card asks
 *  to load it. Left out, the loaded model is Qwen3-8B (`RUNTIME`). It only changes the answer of
 *  `runtime_status`. */
const loadedFlag = new URLSearchParams(location.search).get("loaded");
/** `?load=progress` (0.6.0 B6.2): starts unloaded and holds any load at 45% with a stage. */
const loadFlag = new URLSearchParams(location.search).get("load");
/** `?unloaded=idle` / `?unloaded=user` (0.6.5 D3.2): starts with the chat model unloaded either
 *  by the idle timer (15 minutes) or by the user. */
const unloadedFlag = new URLSearchParams(location.search).get("unloaded");
let previewRuntime: (typeof RUNTIME & { unloadReason?: { kind: "user" } | { kind: "idle"; minutes: number } | null }) | null =
  loadFlag === "progress"
    ? { ...RUNTIME, state: "stopped" as const, modelPath: null, modelName: null, progress: null, loadStage: null }
    : unloadedFlag === "idle"
      ? {
          ...RUNTIME,
          state: "stopped" as const,
          modelPath: null,
          modelName: null,
          unloadedPath: RUNTIME.modelPath,
          unloadReason: { kind: "idle", minutes: 15 },
          progress: null,
          loadStage: null,
        }
      : unloadedFlag === "user"
        ? {
            ...RUNTIME,
            state: "stopped" as const,
            modelPath: null,
            modelName: null,
            unloadedPath: RUNTIME.modelPath,
            unloadReason: { kind: "user" },
            progress: null,
            loadStage: null,
          }
        : null;
const previewCounters = { getChat: 0, getMessagesAfter: 0, keepAwake: 0 };
let previewLocalModelSettings = {
  ctx: 8192,
  backend: null as string | null,
  device: null as string | null,
  contextAuto: true,
  gpu: "all" as const,
  saveMemory: false,
  keepInMemory: false,
  thinkingLimit: "noLimit" as const,
  fasterReplies: false,
  unloadAfterMinutes: 0,
};
const speedupFlag = new URLSearchParams(location.search).get("speedup");
const speedtestFlag = new URLSearchParams(location.search).get("speedtest");
let cancelPreviewSpeedtest: (() => void) | null = null;
/** `?modelsettings=1` (0.5.0 D1.1) or `?speedup=...` (0.6.0 D1.5): Settings for this model has its
 *  facts (mock/modelSettings.ts), so the chat's model menu opens the panel with its Faster replies
 *  row, and Save and Reset to defaults keep and clear the choices. */
const modelSettingsOn =
  new URLSearchParams(location.search).get("modelsettings") === "1" || speedupFlag !== null;
/** `?unconfined=1` (0.6.5 E3.6): terminal commands run unconfined (shows red Unconfined badge).
 *  `?confinement=none`: system without OS confinement (shows single notice line in Settings). */
const previewConfinement = {
  available: new URLSearchParams(location.search).get("confinement") !== "none",
  unconfined: new URLSearchParams(location.search).get("unconfined") === "1",
};
/** `?sealed=0` (0.6.5 E5.5): simulate open preview network (macOS 13 / unbound proxy). */
const previewSealed = new URLSearchParams(location.search).get("sealed") !== "0";
const LONG_MODEL = MODEL_OPTIONS[2]!;
const LOADED_LONG = { ...RUNTIME, modelPath: LONG_MODEL.ref.replace(/^local:/, ""), modelName: LONG_MODEL.label };
const uninstalled = LOCAL_MODELS.recommended.map((e) => ({ ...e, installed: false }));

/** [0.5.0 A7.2] The models whose server turned the tools of connected servers down, as the app keeps
 *  them: in memory, none to start with (`?toolsrefused=1`: the model of *Refactor the download queue*). */
const refused = new Set<string>(REFUSED_MODELS);
const refusedList = () => [...refused].sort();

const projectsFlag = Number(new URLSearchParams(location.search).get("projects") || "0");
function defaultSavedPrompts() {
  return [
    { id: "sp_summarise", name: "Summarise", text: "Summarise the following in clear bullet points:\n\n", modelRef: null, systemPrompt: null, tools: null, starterKey: "summarise" },
    { id: "sp_proofread", name: "Proofread", text: "Fix spelling, grammar, and clarity while keeping my voice:\n\n", modelRef: null, systemPrompt: null, tools: null, starterKey: "proofread" },
    { id: "sp_explain", name: "Explain simply", text: "Explain this in plain language for someone new to the topic:\n\n", modelRef: null, systemPrompt: null, tools: null, starterKey: "explain" },
    { id: "sp_translate", name: "Translate", text: "Translate the following into {language}:\n\n", modelRef: null, systemPrompt: null, tools: null, starterKey: "translate" },
    { id: "sp_review", name: "Review my code", text: "Review this code for bugs, edge cases, and readability:\n\n", modelRef: null, systemPrompt: null, tools: null, starterKey: "review" },
  ];
}
function initialProjects() {
  if (!Number.isFinite(projectsFlag) || projectsFlag <= 0) return [];
  if (projectsFlag === 1) {
    return [
      { id: 1, name: "Book", folder: "/home/me/Projects/book", defaultModelRef: null as string | null, folded: false, chats: 2, libraryId: null as number | null },
      { id: 2, name: "Home budget", folder: null as string | null, defaultModelRef: null as string | null, folded: true, chats: 1, libraryId: null as number | null },
    ];
  }
  const list = [];
  for (let i = 1; i <= projectsFlag; i++) {
    list.push({
      id: i,
      name: `Project ${i}`,
      folder: i % 3 === 0 ? `/home/me/Projects/project-${i}` : null,
      defaultModelRef: null as string | null,
      folded: i > 2,
      chats: i <= 2 ? 1 : 0,
      libraryId: null as number | null,
    });
  }
  return list;
}
/** [1.1.0 V4] How a search in the chats answers: `slow`, `fail`, or at once. */
const chatSearchFlag = new URLSearchParams(location.search).get("chatsearch");
// [1.1.0 V6] `?personas=1`: three personas beside the starters, for the delete question, the
// composer's "+" menu and starting one: a model that is not the loaded one, blanks and no model,
// and a model that is gone, with all tools off.
const personasFlag = new URLSearchParams(location.search).get("personas") === "1";
function personaPrompts(): ReturnType<typeof defaultSavedPrompts> {
  if (!personasFlag) return [];
  const persona = (id: string, name: string, text: string, modelRef: string | null, systemPrompt: string, tools: string[] | null = null) =>
    ({ id, name, text, modelRef, systemPrompt, tools, starterKey: null }) as unknown as ReturnType<typeof defaultSavedPrompts>[number];
  return [
    persona("sp_reviewer", "Code reviewer", "Review the change below and cite line numbers.\n\n", MODEL_OPTIONS[1]!.ref, "Be concise."),
    persona("sp_letter", "Letter writer", "Write a letter to {recipient} about {topic}.", null, "Write warmly."),
    persona("sp_translator", "Old translator", "Translate into French:\n\n", "local:/models/removed/translator-7b.gguf", "You translate.", []),
  ];
}
const wave3State = {
  savedPrompts: [...defaultSavedPrompts(), ...personaPrompts()],
  nextPromptId: 10,
  nextPreviewId: 1,
  projects: initialProjects(),
  nextProjectId: Math.max(10, Number.isFinite(projectsFlag) ? projectsFlag : 0),
  chatProject: (projectsFlag > 0 ? { 1: 1, 2: 1 } : {}) as Record<number, number | null>,
};

const state = {
  prefs: (empty ? { ...PREFS, lastModel: {}, setups: [] } : { ...PREFS }) as StudioPrefs,
  local:
    empty && picturesOnly
      ? {
          ...LOCAL_MODELS,
          installed: LOCAL_MODELS.installed.filter((m) => m.kind === "image"),
          recommended: LOCAL_MODELS.recommended.filter((e) => e.kind === "image"),
          notHere: [...LOCAL_MODELS.notHere, ...uninstalled.filter((e) => e.kind === "video")],
        }
      : empty
        ? {
            ...LOCAL_MODELS,
            installed: [],
            installedBytes: 0,
            moreFit: nothingFits ? 0 : 2,
            recommended: nothingFits ? [] : uninstalled,
            notHere: nothingFits ? [...uninstalled, ...LOCAL_MODELS.notHere] : LOCAL_MODELS.notHere,
          }
        : LOCAL_MODELS,
  endpoints: empty ? [] : ENDPOINTS,
  runs: empty ? [] : RUNS.map((r) => ({ ...r })),
  live: empty ? [] : [liveRun()],
  downloads: sameNamedDownloads() as ReturnType<typeof zimageDownload>[],
  /** Thinking as the chat header's button last set it, by chat. */
  thinking: {} as Record<number, boolean>,
  /** [0.6.0 C18] Per-chat thinking level as the header menu last set it, by chat. */
  thinkingLevel: {} as Record<number, "short" | "medium" | "long" | null>,
  browserKeepSignins: {} as Record<number, boolean>,
  /** The approval mode the chat header's menu last set, by chat. */
  approval: {} as Record<number, string>,
  /** Model ref last chosen for a chat in preview mode. */
  chatModel: {} as Record<number, string | null>,
  /** [0.6.5 B13] Pinned timestamps overridden in preview mode. */
  pinned: {} as Record<number, number | null>,
  /** [1.1.0 V1] Chats archived or brought back in preview mode, over what `CHATS` says. */
  archived: {} as Record<number, boolean>,
  /** Chats created during preview interaction (e.g. picking a model from the Welcome screen). */
  createdChats: [] as { id: number; title: string; updatedAt: number; modelRef: string | null }[],
};

// [1.1.0 V8] The engine as `?engine=` asks for it.
if (engineFlag === "missing" || engineFlag === "partial" || engineFlag === "downloading" || engineFlag === "unpacking") {
  const PACK = 30_303_000;
  state.local = {
    ...state.local,
    engine: {
      ...state.local.engine,
      state: engineFlag === "missing" ? "notInstalled" : engineFlag === "unpacking" ? "downloading" : engineFlag,
      downloadBytes: PACK,
      licenseName: "MIT",
      bytesDone: engineFlag === "missing" ? null : engineFlag === "unpacking" ? PACK : 13 * 1024 * 1024,
    },
  };
}

/** [1.1.0 V1] Whether a chat is archived: as last set here, else as `CHATS` has it. */
function chatArchived(c: { id: number; archived?: boolean }): boolean {
  return state.archived[c.id] ?? c.archived ?? false;
}

const previewVideoOutputs = RUNS.filter((r) => r.kind === "video").flatMap((r) =>
  r.outputs.map((o) => ({ run: r, output: o })),
);

let remixProjects: {
  project: {
    id: string;
    name: string;
    visualBible: string;
    aspectRatio: string;
    createdAt: number;
    updatedAt: number;
  };
  ingredients: {
    id: string;
    projectId: string;
    kind: string;
    role: string;
    name: string;
    refSha256: string;
    mime: string;
    outputId: string | null;
    createdAt: number;
  }[];
  clips: {
    id: string;
    projectId: string;
    position: number;
    runId: string | null;
    outputId: string;
    label: string;
    trimStartMs: number;
    trimEndMs: number | null;
    muted: boolean;
    notes: string;
    createdAt: number;
  }[];
}[] = [
  {
    project: {
      id: "remix-demo-1",
      name: "Cyber Noir Short",
      visualBible: "35mm anamorphic lens, rainy neon Tokyo alley, teal shadows & warm amber highlights",
      aspectRatio: "16:9",
      createdAt: Date.now() - 300_000,
      updatedAt: Date.now() - 60_000,
    },
    ingredients: [
      {
        id: "ing-demo-1",
        projectId: "remix-demo-1",
        kind: "image",
        role: "character",
        name: "Maya",
        refSha256: "a".repeat(64),
        mime: "image/png",
        outputId: null,
        createdAt: Date.now() - 250_000,
      },
      {
        id: "ing-demo-2",
        projectId: "remix-demo-1",
        kind: "image",
        role: "location",
        name: "RainyAlley",
        refSha256: "c".repeat(64),
        mime: "image/png",
        outputId: null,
        createdAt: Date.now() - 240_000,
      },
      {
        id: "ing-demo-3",
        projectId: "remix-demo-1",
        kind: "audio",
        role: "audio",
        name: "SynthScore",
        refSha256: "d".repeat(64),
        mime: "audio/wav",
        outputId: null,
        createdAt: Date.now() - 230_000,
      },
    ],
    clips: previewVideoOutputs.slice(0, 2).map(({ run, output }, idx) => ({
      id: `clip-demo-${idx + 1}`,
      projectId: "remix-demo-1",
      position: idx,
      runId: run.id,
      outputId: output.id,
      label: idx === 0 ? "Opening Establishing Shot" : "Close-up Reaction",
      trimStartMs: 0,
      trimEndMs: idx === 0 ? 4200 : null,
      muted: false,
      notes: run.prompt,
      createdAt: Date.now() - 200_000 + idx * 10_000,
    })),
  },
];

// ---- Connect Parts 1 & 2 (0.6.0 CN1, 0.6.5 CN2) ------------------------------------------------
const connectFlag = new URLSearchParams(location.search).get("connect");
const relayFlag = new URLSearchParams(location.search).get("relay");
let pairRequestEmitted = false;

function previewQrMatrix(): { size: number; cells: string } {
  // Deterministic 21x21 QR-like finder pattern so QrPicture draws crisp SVG rects in preview.
  const size = 21;
  const rows: string[] = [];
  for (let y = 0; y < size; y++) {
    let row = "";
    for (let x = 0; x < size; x++) {
      const inFinder = (fx: number, fy: number) => {
        const dx = x - fx;
        const dy = y - fy;
        if (dx < 0 || dx > 6 || dy < 0 || dy > 6) return null;
        if (dx === 0 || dx === 6 || dy === 0 || dy === 6) return "1";
        if (dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4) return "1";
        return "0";
      };
      const f = inFinder(0, 0) ?? inFinder(14, 0) ?? inFinder(0, 14);
      if (f !== null) {
        row += f;
      } else if (x === 6 || y === 6) {
        row += (x + y) % 2 === 0 ? "1" : "0";
      } else {
        row += (x * 7 + y * 13 + (x ^ y)) % 3 === 0 ? "1" : "0";
      }
    }
    rows.push(row);
  }
  return { size, cells: rows.join("") };
}

const PREVIEW_HOST_ID = "a1".repeat(32);
const PREVIEW_GUEST_ID = "b2".repeat(32);
const PREVIEW_THIS_ID = "c3".repeat(32);
const PREVIEW_QR_TEXT = "HUI1-AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGAZDINRYHI6D2";

const connectState = {
  sharing:
    connectFlag === "sharing" ||
    connectFlag === "busy" ||
    connectFlag === "window" ||
    connectFlag === "blocked" ||
    connectFlag === "windows-public" ||
    connectFlag === "split" ||
    relayFlag === "n0" ||
    relayFlag === "refused",
  name: connectFlag === "windows-public" ? "DESKTOP-FUKM5IC" : "Workstation",
  allowRemoteLoad: connectFlag === "paired" || connectFlag === "sharing" || connectFlag === "split",
  autoStopMinutes: 1440,
  keepAwake: false,
  state:
    connectFlag === "blocked" || connectFlag === "windows-public"
      ? ("blocked" as const)
      : connectFlag === "sharing" ||
          connectFlag === "busy" ||
          connectFlag === "window" ||
          connectFlag === "split" ||
          relayFlag === "n0" ||
          relayFlag === "refused"
        ? ("ready" as const)
        : ("off" as const),
  blockedReason:
    connectFlag === "blocked"
      ? ("localNetwork" as const)
      : connectFlag === "windows-public"
        ? ("publicProfile" as const)
        : undefined,
  relay:
    relayFlag === "n0"
      ? {
          kind: "n0" as const,
          region: "euc1" as const,
          url: null as string | null,
          state: "ready" as const,
          failure: null as
            | "relay_unreachable"
            | "relay_refused"
            | "relay_certificate"
            | "relay_bad_address"
            | null,
        }
      : relayFlag === "refused"
        ? {
            kind: "own" as const,
            region: null as "use1" | "usw1" | "euc1" | "aps1" | null,
            url: "https://relay.example.com" as string | null,
            state: "failed" as const,
            failure: "relay_refused" as const,
          }
        : {
            kind: "off" as "off" | "n0" | "own",
            region: null as "use1" | "usw1" | "euc1" | "aps1" | null,
            url: null as string | null,
            state: "off" as "off" | "connecting" | "ready" | "failed",
            failure: null as
              | "relay_unreachable"
              | "relay_refused"
              | "relay_certificate"
              | "relay_bad_address"
              | null,
          },
  thisId: PREVIEW_THIS_ID as string | null,
  localFreeMemoryBytes: connectFlag === "split" ? 16 * 1024 * 1024 * 1024 : null,
  devices:
    connectFlag === "paired" || connectFlag === "unreachable"
      ? [
          {
            id: PREVIEW_HOST_ID,
            name: "Desk PC",
            pairedAt: "2026-12-14T18:30:00Z",
            canUseMine: false,
            iUseTheirs: true,
            lendMemory: false,
            borrowMemory: false,
            relay: relayFlag === "n0" ? "https://euc1-1.relay.n0.iroh.link" : null,
            link:
              connectFlag === "unreachable"
                ? { state: "unreachable" as const, loading: false, busyHere: false, queue: 0 }
                : {
                    state: "connected" as const,
                    route: (relayFlag === "n0" ? "relay" : "lan") as "lan" | "direct" | "relay",
                    model: { name: "Qwen3-32B-Q4_K_M", ctx: 32768 },
                    loading: false,
                    busyHere: false,
                    queue: 0,
                    canLoad: [
                      { key: "qwen3-32b", name: "Qwen3-32B-Q4_K_M", sizeGb: 19.8 },
                      { key: "gemma-4-26b", name: "Gemma-4-26B-A4B-Q4_K_M", sizeGb: 15.2 },
                    ],
                  },
          },
        ]
      : connectFlag === "sharing" ||
          connectFlag === "busy" ||
          connectFlag === "window" ||
          connectFlag === "split"
        ? [
            {
              id: PREVIEW_GUEST_ID,
              name: "MacBook Air",
              pairedAt: "2026-12-15T09:15:00Z",
              canUseMine: true,
              iUseTheirs: connectFlag === "split",
              lendMemory: connectFlag === "split",
              borrowMemory: connectFlag === "split",
              relay: null as string | null,
              link: {
                state: "connected" as const,
                route: "lan" as const,
                loading: false,
                busyHere: false,
                queue: 0,
                ...(connectFlag === "split" ? { freeMemoryBytes: 12 * 1024 * 1024 * 1024 } : {}),
              },
            },
          ]
        : [],
  window:
    connectFlag === "window"
      ? {
          qr: previewQrMatrix(),
          text: PREVIEW_QR_TEXT,
          code: "482 193",
          expiresAt: Math.floor(Date.now() / 1000) + 300,
        }
      : undefined,
  usingNow: connectFlag === "busy" ? [{ name: "MacBook Air" }] : [],
  firstNoticeSeen: connectFlag !== null || relayFlag !== null,
  relayNoticeSeen: relayFlag === "n0" || relayFlag === "refused",
};

function connectStatusSnapshot() {
  return {
    sharing: connectState.sharing,
    name: connectState.name,
    allowRemoteLoad: connectState.allowRemoteLoad,
    autoStopMinutes: connectState.autoStopMinutes,
    keepAwake: connectState.keepAwake,
    state: connectState.blockedReason ? "blocked" : connectState.sharing ? "ready" : "off",
    ...(connectState.blockedReason ? { blockedReason: connectState.blockedReason } : {}),
    relay: { ...connectState.relay },
    thisId: connectState.thisId,
    localFreeMemoryBytes: connectState.localFreeMemoryBytes,
    devices: connectState.devices,
    ...(connectState.window ? { window: connectState.window } : {}),
    usingNow: connectState.usingNow,
    firstNoticeSeen: connectState.firstNoticeSeen,
    relayNoticeSeen: connectState.relayNoticeSeen,
  };
}

// ---- Voice (0.3.0) -----------------------------------------------------------------------------
// Voice is opened from the sidebar's Voice button, or Ctrl+J. Its records are the fixtures of
// src/components/voice/testing/fixtures.ts, in the shapes of the Voice contract.

/** Which state Voice is in. `?voice=none`: as a new user finds it, with no voice model installed.
 *  `?voice=model`: one model with built-in voices (Kokoro), no voice of the person's own, nothing
 *  made yet (`?voice=clones`: the same with Chatterbox Turbo, which clones). Without the flag: a
 *  model of each kind of voices, as the real engine has them
 *  (Kokoro: many named voices; Chatterbox Turbo: one, named "default", and cloning; Qwen3-TTS:
 *  none of its own, and cloning, never loaded yet; Soprano: one voice and no cloning), two voices
 *  the person made (`&voices=0`: none), and a clip in every state (working, done, stopped,
 *  failed). `&model=qwen3-tts-1.7b-base`: that suggested model is the preferences' default, so
 *  Voice opens on it without it ever having been loaded (else Kokoro is). `&kokoro=54`: Kokoro
 *  has its real 54 voices, as the engine lists them, for the voice picker with a long list.
 *  `&kokoro=unloaded`: Kokoro was never loaded, so its voices are not known yet (Make again
 *  keeps a clip's built-in voice by its name meanwhile); picked in the voice picker, it loads.
 *
 *  Task W2, making clips. `&clips=12`: that many finished clips in place of the four (with
 *  `&page=5` they come five a page, so *Show older* shows; the backend's page is 30, the
 *  default here too). `&prepare=hold`: a model picked or opened in the voice picker stays at
 *  "Getting this model's voices…" until the page calls `__preview.releaseVoicePrepare()`.
 *  A clip made with Create is spoken piece by piece by itself, once no older clip is being made
 *  (one clip at a time, first in first out, as the backend makes them: Task WW1); the fixture's
 *  working clip moves only when told (`__preview.stepVoiceClip(id)`, `failVoiceClip(id)`), so a
 *  clip made beside it waits until then; and `__preview.failVoiceBytes(id)` makes a clip's sound
 *  unreadable until `failVoiceBytes(null)`. `&voicedelete=stuck` (Task WW1): deleting a voice
 *  deletes it but cannot remove its recording, as the backend says it. `?firstrun=voice`: the
 *  chat's first run shows, and the file it imports is a voice model, which is refused.
 *  `&voicedownload=full`: the first Download of a suggested voice model is refused for want of
 *  disk space; the next one starts.
 *
 *  Task W3, making a voice. *Choose files* in *Make a voice* answers two recordings, one of
 *  which cannot be read ("voice-memo.ogg"); `__preview.dropFiles(paths)` drops files on the
 *  window. Reading them takes a moment and finds 74 seconds of speech (`&speech=7`: that many,
 *  for the hint under 10, or under 5 to keep Next off). A name the person already has is
 *  refused, as the backend refuses it. `&sample=fail`: the sample after Save cannot be spoken.
 *
 *  Task W5, Get models. Any search answers the fixture's results (those whose name holds the
 *  words, else all): a model that clones, one with built-in voices, one with one voice, one not
 *  tried yet, one that makes songs, a gated one, and one whose files are not read yet (its page
 *  takes a few seconds to read). `&search=limited`: Hugging Face limits requests;
 *  `&search=offline`: it cannot be reached; `&search=empty`: it finds nothing; `&search=slow`: the
 *  answer takes four seconds. The gated repository's page is refused for want of a token unless
 *  `&hftoken=1` (a token is saved), when it reads. A repository's download moves by itself, and
 *  `__preview.finishVoiceRepoDownload(repo)` finishes it. *Add a model file* answers a voice
 *  model's two files (`&addfiles=one`: the model file alone, its speech part found beside it;
 *  `&addfiles=cant`: a file with no speech part; `&addfiles=inside`: two files already in the
 *  models folder; `&addfiles=many`: three files; `&addfiles=cancel`: the chooser is closed after
 *  a moment, with no file). Task VP2: `&hftoken=wait` never tells whether a token is saved;
 *  `__preview.refuseVoiceRepo(how)` refuses every page read from then on, and
 *  `__preview.deleteVoiceModel(id)` deletes an installed model.
 *
 *  Task W4, reading aloud. A reply's Read aloud speaks each piece in a moment (`&speak=hold`: each
 *  stays at "Getting the voice ready…" until the page calls `__preview.releaseVoiceSpeak()`, or
 *  Stop reading cancels it, as the backend does; `&speak=fail`: the voice engine stops while it
 *  speaks, in its own words). With no voice model installed (`?voice=none`) it is refused as the
 *  backend refuses it. `&readaloud=1`: *Read replies aloud* is on, so a reply is read as it is
 *  written (with `?hold=1` it stays being written). `&voiceengine=processor`: the voice engine
 *  runs on the processor while Studio is working, so its note shows. */
const voiceQuery = new URLSearchParams(location.search);
const voiceFlag = voiceQuery.get("voice");
/** `?firstrun=voice` (Task WW1): the chat's first run, whose file is a voice model. */
const firstRunFlag = voiceQuery.get("firstrun");
/** Kokoro's voices as the real engine lists them (`&kokoro=54`). */
const KOKORO_VOICES = [
  "af_alloy", "af_aoede", "af_bella", "af_heart", "af_jessica", "af_kore", "af_nicole", "af_nova", "af_river", "af_sarah",
  "af_sky", "am_adam", "am_echo", "am_eric", "am_fenrir", "am_liam", "am_michael", "am_onyx", "am_puck", "am_santa",
  "bf_alice", "bf_emma", "bf_isabella", "bf_lily", "bm_daniel", "bm_fable", "bm_george", "bm_lewis", "jf_alpha",
  "jf_gongitsune", "jf_nezumi", "jf_tebukuro", "jm_kumo", "zf_xiaobei", "zf_xiaoni", "zf_xiaoxiao", "zf_xiaoyi", "zm_yunjian",
  "zm_yunxi", "zm_yunxia", "zm_yunyang", "ef_dora", "em_alex", "em_santa", "ff_siwis", "hf_alpha", "hf_beta", "hm_omega",
  "hm_psi", "if_sara", "im_nicola", "pf_dora", "pm_alex", "pm_santa",
];
const kokoroFlag = voiceQuery.get("kokoro");
/** Kokoro once loaded: the fixture's seven voices, or its real 54. */
const KOKORO_LOADED: VoiceModel = kokoroFlag === "54" ? { ...KOKORO, voices: KOKORO_VOICES } : KOKORO;
/** Kokoro as installed: loaded, or never loaded yet (`&kokoro=unloaded`). */
const kokoroInstalled: VoiceModel = kokoroFlag === "unloaded" ? { ...KOKORO, voices: null, defaultVoice: null } : KOKORO_LOADED;
const voiceInstalled: VoiceModel[] =
  voiceFlag === "none"
    ? []
    : voiceFlag === "model"
      ? [kokoroInstalled]
      : voiceFlag === "clones"
        ? [CHATTERBOX]
        : [kokoroInstalled, CHATTERBOX, QWEN, SOPRANO];
/** Each model as it is once loaded: its own voices are known then. */
const VOICE_LOADED: VoiceModel[] = [KOKORO_LOADED, CHATTERBOX, QWEN_READY, SOPRANO];
/** How many clips `voice_clips` answers at a time: 30, as the backend's. */
const voicePage = Math.max(1, Number(voiceQuery.get("page")) || 30);

/** `count` finished clips, the newest first, each a minute older than the one before. */
function manyClips(count: number): VoiceClip[] {
  const lines = [
    "Good morning. Here is the news for today.",
    "Chapter one. The house stood at the end of the lane.",
    "Welcome back to the show.",
    "Thank you for calling. Please stay on the line.",
    "Once upon a time, in a village by the sea, there lived a clockmaker.",
    "The next train to the coast leaves from platform four.",
    "Remember to drink some water.",
  ];
  const voices = ["af_heart", "bm_george", "af_bella", "am_adam"];
  return Array.from({ length: count }, (_, i) => {
    const text = lines[i % lines.length]!;
    return {
      id: `clip-many-${String(count - i).padStart(3, "0")}`,
      seq: 2,
      text,
      firstLine: text,
      modelId: KOKORO.id,
      modelName: KOKORO.name,
      voiceLabel: voices[i % voices.length]!,
      state: "done",
      piecesDone: 2,
      piecesTotal: 2,
      seconds: 3.4 + (i % 5) * 2.3,
      error: null,
      notes: [],
      createdAt: new Date(Date.UTC(2026, 10, 30, 9, 30) - i * 60_000).toISOString(),
    };
  });
}

const voiceClipCount = Number(voiceQuery.get("clips")) || 0;
const voice = {
  installed: voiceInstalled,
  voices: (voiceFlag || voiceQuery.get("voices") === "0" ? [] : VOICES.map((v) => ({ ...v }))) as Voice[],
  clips: (voiceFlag ? [] : voiceClipCount > 0 ? manyClips(voiceClipCount) : VOICE_CLIPS.map((c) => ({ ...c }))) as VoiceClip[],
  prefs: {
    ...VOICE_PREFS,
    defaultModelId: voiceInstalled.find((m) => m.id === `catalog:${voiceQuery.get("model")}`)?.id ?? voiceInstalled[0]?.id ?? null,
    readAloud: voiceQuery.get("readaloud") === "1",
  } as VoicePrefs,
  engine: (voiceQuery.get("voiceengine") === "processor"
    ? { state: "ready", modelId: voiceInstalled[0]?.id ?? null, onProcessor: true, note: "studioWorking", error: null, behindClip: false }
    : { ...VOICE_ENGINE }) as VoiceEngineStatus,
  /** The download group of each suggested model that downloads, by catalog id. */
  downloading: {} as Record<string, string>,
  made: 0,
  /** The clips whose sound cannot be read (`failVoiceBytes`). */
  unreadable: new Set<string>(),
  /** What lets a held `voice_model_prepare` answer (`&prepare=hold`). */
  releasePrepare: [] as (() => void)[],
  /** The pieces read aloud that `&speak=hold` holds: what lets each answer, or cancels it. */
  heldSpeak: [] as { requestId: string; go: () => void; cancel: () => void }[],
  /** How `voice_repo` refuses every read from now on (`refuseVoiceRepo`); `null` reads. */
  repoRefused: null as "offline" | "token" | "terms" | null,
  /** Whether `&voicedownload=full` refused its one download already. */
  refusedOnce: false,
};

/** What the engine says when it stops under a clip. */
const VOICE_ENGINE_STOPPED = {
  code: "voice_engine_failed",
  message: "The voice engine stopped while it was speaking.",
  nextStep: "Make it again. If it keeps happening, try a smaller model.",
  details: "llama-server exited with status 1",
};

/** What the engine says when it stops under a piece read aloud (or a sample): read aloud's own
 *  next step, as the backend gives it (errors.rs `for_read_aloud`). */
const VOICE_READ_STOPPED = {
  ...VOICE_ENGINE_STOPPED,
  nextStep: "Try again. If it keeps happening, try a smaller model.",
};

/** What the backend says to a piece read aloud with no voice model, and to one cancelled, in its
 *  words (errors.rs `no_model`, `cancelled`; Task WW1). */
const VOICE_NO_MODEL = {
  code: "voice_no_model",
  message: "There is no voice model to speak with.",
  nextStep: "Get a voice model in Voice, or pick another one.",
  details: "the voice model is not installed",
};
const VOICE_CANCELLED = {
  code: "voice_cancelled",
  message: "Speaking was stopped.",
  nextStep: "Start it again when you want it.",
  details: "the request was cancelled",
};

/** A suggested model as it is once installed: never loaded, so its voices are not known yet. */
function voiceModelOf(entry: SuggestedVoiceModel): VoiceModel {
  const id = `catalog:${entry.catalogId}`;
  const loaded = VOICE_LOADED.find((m) => m.id === id);
  return {
    ...(loaded ?? {
      id,
      name: entry.name,
      family: entry.familyName.toLowerCase(),
      familyName: entry.familyName,
      clones: entry.clones,
      tried: true,
      languages: ["en"],
      sizeBytes: entry.sizeBytes,
      source: "catalog",
    }),
    voices: null,
    defaultVoice: null,
  };
}

/** What `voice_models` answers: the installed models, and each suggested one with whether it
 *  is installed or downloading. */
function voiceModels(): VoiceModels {
  return {
    installed: voice.installed,
    suggested: SUGGESTED.map((entry) => ({
      ...entry,
      installedId: voice.installed.find((m) => m.id === `catalog:${entry.catalogId}`)?.id ?? null,
      downloadGroup: voice.downloading[entry.catalogId] ?? null,
    })),
  };
}

/** A suggested model's download finished, as the download manager and Voice would say it: the
 *  group is done, the model is installed, and `voice-models-changed` follows. Called from the
 *  page (`window.__preview.finishVoiceDownload("kokoro-82m")`) to show a card's "Ready". */
function finishVoiceDownload(catalogId: string) {
  const entry = SUGGESTED.find((s) => s.catalogId === catalogId);
  const groupId = voice.downloading[catalogId];
  if (!entry || !groupId) return;
  delete voice.downloading[catalogId];
  const model = voiceModelOf(entry);
  voice.installed = [...voice.installed.filter((m) => m.id !== model.id), model];
  state.downloads = state.downloads.map((g) => (g.id === groupId ? { ...g, status: "done", bytesDone: g.bytesTotal, bytesPerSecond: null } : g));
  const done = state.downloads.find((g) => g.id === groupId);
  if (done) void emit("download-progress", done);
  void emit("voice-models-changed", null);
}

/** A short WAV (16-bit mono, 24 kHz): a soft tone that rises and falls, `seconds` long (at most
 *  30), standing in for speech. */
function wavBytes(seconds: number): ArrayBuffer {
  const rate = 24_000;
  const samples = Math.round(Math.max(0.2, Math.min(seconds, 30)) * rate);
  const bytes = new ArrayBuffer(44 + samples * 2);
  const view = new DataView(bytes);
  const tag = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  tag(0, "RIFF");
  view.setUint32(4, 36 + samples * 2, true);
  tag(8, "WAVE");
  tag(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  tag(36, "data");
  view.setUint32(40, samples * 2, true);
  for (let i = 0; i < samples; i++) {
    const t = i / rate;
    const loud = 0.2 * (0.55 + 0.45 * Math.sin(2 * Math.PI * 2.5 * t));
    const pitch = 170 + 35 * Math.sin(2 * Math.PI * 0.6 * t);
    view.setInt16(44 + i * 2, Math.round(32767 * loud * Math.sin(2 * Math.PI * pitch * t)), true);
  }
  return bytes;
}

/** How a clip names the voice it was asked for. */
function voiceLabelOf(choice: VoiceChoice, model: VoiceModel | undefined): string {
  if (choice.kind === "own") return voice.voices.find((v) => v.id === choice.voiceId)?.name ?? "voice deleted";
  if (choice.kind === "builtIn") return choice.name;
  return model?.defaultVoice ?? model?.name ?? "voice deleted";
}

/** One more piece of working clip `id` is made, as the backend would say it (`voice-clip`): the
 *  last piece finishes the clip. Returns whether it is still being spoken. Called from the page
 *  (`window.__preview.stepVoiceClip("clip-4")`) to move a clip's progress. */
function stepVoiceClip(id: string): boolean {
  const clip = voice.clips.find((c) => c.id === id);
  if (!clip || clip.state !== "working") return false;
  const piecesDone = clip.piecesDone + 1;
  const next: VoiceClip = {
    ...clip,
    seq: clip.seq + 1,
    piecesDone,
    seconds: Math.round((clip.seconds + 2.4) * 10) / 10,
    state: piecesDone >= clip.piecesTotal ? "done" : "working",
  };
  voice.clips = voice.clips.map((c) => (c.id === id ? next : c));
  void emit("voice-clip", next);
  return next.state === "working";
}

/** Working clip `id` fails with the engine's words; the pieces made are kept
 *  (`window.__preview.failVoiceClip("clip-4")`). */
function failVoiceClip(id: string) {
  const clip = voice.clips.find((c) => c.id === id);
  if (!clip || clip.state !== "working") return;
  const failed: VoiceClip = { ...clip, seq: clip.seq + 1, state: "failed", error: VOICE_ENGINE_STOPPED };
  voice.clips = voice.clips.map((c) => (c.id === id ? failed : c));
  void emit("voice-clip", failed);
}

/** A new clip spoken piece by piece, one `voice-clip` event each, until it is done or stopped:
 *  the engine starts first when it was at rest. */
function speakClip(id: string, modelId: string | null) {
  // One clip at a time, first in first out, as the backend makes them (Task WW1): while an
  // older clip is still being made (the fixture's working clip moves only when told), this one
  // waits its turn with nothing done.
  const step = () => {
    if (olderWorking(id)) {
      setTimeout(step, 700);
      return;
    }
    if (stepVoiceClip(id)) setTimeout(step, 700);
  };
  if (voice.engine.state === "ready" && voice.engine.modelId === modelId) {
    setTimeout(step, 700);
    return;
  }
  voice.engine = { state: "starting", modelId, onProcessor: false, note: null, error: null, behindClip: false };
  void emit("voice-engine", voice.engine);
  setTimeout(() => {
    voice.engine = { state: "ready", modelId, onProcessor: false, note: null, error: null, behindClip: false };
    void emit("voice-engine", voice.engine);
    setTimeout(step, 700);
  }, 1200);
}

/** Whether a clip older than `id` is still being made, so `id` waits behind it. */
function olderWorking(id: string): boolean {
  const clip = voice.clips.find((c) => c.id === id);
  if (!clip) return false;
  return voice.clips.some((c) => c.id !== id && c.state === "working" && c.createdAt < clip.createdAt);
}

/** The backend's note for each line of `text` that starts with a name that is no voice of the
 *  person's ("Bob: Hello." -> "No voice called 'Bob'"), for a model that clones. */
function unknownNames(text: string, model: VoiceModel | undefined): string[] {
  if (!model?.clones || voice.voices.length === 0) return [];
  const known = new Set(voice.voices.map((v) => v.name.toLowerCase()));
  const names = [...text.matchAll(/^[^\S\n]*([A-Za-z][\w' -]{0,39}):/gm)].map((m) => m[1]!.trim());
  return [...new Set(names.filter((n) => !known.has(n.toLowerCase())))].map((n) => `No voice called '${n}'`);
}

/** Hugging Face results for voice models: the fixture's (src/components/voice/testing/fixtures.ts). */
const VOICE_SEARCH: VoiceSearchResult[] = VOICE_RESULTS;

/** What Hugging Face says when it refuses or cannot be reached, in the backend's words (hub.rs
 *  `hf_error`, with models/src/hf.rs's details). */
const HF_ERRORS = {
  limited: { code: "hf_rate_limited", message: "Hugging Face is limiting requests from this network.", nextStep: "Wait a minute, then try again.", details: "Hugging Face is rate-limiting requests; try again in 60 seconds" },
  offline: { code: "network", message: "Hugging Face could not be reached.", nextStep: "Check your connection. Everything else in the app works offline.", details: "could not reach Hugging Face: dns error: failed to lookup address information" },
  token: { code: "hf_needs_token", message: "This model is gated.", nextStep: "Add a Hugging Face token in Settings → Hugging Face.", details: "this model is gated; add a Hugging Face token in Settings" },
  terms: { code: "hf_needs_terms", message: "You have not accepted this model's terms.", nextStep: "Open the model page on Hugging Face and accept its terms.", details: "this model is gated; open its page on Hugging Face and accept its terms" },
};

/** A repository's page: the fixture's for Chatterbox Turbo; for the others, pairs named after
 *  the repository (one for Soprano, a pair that may not fit for ZONOS3), none for one that
 *  cannot run. */
function voiceRepoFor(repo: string): VoiceRepoDetail {
  const page = voiceRepoPage(repo);
  // Each pair names the model installed from exactly it (Task WW1), as the backend's do.
  return {
    ...page,
    pairs: page.pairs.map((p) => {
      const id = voicePairModelId(repo, p.backbone, p.mmproj);
      return { ...p, installedId: voice.installed.some((m) => m.id === id) ? id : null };
    }),
  };
}

/** The installed model's id a repository's pair becomes: "repo:" and 16 hex made from the
 *  repository and the two files, so each pair has its own, as the backend's `repo_model_id`. */
function voicePairModelId(repo: string, backbone: string, mmproj: string): string {
  let a = 0x811c9dc5;
  let b = 0x01000193;
  for (const c of `${repo.toLowerCase()}\n${backbone}\n${mmproj}`) {
    a = Math.imul(a ^ c.charCodeAt(0), 0x01000193) >>> 0;
    b = Math.imul(b ^ c.charCodeAt(0), 0x5bd1e995) >>> 0;
  }
  return `repo:${a.toString(16).padStart(8, "0")}${b.toString(16).padStart(8, "0")}`;
}

/** A repository's page before the installed models are named on its pairs. */
function voiceRepoPage(repo: string): VoiceRepoDetail {
  if (repo === voiceRepoDetail().repo) return voiceRepoDetail();
  const hit = VOICE_SEARCH.find((r) => r.repo === repo);
  const name = repo.split("/").pop()?.replace(/-GGUF$/, "") ?? repo;
  // A repository not read before (and the gated one, once a token is saved) reads as one not tried;
  // with `&unread=1`, the one whose files were not read yet comes back with its files still not
  // read, as when Hugging Face limits file reads (Task WW3).
  const notRead = { kind: "cantRun" as const, reason: "notRead" as const, projector: null };
  const unread = voiceQuery.get("unread") === "1" && hit !== undefined && hit.verdict === null && !hit.gated;
  const verdict = unread ? notRead : (hit?.verdict ?? (hit ? { kind: "works" as const, family: "orpheus", familyName: "Orpheus", clones: false, tried: false } : notRead));
  const pair = (label: string, sizeBytes: number, fit: VoiceRepoDetail["pairs"][number]["fit"]) => ({
    backbone: `${name}-${label}.gguf`,
    mmproj: `mmproj-${name}-F16.gguf`,
    sizeBytes,
    label,
    fit,
    installedId: null,
  });
  const pairs =
    verdict.kind !== "works"
      ? []
      : repo.includes("Soprano")
        ? [pair("Q8_0", 96_000_000, "comfortable")]
        : repo.includes("ZONOS3")
          ? [pair("Q4_K_M", 2_900_000_000, "tight"), pair("Q8_0", 5_400_000_000, "tooBig")]
          : [pair("Q4_K_M", 1_180_000_000, "comfortable"), pair("Q8_0", 2_240_000_000, "tight")];
  return {
    repo,
    revision: "0123456789abcdef0123456789abcdef01234567",
    verdict,
    pairs,
    chosen: pairs.length > 0 ? 0 : null,
    licence: hit?.licence ? APACHE : null,
    gated: hit?.gated ?? false,
  };
}

/** The download of each repository that downloads, as it moves (by itself, a tenth a second). */
const voiceRepoDownloads: Record<string, ReturnType<typeof setInterval>> = {};

/** A repository's download finished: the group is done, the model it makes is installed, and
 *  `voice-models-changed` follows. Called as the download reaches its end, or from the page
 *  (`window.__preview.finishVoiceRepoDownload("ggml-org/chatterbox-turbo-GGUF")`). */
function finishVoiceRepoDownload(repo: string) {
  clearInterval(voiceRepoDownloads[repo]);
  delete voiceRepoDownloads[repo];
  const groupId = `voice-group-${repo}`;
  const group = state.downloads.find((g) => g.id === groupId) as (ReturnType<typeof voiceDownload> & { voiceModelId?: string }) | undefined;
  if (!group) return;
  const name = repo.split("/").pop()?.replace(/-GGUF$/, "") ?? repo;
  const model: VoiceModel = { ...CHATTERBOX, id: group.voiceModelId ?? "repo:0123456789abcdef", name, voices: null, defaultVoice: null, source: "search" };
  voice.installed = [...voice.installed.filter((m) => m.id !== model.id), model];
  state.downloads = state.downloads.map((g) => (g.id === groupId ? { ...g, status: "done", bytesDone: g.bytesTotal, bytesPerSecond: null } : g));
  const done = state.downloads.find((g) => g.id === groupId);
  if (done) void emit("download-progress", done);
  void emit("voice-models-changed", null);
}

/** The files *Add a model file* answers (`&addfiles=`), as the app's file chooser would. */
function voiceFilesChosen(): string[] {
  const { backbone, mmproj } = voiceInspection();
  switch (voiceQuery.get("addfiles")) {
    case "one":
    case "cant":
      return [backbone!];
    case "inside":
      return ["/home/me/models/voice/Kokoro-82M-F32.gguf", "/home/me/models/voice/mmproj-Kokoro-82M-F16.gguf"];
    case "many":
      return [backbone!, mmproj!, "/home/me/Downloads/kokoro/voices.gguf"];
    default:
      return [backbone!, mmproj!];
  }
}

// [0.5.0 D5.1] Settings → Local models → Backend downloads: the CUDA and ROCm packs, both offered
// and nothing downloaded yet, as a PC with an NVIDIA card and an RX 9000 card lists them
// (llama.lock.json has the titles, requirements, licences and sizes).
const PACK_OFFERS: PackInfo[] = [
  {
    id: "cuda",
    title: "NVIDIA CUDA 13",
    backend: "cuda",
    requirements: "NVIDIA RTX 30 series or newer, driver 580 or newer. RTX 20 and GTX 16 cards may need driver 620 or newer.",
    licenseName: "NVIDIA CUDA Toolkit End User License Agreement (runtime libraries); llama.cpp MIT",
    licenseUrl: "https://docs.nvidia.com/cuda/eula/index.html",
    downloadBytes: 653_269_378,
    state: "notInstalled",
    bytesDone: 0,
    olderBytes: 0,
    available: true,
    reason: null,
  },
  {
    id: "rocm",
    title: "AMD ROCm (RX 9000 series)",
    backend: "rocm",
    requirements: "AMD Radeon RX 9000 series (gfx1200/gfx1201) on Windows 11 25H2 with a current Adrenalin driver",
    licenseName: "llama.cpp MIT; ROCm components MIT, BSD-2-Clause, Apache-2.0 with LLVM exception, NCSA",
    licenseUrl: "https://rocm.docs.amd.com/en/latest/about/license.html",
    downloadBytes: 697_776_569,
    state: "notInstalled",
    bytesDone: 0,
    olderBytes: 0,
    available: true,
    reason: null,
  },
];

const unhandled = new Set<string>();

function matches(run: Run, filter: RunsFilter): boolean {
  const text = filter.text?.trim().toLowerCase() ?? "";
  return (
    (!filter.kind || run.kind === filter.kind) &&
    (!filter.model || run.model === filter.model) &&
    (filter.since == null || run.createdAt >= filter.since) &&
    (filter.until == null || run.createdAt < filter.until) &&
    (!filter.starred || run.outputs.some((o) => o.starred)) &&
    (text === "" || run.prompt.toLowerCase().includes(text))
  );
}

function outputById(id: string) {
  for (const run of [...state.runs, ...state.live]) {
    const output = run.outputs.find((o) => o.id === id);
    if (output) return { run, output };
  }
  return null;
}

// ---- speaking instead of typing (0.4.0, roadmap B2) ---------------------------------------

/** `?dictate=none`: the speech model is not on this computer yet (a press says where to get it,
 *  and Voice → Get models offers it). `?dictate=quiet`: every recording is heard as silence, in
 *  the backend's words. `?dictate=nooffer`: the catalog offers no speech model. No flag: it is
 *  installed, and every recording or audio file turns into the same sentence after a moment. */
const dictateQuery = new URLSearchParams(location.search);
const dictateFlag = dictateQuery.get("dictate");
const DICTATE_OFFER = {
  catalogId: "qwen3-asr-0.6b-q8",
  name: "Qwen3-ASR 0.6B",
  why: "Turns your speech into text, in many languages",
  languagesNote: "30 languages, English and Chinese among them",
  sizeBytes: 804749536 + 214392544,
  repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
  licence: APACHE,
};
const dictate = {
  installed: dictateFlag !== "none" && dictateFlag !== "nooffer",
  group: null as string | null,
};
/** The backend's words (src-tauri/src/dictate/errors.rs). */
const DICTATE_ERRORS = {
  noModel: {
    code: "dictate_no_model",
    message: "To type with your voice, get the free speech model first.",
    nextStep: "Open Voice → Get models and download the speech model. It is a one-time download.",
    details: "",
  },
  nothingHeard: {
    code: "dictate_nothing_heard",
    message: "I couldn't hear any words.",
    nextStep: "Try again, a little closer to the microphone.",
    details: "",
  },
};

/** The speech model's download finished (`window.__preview.finishDictateDownload()`). */
function finishDictateDownload() {
  const groupId = dictate.group;
  if (!groupId) return;
  dictate.group = null;
  dictate.installed = true;
  state.downloads = state.downloads.map((g) => (g.id === groupId ? { ...g, status: "done", bytesDone: g.bytesTotal, bytesPerSecond: null } : g));
  const done = state.downloads.find((g) => g.id === groupId);
  if (done) void emit("download-progress", done);
}

// ---- Settings → Browser: the browser downloaded for the agent (0.5.0 E8.3) ----------------------
// `?browser=old` (the default): the browser downloaded for the agent is older than the one this
// app comes with (150.0.0.0 against 157.0.8103.50), so the page says it is out of date and offers
// *Download the new version*. `?browser=current`: the build the app comes with is installed, so the
// page says nothing about it. `?browser=none`: nothing is downloaded and no browser is found (the
// first download's offer). A download moves by itself, in about a second, then the new build is
// installed and the old one is gone (as the backend leaves it when no browser runs);
// `&browserdownload=hold` stops it at 40% until the page calls `__preview.finishBrowserDownload()`
// (or presses Stop).
const browserQuery = new URLSearchParams(location.search);
const BROWSER_PINNED = "157.0.8103.50";
const BROWSER_OLD = "150.0.0.0";
const BROWSER_BYTES = 196_583_703;
const browserFlag = browserQuery.get("browser");
const agentBrowser = {
  installed: (browserFlag === "none" ? null : browserFlag === "current" ? BROWSER_PINNED : BROWSER_OLD) as string | null,
  downloading: false,
  /** Stop was pressed while the download moved. */
  stopped: false,
  /** What lets a held download go on (`&browserdownload=hold`). */
  release: null as (() => void) | null,
  settings: { path: null as string | null, loopbackPort: false, allowPrivateNetworks: false, strictSites: [] as string[] },
};

/** `browser_status` as the backend answers it on a Mac: while a newer build downloads over an older
 *  one, the status still says "installed" with the older version (`own_status`, browser_cmd.rs). */
function browserStatus() {
  const version = agentBrowser.installed;
  return {
    settings: agentBrowser.settings,
    found: version
      ? `/Users/me/Library/Application Support/io.github.sugarhappy8.harnessui/agent-browser/${version}/chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing`
      : null,
    kind: version ? "The agent's own browser (Chrome for Testing)" : null,
    unavailable: version
      ? null
      : "The browser tool needs Chrome, Edge, Brave, Vivaldi or Chromium, and none was found. Install Google Chrome or Microsoft Edge, or download a browser for the agent in Settings → Browser.",
    running: false,
    own: {
      offered: true,
      state: version ? "installed" : agentBrowser.downloading ? "downloading" : "notInstalled",
      version,
      pinnedVersion: BROWSER_PINNED,
      downloadBytes: BROWSER_BYTES,
      bytesDone: 0,
      inUse: version !== null,
    },
  };
}

/** The browser's download, in the steps the backend sends (`agent-browser-progress`): the bytes, then
 *  "Checking and unpacking…", then finished with the new build installed. */
async function downloadAgentBrowser() {
  if (agentBrowser.downloading) return;
  agentBrowser.downloading = true;
  agentBrowser.stopped = false;
  const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
  const send = (done: number, unpacking: boolean, finished: boolean) =>
    emit("agent-browser-progress", { done, total: BROWSER_BYTES, unpacking, finished, error: null });
  for (const share of [0.15, 0.4, 0.7]) {
    if (agentBrowser.stopped) break;
    await send(Math.round(BROWSER_BYTES * share), false, false);
    if (share === 0.4 && browserQuery.get("browserdownload") === "hold") {
      await new Promise<void>((resolve) => {
        agentBrowser.release = resolve;
      });
    }
    await sleep(250);
  }
  if (!agentBrowser.stopped) {
    await send(BROWSER_BYTES, true, false);
    await sleep(400);
    agentBrowser.installed = BROWSER_PINNED;
  }
  agentBrowser.downloading = false;
  await send(0, false, true);
}

/** Stop, or the page letting a held download go on. */
function releaseBrowserDownload(stop: boolean) {
  if (stop) agentBrowser.stopped = true;
  agentBrowser.release?.();
  agentBrowser.release = null;
}

async function handle(cmd: string, args: Args): Promise<unknown> {
  // IPC payloads are untyped here; each case reads the arguments api.ts sends.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const a = (args ?? {}) as Record<string, any>;
  switch (cmd) {
    // ---- Studio ----------------------------------------------------------------------------
    case "studio_models":
    case "studio_refresh_models":
      return { endpoints: state.endpoints };
    case "studio_model_price": {
      const model = ENDPOINTS[0]!.models.find((m) => m.id === a.model)!;
      return priced(model);
    }
    case "studio_estimate":
      return estimateFor(a.req);
    case "studio_preview":
      return a.req?.target === "thisComputer"
        ? { method: "run", url: "sd-cli", host: "", body: { args: ["--diffusion-model", "flux-2-klein-4b-Q4_0.gguf", "--steps", "4"] } }
        : { method: "POST", url: "https://openrouter.ai/api/v1/images", host: "openrouter.ai", body: { model: a.req?.model, prompt: a.req?.prompt } };
    case "studio_runs": {
      const filter = (a.filter ?? {}) as RunsFilter;
      const runs = state.runs.filter((r) => matches(r, filter)).sort((x, y) => y.createdAt - x.createdAt);
      return { runs: runs.slice(0, a.limit ?? 60), next: null };
    }
    case "studio_live":
      return state.live;
    case "studio_output_bytes": {
      const found = outputById(a.outputId);
      const scene = found ? (SCENE_OF_RUN[found.run.id] ?? "coast") : "coast";
      const w = found?.output.width ?? 1024;
      const h = found?.output.height ?? 1024;
      return a.thumb
        ? pictureBytes(a.outputId, scene, Math.round((384 * w) / Math.max(w, h)), Math.round((384 * h) / Math.max(w, h)), "image/jpeg")
        : pictureBytes(a.outputId, scene, w, h, "image/png");
    }
    case "studio_ref_bytes":
      return pictureBytes(String(a.sha256), "teapot", 256, 256, "image/png");
    case "studio_usage":
      return empty ? { ...USAGE, spentTodayUsd: 0, bytes: 0, pictures: 0, videos: 0 } : USAGE;
    case "studio_get_prefs":
      return state.prefs;
    case "studio_set_prefs":
      state.prefs = { ...state.prefs, ...(a.patch ?? {}) };
      return state.prefs;
    case "studio_star": {
      const found = outputById(a.outputId);
      if (found) found.output.starred = Boolean(a.starred);
      return found?.output ?? null;
    }
    case "studio_engine_status":
      return state.local.engine;
    // [1.1.0 V8] Cancel ends the download with no error: what was fetched stays.
    case "studio_engine_download": {
      const e = state.local.engine;
      state.local = { ...state.local, engine: { ...e, state: "downloading", bytesDone: e.bytesDone ?? 0 } };
      return null;
    }
    case "studio_engine_cancel": {
      const e = state.local.engine;
      if (e.state !== "downloading") return null;
      const done = e.bytesDone ?? 0;
      state.local = {
        ...state.local,
        engine: { ...e, state: done > 0 ? "partial" : "notInstalled", bytesDone: done > 0 ? done : null },
      };
      void emit("studio-engine-progress", { done, total: e.downloadBytes, unpacking: false, finished: true, error: null });
      return null;
    }
    case "studio_local_models":
      return { ...state.local, noticeAccepted: state.prefs.localNoticeAcceptedAt !== null };
    case "this_computer":
      return state.local.hardware;
    case "studio_local_search":
      await new Promise((r) => setTimeout(r, 150));
      if (real) return realFiles[`${REAL}search.json`];
      return searchFor((a.filter ?? "pictures") as SearchFilter);
    case "studio_local_repo":
      await new Promise((r) => setTimeout(r, 150));
      if (real && realRepo(String(a.repo))) return realRepo(String(a.repo));
      return repoFor(String(a.repo));
    case "studio_setup_plan": {
      const searched = (a.source as { search?: { repo: string; file: string } } | undefined)?.search;
      const r = real && searched ? realRepo(searched.repo) : undefined;
      if (r) return (r.files.find((f) => f.file === searched!.file) ?? r.files[0])?.plan ?? null;
      return planFor(state.local.installed, a.source, a.choice ?? null);
    }
    case "studio_import_inspect": {
      const path = String(a.path);
      const name = path.split("/").pop() ?? path;
      const isLora = /lora/i.test(name);
      return {
        path,
        name,
        sizeBytes: isLora ? 170_000_000 : 6_938_078_334,
        label: isLora
          ? { lora: { base: "sdxl" } }
          : { works: { version: "sdxl", recipe: "sdxl-checkpoint", kind: "picture", part: null, parameters: 3.5e9, folder: false } },
        plan: isLora ? null : planFor(state.local.installed, { disk: { path } }, null),
        lastMode: state.prefs.lastImportMode ?? "copy",
        insideModels: false,
        byHandRecipes: [],
      };
    }
    case "studio_import_model":
      state.prefs = { ...state.prefs, lastImportMode: a.mode };
      return { genModelId: "local:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd", downloadGroup: null };
    case "studio_model_files":
      return filesOf(state.local.installed, String(a.genModelId));
    case "studio_set_model_files":
      return { files: filesOf(state.local.installed, String(a.genModelId), a.choice?.recipe ?? null), downloadGroup: null };
    case "studio_loras":
      return state.local.loras;
    case "studio_lora_download": {
      const lora: Lora = {
        id: `hf:${a.repo}:${a.file}`,
        name: String(a.file).replace(/\.safetensors$/, ""),
        base: "sdxl",
        format: "kohya",
        sizeBytes: 170_000_000,
        source: "search",
        repo: String(a.repo),
        missing: false,
      };
      state.local = { ...state.local, loras: [lora, ...state.local.loras] };
      return "group-lora-1";
    }
    case "studio_lora_import": {
      const path = String(a.path);
      const lora: Lora = {
        id: "local:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        name: (path.split("/").pop() ?? path).replace(/\.safetensors$/, ""),
        base: "sdxl",
        format: "kohya",
        sizeBytes: 170_000_000,
        source: "import",
        repo: null,
        missing: false,
      };
      state.local = { ...state.local, loras: [lora, ...state.local.loras] };
      return lora;
    }
    case "studio_lora_delete":
      state.local = { ...state.local, loras: state.local.loras.filter((l) => l.id !== a.id) };
      return null;
    case "studio_add_media_ref":
    case "studio_media_ref_from_output":
      return {
        sha256: "b".repeat(64),
        mime: "video/webm",
        sizeBytes: 420_000,
        role: null,
      };
    case "studio_remix_list_projects":
      return remixProjects;
    case "studio_remix_create_project": {
      const created = {
        project: {
          id: `remix-${Date.now()}`,
          name: String(a.name || "Untitled Film"),
          visualBible: String(a.visualBible || ""),
          aspectRatio: String(a.aspectRatio || "16:9"),
          createdAt: Date.now(),
          updatedAt: Date.now(),
        },
        ingredients: [],
        clips: [],
      };
      remixProjects = [created, ...remixProjects];
      return created;
    }
    case "studio_remix_update_project": {
      const target = remixProjects.find((p) => p.project.id === a.id);
      if (!target) throw new Error("not found");
      if (a.name != null) target.project.name = String(a.name);
      if (a.visualBible != null) target.project.visualBible = String(a.visualBible);
      if (a.aspectRatio != null) target.project.aspectRatio = String(a.aspectRatio);
      target.project.updatedAt = Date.now();
      return { ...target.project };
    }
    case "studio_remix_delete_project":
      remixProjects = remixProjects.filter((p) => p.project.id !== a.id);
      return null;
    case "studio_remix_add_ingredient": {
      const target = remixProjects.find((p) => p.project.id === a.projectId);
      if (!target) throw new Error("not found");
      const ing = {
        id: `ing-${Date.now()}`,
        projectId: String(a.projectId),
        kind: a.kind,
        role: a.role,
        name: String(a.name),
        refSha256: String(a.refSha256),
        mime: String(a.mime),
        outputId: a.outputId ?? null,
        createdAt: Date.now(),
      };
      target.ingredients = [...target.ingredients, ing];
      return ing;
    }
    // [1.1.0 V8] Rename and role change: a new object, as a reply over IPC is.
    case "studio_remix_update_ingredient": {
      for (const p of remixProjects) {
        const at = p.ingredients.findIndex((i) => i.id === a.id);
        const old = p.ingredients[at];
        if (!old) continue;
        const next = { ...old, name: a.name != null ? String(a.name) : old.name, role: a.role != null ? String(a.role) : old.role };
        p.ingredients = p.ingredients.map((i, n) => (n === at ? next : i));
        return { ...next };
      }
      throw new Error("not found");
    }
    case "studio_remix_delete_ingredient":
      for (const p of remixProjects) {
        p.ingredients = p.ingredients.filter((i) => i.id !== a.id);
      }
      return null;
    case "studio_remix_add_clip": {
      const target = remixProjects.find((p) => p.project.id === a.projectId);
      if (!target) throw new Error("not found");
      const clip = {
        id: `clip-${Date.now()}`,
        projectId: String(a.projectId),
        position: target.clips.length,
        runId: a.runId ?? null,
        outputId: String(a.outputId),
        label: String(a.label || `Shot ${target.clips.length + 1}`),
        trimStartMs: Number(a.trimStartMs ?? 0),
        trimEndMs: a.trimEndMs ?? null,
        muted: Boolean(a.muted ?? false),
        notes: String(a.notes || ""),
        createdAt: Date.now(),
      };
      target.clips = [...target.clips, clip];
      return clip;
    }
    case "studio_remix_update_clip": {
      for (const p of remixProjects) {
        const clip = p.clips.find((c) => c.id === a.id);
        if (clip) {
          Object.assign(clip, a.patch ?? {});
          return { ...clip };
        }
      }
      throw new Error("not found");
    }
    case "studio_remix_reorder_clips": {
      const target = remixProjects.find((p) => p.project.id === a.projectId);
      if (!target) throw new Error("not found");
      const order = (a.clipIds as string[]) ?? [];
      target.clips.sort((x, y) => order.indexOf(x.id) - order.indexOf(y.id));
      target.clips.forEach((c, idx) => {
        c.position = idx;
      });
      return [...target.clips];
    }
    case "studio_remix_remove_clip":
      for (const p of remixProjects) {
        p.clips = p.clips.filter((c) => c.id !== a.id).map((c, idx) => ({ ...c, position: idx }));
      }
      return null;
    case "studio_remix_export_scene":
      return { dir: "/tmp/cyber-noir-scene", clipCount: 1, manifestPath: "/tmp/cyber-noir-scene/storyboard.json" };
    case "studio_local_delete":
      state.local = { ...state.local, installed: state.local.installed.filter((m) => m.id !== a.genModelId) };
      return null;
    case "plugin:dialog|open":
      if (a.options?.directory) return "/home/me/Documents";
      // *Make a voice* asks for recordings (its filter names WAV): two, one unreadable.
      if (JSON.stringify(a.options?.filters ?? []).includes('"wav"')) {
        return ["/home/me/Recordings/mira-reading.wav", "/home/me/Recordings/voice-memo.ogg"];
      }
      // Voice's *Add a model file* asks for a voice model's .gguf files (Task W5).
      if (JSON.stringify(a.options?.filters ?? []).includes('"Voice model"')) {
        // `&addfiles=cancel`: the person looks for a while, then closes the chooser.
        if (voiceQuery.get("addfiles") === "cancel") {
          await new Promise((r) => setTimeout(r, 1500));
          return null;
        }
        return voiceFilesChosen();
      }
      // The chat's first run asks for a GGUF file (`?firstrun=voice`): a voice model's.
      if (JSON.stringify(a.options?.filters ?? []).includes('"GGUF model"')) return "/home/me/Downloads/Kokoro-82M-Q8_0.gguf";
      return "/home/me/Downloads/my model.safetensors";
    case "studio_local_fit": {
      // A clip's time grows with its size and length (a picture's with its size).
      const pixels = (Number(a.width) || 832) * (Number(a.height) || 480);
      const seconds = Number(a.seconds) || 2;
      const ms = 60_000 + seconds * 140_000 * (pixels / (832 * 480));
      return { word: ms > 900_000 ? "slow" : "fits", verdict: ms > 900_000 ? "yellow" : "green", reason: null, suggestion: null, eta: { lowMs: ms * 0.9, highMs: ms * 1.1, measured: true, leftMs: null }, verySlow: false };
    }
    case "studio_local_download":
    case "studio_local_download_file":
      state.downloads = [zimageDownload()];
      return "group-1";
    case "studio_accept_local_notice":
      state.prefs = { ...state.prefs, localNoticeAcceptedAt: Date.now() };
      return state.prefs;
    case "studio_start":
    case "studio_cancel":
    case "studio_fetch_anyway":
      return state.live[0];
    case "studio_delete":
    case "studio_open_folder":
    case "studio_show_in_folder":
      return null;

    // ---- Voice (0.3.0): every command of the Voice contract ----------------------------------
    case "voice_models":
      return voiceModels();
    case "voice_download_suggested": {
      // `&voicedownload=full` (Task WW1): the first download is refused for want of disk space,
      // in the backend's words (downloads.rs `no_room`); the next one starts.
      if (voiceQuery.get("voicedownload") === "full" && !voice.refusedOnce) {
        voice.refusedOnce = true;
        throw {
          code: "disk_full",
          message: "Not enough disk space: this needs 1.3 GB and 0.4 GB is free on C:.",
          nextStep: "Free some space, then try again.",
          details: "",
        };
      }
      const entry = SUGGESTED.find((e) => e.catalogId === a.catalogId)!;
      const group = voiceDownload({
        id: `voice-group-${entry.catalogId}`,
        repo: entry.repo,
        label: entry.name,
        bytesDone: Math.round(entry.sizeBytes * 0.3),
        bytesTotal: entry.sizeBytes,
        voiceModelId: `catalog:${entry.catalogId}`,
      });
      voice.downloading[entry.catalogId] = group.id;
      state.downloads = [group, ...state.downloads.filter((g) => g.id !== group.id)];
      void emit("download-progress", group);
      return group.id;
    }
    case "voice_model_prepare": {
      // Loading a model takes a moment (`&prepare=hold`: until the page lets it go on).
      if (voiceQuery.get("prepare") === "hold") await new Promise<void>((r) => voice.releasePrepare.push(r));
      else await new Promise((r) => setTimeout(r, 900));
      // Loaded once, its voices are known: a model without built-in voices has none.
      const loaded = voice.installed.find((m) => m.id === a.id)!;
      const as = VOICE_LOADED.find((m) => m.id === a.id);
      const known: VoiceModel = { ...loaded, voices: as?.voices ?? loaded.voices ?? [], defaultVoice: as?.defaultVoice ?? loaded.defaultVoice };
      voice.installed = voice.installed.map((m) => (m.id === known.id ? known : m));
      return known;
    }
    case "voice_model_delete":
      voice.installed = voice.installed.filter((m) => m.id !== a.id);
      void emit("voice-models-changed", null);
      return null;
    case "voice_engine_status":
      return voice.engine;
    case "voice_engine_stop":
      voice.engine = { ...VOICE_ENGINE };
      void emit("voice-engine", voice.engine);
      return null;
    case "voice_prefs":
      return voice.prefs;
    case "voice_set_prefs":
      voice.prefs = { ...voice.prefs, ...(a.patch ?? {}) };
      return voice.prefs;
    case "voice_consent":
      return VOICE_CONSENT;
    case "voice_voices":
      return voice.voices;
    case "voice_reference_analyze": {
      // A file whose name has "memo" in it cannot be read; the clearest speech is picked in the
      // first one read (9.2 s).
      await new Promise((r) => setTimeout(r, 600));
      return voiceAnalysis((a.paths ?? []) as string[], Number(voiceQuery.get("speech")) || 74);
    }
    case "voice_reference_preview":
      return wavBytes(((a.parts ?? []) as { start: number; end: number }[]).reduce((n, p) => n + (p.end - p.start), 0));
    case "voice_reference_measure": {
      // What the reference keeps: the parts, less 0.3 s of quiet at its two ends (Task RW3).
      const parts = (a.parts ?? []) as { start: number; end: number }[];
      const picked = parts.reduce((n, p) => n + (p.end - p.start), 0);
      return parts.length === 0 ? 0 : Math.max(0, picked - 0.3);
    }
    case "voice_reference_forget":
      // Make a voice closed without a voice saved (Task RW4): the mock keeps no sound.
      return null;
    case "voice_create_voice": {
      await new Promise((r) => setTimeout(r, 500));
      const asked = String(a.voice?.name ?? "").trim().toLowerCase();
      if (voice.voices.some((v) => v.name.toLowerCase() === asked)) {
        // As the backend refuses it: without the name (a voice's name is never in an error).
        throw { code: "voice_name_taken", message: "You already have a voice with that name.", nextStep: "Pick another name.", details: "another voice has the same name" };
      }
      const made: Voice = {
        id: `voice-new-${++voice.made}`,
        name: String(a.voice?.name ?? "New voice"),
        language: a.voice?.language ?? null,
        transcript: a.voice?.transcript ?? null,
        seconds: ((a.voice?.parts ?? []) as { start: number; end: number }[]).reduce((n, p) => n + (p.end - p.start), 0),
        createdAt: new Date().toISOString(),
      };
      voice.voices = [...voice.voices, made];
      return made;
    }
    case "voice_rename_voice": {
      voice.voices = voice.voices.map((v) => (v.id === a.id ? { ...v, name: String(a.name) } : v));
      return voice.voices.find((v) => v.id === a.id) ?? null;
    }
    case "voice_delete_voice":
      voice.voices = voice.voices.filter((v) => v.id !== a.id);
      // `&voicedelete=stuck` (Task WW1): the voice is deleted but its recording is held open, as
      // the backend says it (errors.rs `reference_not_removed`).
      if (voiceQuery.get("voicedelete") === "stuck") {
        throw {
          code: "storage",
          message: "The voice is deleted, but its recording could not be removed.",
          nextStep: "You can remove it from the voices folder inside the Voice folder yourself.",
          details: "the voice's folder could not be removed",
        };
      }
      return null;
    case "voice_voice_reference":
      return wavBytes(voice.voices.find((v) => v.id === a.id)?.seconds ?? 10);
    case "voice_clip_start": {
      const text = String(a.text ?? "");
      const model = voice.installed.find((m) => m.id === a.modelId);
      const clip: VoiceClip = {
        id: `clip-new-${++voice.made}`,
        seq: 1,
        text,
        firstLine: (text.split("\n")[0] ?? "").slice(0, 120),
        modelId: model?.id ?? null,
        modelName: model?.name ?? "",
        voiceLabel: voiceLabelOf((a.voice ?? { kind: "default" }) as VoiceChoice, model),
        state: "working",
        piecesDone: 0,
        piecesTotal: Math.max(1, text.split(/(?<=[.!?…])\s+|\n+/).filter((p) => p.trim() !== "").length),
        seconds: 0,
        error: null,
        notes: unknownNames(text, model),
        // The newest clip, whatever this computer's clock says of the fixtures' times.
        createdAt: new Date(Math.max(Date.now(), ...voice.clips.map((c) => Date.parse(c.createdAt) + 1000))).toISOString(),
      };
      voice.clips = [clip, ...voice.clips];
      speakClip(clip.id, clip.modelId);
      return clip;
    }
    case "voice_clip_cancel": {
      // What was made so far is kept as a shorter clip. One stopped before any piece was made is
      // forgotten, as the backend forgets it, and its last event says so (Task X1).
      voice.clips = voice.clips.map((c) => (c.id === a.id && c.state === "working" ? { ...c, seq: c.seq + 1, state: "stopped" } : c));
      const stopped = voice.clips.find((c) => c.id === a.id);
      if (stopped && stopped.piecesDone === 0) voice.clips = voice.clips.filter((c) => c.id !== a.id);
      if (stopped) void emit("voice-clip", stopped);
      return null;
    }
    case "voice_clips": {
      // 30 a page (`&page=` for fewer), newest first; the cursor is the last clip of the page before.
      const from = a.before ? voice.clips.findIndex((c) => c.id === a.before) + 1 : 0;
      const clips = voice.clips.slice(from, from + voicePage);
      return { clips, next: from + voicePage < voice.clips.length ? (clips[clips.length - 1]?.id ?? null) : null };
    }
    case "voice_clip_delete":
      voice.clips = voice.clips.filter((c) => c.id !== a.id);
      return { sound: "removed" };
    case "voice_clip_bytes":
      // A real WAV (16-bit mono), as long as the clip, so the player can be heard and seen to play.
      if (voice.unreadable.has(String(a.id))) {
        throw {
          code: "voice_clip_missing",
          message: "This clip's sound file could not be read.",
          nextStep: "If you changed the Voice folder in Settings, change it back. Or make the clip again.",
          details: "the clip's file is missing or cannot be read",
        };
      }
      return wavBytes(voice.clips.find((c) => c.id === a.id)?.seconds ?? 3);
    case "voice_clip_save_as":
      return null;
    // *Save as…* and *Copy text*: the save dialog answers a path, and the clipboard takes the text.
    case "plugin:dialog|save": {
      const filters = JSON.stringify(a.options?.filters ?? []);
      const defaultPath = typeof a.options?.defaultPath === "string" ? a.options.defaultPath : null;
      if (filters.includes('"md"')) {
        return `/home/me/Documents/${defaultPath ?? "Refactor the download queue.md"}`;
      }
      if (filters.includes('"html"')) {
        return `/home/me/Documents/${defaultPath ?? "Refactor the download queue.html"}`;
      }
      return "/home/me/Music/Chapter one.wav";
    }
    case "export_chat":
      return String(a.path ?? "/home/me/Documents/Refactor the download queue.md");
    case "export_chat_html":
      return (
        '<!DOCTYPE html>\n<html lang="en">\n<meta charset="utf-8">\n' +
        '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; style-src \'unsafe-inline\'">\n' +
        '<meta name="referrer" content="no-referrer">\n<title>Exported chat</title><body><main><h1>Exported chat</h1></main></body></html>\n'
      );
    case "open_export_in_browser":
      return null;
    case "export_all_chats": {
      const slow = new URLSearchParams(location.search).get("export") === "slow";
      if (slow) {
        void emit("export-progress", { done: 12, total: 40 });
        return await new Promise(() => undefined);
      }
      for (let done = 0; done <= 40; done += 10) {
        void emit("export-progress", { done, total: 40 });
        await new Promise((r) => setTimeout(r, 15));
      }
      return {
        folder: "/home/me/Documents/harnessUI chats 2026-12-10",
        saved: 39,
        failed: [{ chatId: 7, title: "Trip plans" }],
      };
    }
    case "plugin:clipboard-manager|write_text":
      return null;
    case "voice_speak": {
      // With no model named, the preferences' default speaks; with none installed, nothing does.
      const model = a.modelId ?? voice.prefs.defaultModelId;
      if (!voice.installed.some((m) => m.id === model)) throw VOICE_NO_MODEL;
      const requestId = String(a.requestId);
      if (voiceQuery.get("speak") === "hold") {
        await new Promise<void>((go, cancel) => voice.heldSpeak.push({ requestId, go, cancel: () => cancel(VOICE_CANCELLED) }));
      } else {
        await new Promise((r) => setTimeout(r, voiceQuery.get("sample") ? 1200 : 400));
      }
      if (voiceQuery.get("sample") === "fail" || voiceQuery.get("speak") === "fail") throw VOICE_READ_STOPPED;
      return wavBytes(Math.max(1, String(a.text ?? "").length / 15));
    }
    case "voice_speak_cancel": {
      // `null` cancels every piece on its way.
      const cancelled = voice.heldSpeak.filter((h) => a.requestId == null || h.requestId === a.requestId);
      voice.heldSpeak = voice.heldSpeak.filter((h) => !cancelled.includes(h));
      for (const h of cancelled) h.cancel();
      return null;
    }
    case "voice_search": {
      const how = voiceQuery.get("search");
      await new Promise((r) => setTimeout(r, how === "slow" ? 4000 : 350));
      if (how === "limited") throw HF_ERRORS.limited;
      if (how === "offline") throw HF_ERRORS.offline;
      if (how === "empty") return [];
      const words = String(a.text ?? "").toLowerCase();
      const named = VOICE_SEARCH.filter((r) => r.repo.toLowerCase().includes(words));
      return named.length > 0 ? named : VOICE_SEARCH;
    }
    case "voice_repo": {
      const repo = String(a.repo);
      const hit = VOICE_SEARCH.find((r) => r.repo === repo);
      // A repository whose files were not read yet takes a while.
      await new Promise((r) => setTimeout(r, hit && hit.verdict === null && !hit.gated ? 3000 : 500));
      if (voice.repoRefused !== null) throw HF_ERRORS[voice.repoRefused];
      if (hit?.gated && voiceQuery.get("hftoken") !== "1") throw HF_ERRORS.token;
      return voiceRepoFor(repo);
    }
    case "hub_token_status":
      // `&hftoken=wait`: whether a token is saved is never told.
      if (voiceQuery.get("hftoken") === "wait") return new Promise(() => undefined);
      return voiceQuery.get("hftoken") === "1" ? { saved: true, account: "me" } : { saved: false, account: null };
    case "voice_download_repo": {
      const repo = String(a.repo);
      const pair = voiceRepoFor(repo).pairs.find((p) => p.backbone === a.backbone);
      const group = voiceDownload({
        id: `voice-group-${repo}`,
        repo,
        label: pair?.backbone.replace(/\.gguf$/, "") ?? repo.split("/").pop() ?? repo,
        bytesDone: 0,
        bytesTotal: pair?.sizeBytes ?? 1_180_000_000,
        status: "downloading",
        bytesPerSecond: 48_000_000,
        voiceModelId: voicePairModelId(repo, pair?.backbone ?? "", pair?.mmproj ?? ""),
        voiceBackbone: pair?.backbone ?? null,
        voiceMmproj: pair?.mmproj ?? null,
      });
      state.downloads = [group, ...state.downloads.filter((g) => g.id !== group.id)];
      void emit("download-progress", group);
      // It moves by itself: a twentieth of it every half a second.
      clearInterval(voiceRepoDownloads[repo]);
      voiceRepoDownloads[repo] = setInterval(() => {
        const now = state.downloads.find((g) => g.id === group.id);
        if (!now || now.status === "cancelled") return clearInterval(voiceRepoDownloads[repo]);
        if (now.status === "paused") return;
        const bytesDone = Math.min(now.bytesTotal, now.bytesDone + now.bytesTotal / 20);
        if (bytesDone >= now.bytesTotal) return finishVoiceRepoDownload(repo);
        state.downloads = state.downloads.map((g) => (g.id === group.id ? { ...g, bytesDone } : g));
        void emit("download-progress", state.downloads.find((g) => g.id === group.id));
      }, 500);
      return group.id;
    }
    case "voice_inspect_files": {
      await new Promise((r) => setTimeout(r, 600));
      const paths = (a.paths ?? []) as string[];
      const found = voiceInspection();
      let mmproj = paths.find((p) => /mmproj/i.test(p)) ?? null;
      const backbone = paths.find((p) => p !== mmproj) ?? null;
      // With one file, the backend looks beside it for the other half.
      if (paths.length === 1 && backbone !== null && voiceQuery.get("addfiles") !== "cant") mmproj = found.mmproj;
      return {
        ...found,
        backbone,
        mmproj,
        verdict: backbone && mmproj ? found.verdict : { kind: "cantRun", reason: mmproj ? "noBackbone" : "noSpeechPart", projector: null },
        name: (backbone ?? mmproj ?? "").split(/[\\/]/).pop()?.replace(/\.gguf$/, "").replace(/[-_]/g, " ") ?? "",
        insideModels: paths.every((p) => p.startsWith("/home/me/models/")),
      };
    }
    case "voice_add_files": {
      await new Promise((r) => setTimeout(r, a.mode === "copy" ? 1200 : 400));
      const added: VoiceModel = {
        ...KOKORO,
        id: "local:fedcba9876543210",
        name: String(a.backbone).split(/[\\/]/).pop()?.replace(/\.gguf$/, "").replace(/[-_]/g, " ") ?? "My voice model",
        voices: null,
        defaultVoice: null,
        source: "import",
      };
      voice.installed = [...voice.installed.filter((m) => m.id !== added.id), added];
      void emit("voice-models-changed", null);
      return added;
    }
    case "voice_clip_piece_bytes":
      return wavBytes(1.5);
    case "voice_folder_owner":
      return { state: "ours" };
    case "voice_use_folder_here":
      return { state: "ours" };
    case "voice_books":
      return [];
    case "voice_book_open":
      return {
        id: "book-mock-1",
        title: String(a.path ?? "Document").split(/[\\/]/).pop() ?? "Document",
        sourceName: String(a.path ?? "document.txt").split(/[\\/]/).pop() ?? "document.txt",
        modelId: voice.installed[0]?.id ?? null,
        modelName: voice.installed[0]?.name ?? "",
        voiceLabel: "Default voice",
        state: "draft",
        pronunciations: [],
        chapters: [{ id: "ch-1", idx: 0, title: "Chapter 1", chars: 120, skipped: false, state: "pending", partsDone: 0, partsTotal: 1, seconds: 0 }],
        partsDone: 0,
        partsTotal: 1,
        totalSeconds: 0,
        error: null,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      };
    case "voice_book_update":
    case "voice_book_start":
    case "voice_book_pause":
    case "voice_book_resume":
      return {
        id: String(a.id ?? "book-mock-1"),
        title: "Document",
        sourceName: "document.txt",
        modelId: voice.installed[0]?.id ?? null,
        modelName: voice.installed[0]?.name ?? "",
        voiceLabel: "Default voice",
        state: cmd === "voice_book_pause" ? "paused" : cmd === "voice_book_start" || cmd === "voice_book_resume" ? "working" : "draft",
        pronunciations: [],
        chapters: [],
        partsDone: 0,
        partsTotal: 1,
        totalSeconds: 0,
        error: null,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      };
    case "voice_book_delete":
      return null;
    case "voice_book_export":
      return 1;

    // ---- speaking instead of typing (0.4.0) ------------------------------------------------
    case "dictate_status":
      return {
        offer: dictateFlag === "nooffer" ? null : DICTATE_OFFER,
        installed: dictate.installed ? { catalogId: DICTATE_OFFER.catalogId, name: DICTATE_OFFER.name } : null,
        downloadGroup: dictate.group,
      };
    case "dictate_download": {
      const group = voiceDownload({
        id: "dictate-group",
        repo: DICTATE_OFFER.repo,
        label: DICTATE_OFFER.name,
        bytesDone: Math.round(DICTATE_OFFER.sizeBytes * 0.3),
        bytesTotal: DICTATE_OFFER.sizeBytes,
        voiceModelId: null,
      });
      dictate.group = group.id;
      state.downloads = [group, ...state.downloads.filter((g) => g.id !== group.id)];
      void emit("download-progress", group);
      return group.id;
    }
    case "dictate_remove":
      dictate.installed = false;
      return null;
    case "dictate_transcribe":
      if (!dictate.installed) throw DICTATE_ERRORS.noModel;
      await new Promise((r) => setTimeout(r, 600));
      if (dictateFlag === "quiet") throw DICTATE_ERRORS.nothingHeard;
      return { text: "Can you make the summary shorter and add a list of the main points?" };
    case "dictate_cancel":
      return null;
    case "dictate_live_start":
      if (!dictate.installed) throw DICTATE_ERRORS.noModel;
      return null;
    case "dictate_live_append":
      return null;
    case "dictate_live_commit":
      if (!dictate.installed) throw DICTATE_ERRORS.noModel;
      if (dictateFlag === "quiet") throw DICTATE_ERRORS.nothingHeard;
      return { text: "Can you make the summary shorter and add a list of the main points?" };
    case "dictate_live_cancel":
      return null;
    case "dictate_transcribe_file":
      if (!dictate.installed) throw DICTATE_ERRORS.noModel;
      return {
        text: "Welcome to the meeting notes.",
        segments: [{ startS: 0, endS: 4.2, text: "Welcome to the meeting notes." }],
        seconds: 4.2,
      };
    case "dictate_save_transcript":
    case "dictate_hold_quit":
    case "dictate_quit_now":
      return null;

    // ---- the app shell and chat ------------------------------------------------------------
    case "app_info":
      return {
        name: "harnessUI",
        version: "0.6.5",
        identifier: "app.harnessui",
        os: "linux",
        arch: "x86_64",
        commit: "967f38f",
        upgradeCopies: new URLSearchParams(location.search).get("upgradecopies") === "1",
      };
    case "take_start_notices": {
      const flag = new URLSearchParams(location.search).get("startnotice");
      if (flag === "crash") {
        return { crashed: { at: Date.now() - 120_000, version: "0.6.5" }, notices: [], dbProblem: false };
      }
      if (flag === "fromCopy") {
        return {
          crashed: null,
          notices: [{ kind: "fromCopy", copyDate: "2026-12-15", damagedName: "app.db.damaged-20261216-091500" }],
          dbProblem: false,
        };
      }
      if (flag === "fresh") {
        return {
          crashed: null,
          notices: [{ kind: "fresh", damagedName: "app.db.damaged-20261216-091500" }],
          dbProblem: false,
        };
      }
      if (flag === "restored") {
        return {
          crashed: null,
          notices: [
            {
              kind: "fromBackup",
              backupDate: "2026-12-14",
              newServices: [
                { name: "OpenRouter", address: "https://openrouter.ai" },
                { name: "Anthropic", address: "https://api.anthropic.com" },
                { name: "Local Proxy", address: "http://192.168.1.40:8080" },
              ],
              newServicesMore: 2,
              serversOff: { names: ["github", "postgres", "linear"], more: 2 },
              serversKeys: { names: ["github", "slack", "stripe"], more: 1 },
              keysCleared: { names: ["OpenRouter", "Anthropic", "Custom Lab"], more: 2 },
              foldersDropped: 3,
              pathsCleared: 4,
              keptExisting: 2,
              notPlaced: 1,
            },
          ],
          dbProblem: false,
        };
      }
      if (flag === "restoreFailed") {
        return {
          crashed: null,
          notices: [{ kind: "restoreFailed", why: "keychain" }],
          dbProblem: false,
        };
      }
      if (flag === "dbProblem") {
        return { crashed: null, notices: [], dbProblem: true };
      }
      return { crashed: null, notices: [], dbProblem: false };
    }
    case "first_run_info":
      // `?firstrun=voice` (Task WW1): the chat's first run shows, and the file *I have a GGUF
      // file* picks is a voice model, which `import_model` refuses as the backend does.
      if (firstRunFlag === "voice") {
        return { done: false, hardware: { target: "gpu", gpuName: "Radeon RX 7600", gpuFreeBytes: 7e9, ramTotalBytes: 34359738368, ramAvailableBytes: 2e10, usableBytes: 7e9, backend: "vulkan", intelMac: false }, pick: null, suggestions: [], catalogSequence: 1, refreshDisabledReason: null };
      }
      // `?firstrun=models` (A4): the first run with three suggestions, none tested: one with a long
      // goodAt and a publisher's quote, one already downloaded, one that does not fit.
      if (firstRunFlag === "models") {
        const row = (id: string, name: string, over: Record<string, unknown>) => ({ id, name, repo: `org/${id}`, quant: "Q4_K_M", capabilities: ["tools"], license: "apache-2.0", summary: null, goodAt: ["chat"], totalBytes: 5e9, memoryNeeded: 7e9, recommendedCtx: 8192, tierGb: 8, fits: true, tested: false, installed: false, ...over });
        return { done: false, hardware: { target: "gpu", gpuName: "Radeon RX 7600", gpuFreeBytes: 7e9, ramTotalBytes: 34359738368, ramAvailableBytes: 2e10, usableBytes: 7e9, backend: "vulkan", intelMac: false }, pick: null, suggestions: [
          row("big", "Example Coder 12B", { goodAt: ["coding", "tools", "long-documents", "math", "speed"], totalBytes: 7.2e9, summary: "A model made for writing and fixing code, with a long memory for big projects." }),
          row("have", "Example Chat 4B", { goodAt: ["chat", "writing"], totalBytes: 2.5e9, installed: true }),
          row("huge", "Example Large 32B", { goodAt: ["reasoning", "coding"], totalBytes: 19e9, memoryNeeded: 24e9, fits: false }),
        ], catalogSequence: 1, refreshDisabledReason: null };
      }
      return { done: true, hardware: { target: "gpu", gpuName: "Radeon RX 7600", gpuFreeBytes: 7e9, ramTotalBytes: 34359738368, ramAvailableBytes: 2e10, usableBytes: 7e9, backend: "vulkan", intelMac: false }, pick: null, suggestions: [], catalogSequence: 1, refreshDisabledReason: null };
    case "refresh_catalog":
      if (catalogFlag === "newer-app") {
        throw {
          code: "catalog_needs_newer_app",
          message: "This catalog needs a newer harnessUI.",
          nextStep: "Update harnessUI, then try Refresh catalog again.",
          details: "the catalog needs harnessUI 0.6.0 or newer",
        };
      }
      // Up to date: the release's catalog is the one `first_run_info` reports.
      return 1;
    case "import_model":
      // As studio/errors.rs `voice_model` says it (`hub.rs` refuses a voice model's file).
      throw { code: "voice_model", message: "This is a voice model.", nextStep: "Get it in Voice.", details: "" };
    case "complete_first_run":
      return null;
    case "list_chats": {
      // [1.1.0 V4] `?chatsearch=slow` and `=fail`: a search that takes three seconds, or cannot be done.
      if (a.query && chatSearchFlag === "slow") await new Promise((done) => setTimeout(done, 3000));
      if (a.query && chatSearchFlag === "fail") {
        throw { code: "storage", message: "The chats could not be read.", nextStep: "Try again.", details: "" };
      }
      // [1.1.0 V1] Every word typed, in any order, in the title or (V4) in one message.
      const words = String(a.query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
      const filterProjectId = typeof a.projectId === "number" ? a.projectId : null;
      const all = [
        ...state.createdChats.map((c) => ({
          id: c.id,
          title: c.title,
          updatedAt: c.updatedAt,
          snippet: null,
          pinnedAt: state.pinned[c.id] ?? null,
          projectId: wave3State.chatProject[c.id] ?? null,
          archived: chatArchived(c),
        })),
        ...CHATS.map((c) => ({
          ...c,
          snippet: null,
          pinnedAt: c.id in state.pinned ? state.pinned[c.id] : (c.pinnedAt ?? null),
          projectId: c.id in wave3State.chatProject ? wave3State.chatProject[c.id] : null,
          archived: chatArchived(c),
        })),
      ].filter((c) => c.archived === Boolean(a.archived));
      const scoped = filterProjectId !== null ? all.filter((c) => c.projectId === filterProjectId) : all;
      const found = words.length
        ? scoped
            .map((c) => ({ ...c, snippet: snippetIn(c.id, words.join(" ")) }))
            .filter((c) => c.snippet !== null || words.every((w) => c.title.toLowerCase().includes(w)))
            .sort((x, y) => y.updatedAt - x.updatedAt || y.id - x.id)
        : [...scoped].sort((x, y) => {
            const xp = x.pinnedAt != null ? 0 : 1;
            const yp = y.pinnedAt != null ? 0 : 1;
            if (xp !== yp) return xp - yp;
            if (x.pinnedAt != null && y.pinnedAt != null && x.pinnedAt !== y.pinnedAt) {
              return y.pinnedAt - x.pinnedAt;
            }
            if (x.updatedAt !== y.updatedAt) return y.updatedAt - x.updatedAt;
            return y.id - x.id;
          });
      // [0.5.0 A6] As the app answers: the most recent `limit` chats, 500 when none is given.
      return found.slice(0, typeof a.limit === "number" ? a.limit : 500);
    }
    case "set_chat_pinned": {
      const id = Number(a.chatId);
      state.pinned[id] = a.pinned ? (state.pinned[id] ?? Date.now()) : null;
      return null;
    }
    case "set_chat_archived":
      state.archived[Number(a.chatId)] = Boolean(a.archived);
      return null;
    case "count_chats":
      // [0.5.0 A6] How many chats there are in all (`?chats=734` makes the list that long).
      // [1.1.0 V1] The archived ones are left out, or counted alone.
      return [...CHATS, ...state.createdChats].filter((c) => chatArchived(c) === Boolean(a.archived)).length;
    case "chat_usage_stats":
      // [1.1.0 V3] `?usage=slow`: every count takes four seconds; `?usage=fail`: none can be made.
      if (voiceQuery.get("usage") === "slow") await new Promise((r) => setTimeout(r, 4000));
      if (voiceQuery.get("usage") === "fail") {
        throw {
          code: "storage",
          message: "The app could not read or write its local database.",
          nextStep: "Make sure the disk is not full, then restart the app.",
          details: "database is locked",
        };
      }
      return chatUsage(typeof a.sinceDays === "number" ? a.sinceDays : null);
    case "create_chat": {
      const now = Date.now();
      const id = 9000 + state.createdChats.length + 1;
      const projectId = typeof a.projectId === "number" ? a.projectId : null;
      const proj = projectId !== null ? wave3State.projects.find((p) => p.id === projectId) : undefined;
      const modelRef = proj?.defaultModelRef ?? (typeof a.modelRef === "string" ? a.modelRef : null);
      const created = { id, title: "New chat", updatedAt: now, modelRef };
      state.createdChats.unshift(created);
      state.chatModel[id] = modelRef;
      if (projectId !== null) {
        wave3State.chatProject[id] = projectId;
        if (proj) proj.chats += 1;
      }
      const computer =
        modelRef && modelRef.startsWith("provider:9")
          ? { name: connectState.devices.find((d) => d.iUseTheirs)?.name ?? "Desk PC", route: "lan" as const }
          : undefined;
      return {
        id,
        title: created.title,
        modelRef,
        systemPrompt: null,
        leafMessageId: null,
        createdAt: now,
        updatedAt: now,
        thinking: true,
        thinkingLevel: null,
        projectId,
        ...(proj?.folder ? { workingFolder: proj.folder } : {}),
        ...(computer ? { computer } : {}),
      };
    }
    case "set_chat_model": {
      const id = Number(a.chatId);
      state.chatModel[id] = typeof a.modelRef === "string" ? a.modelRef : null;
      return null;
    }
    case "get_chat": {
      previewCounters.getChat += 1;
      const id = Number(a.chatId ?? a.id);
      const created = state.createdChats.find((c) => c.id === id);
      const detail = created
        ? {
            chat: {
              id: created.id,
              title: created.title,
              modelRef: created.modelRef,
              systemPrompt: null,
              leafMessageId: chatFor(id).chat.leafMessageId,
              createdAt: created.updatedAt,
              updatedAt: created.updatedAt,
              thinking: true,
              thinkingLevel: null,
            },
            // Only what was written in it here (such ids start above 1000): a new chat is empty.
            messages: chatFor(id)
              .messages.filter((m) => m.id > 1000)
              .map((m, i) => (i === 0 ? { ...m, parentId: null } : m)),
          }
        : chatFor(id);
      const modelRef = id in state.chatModel ? state.chatModel[id] : detail.chat.modelRef;
      const thinking = state.thinking[id] ?? detail.chat.thinking ?? true;
      const thinkingLevel =
        id in state.thinkingLevel ? state.thinkingLevel[id] : (detail.chat.thinkingLevel ?? null);
      const isComputerRef = typeof modelRef === "string" && modelRef.startsWith("provider:9");
      const computer =
        isComputerRef || (connectFlag === "paired" && !(id in state.chatModel))
          ? { name: connectState.devices.find((d) => d.iUseTheirs)?.name ?? "Desk PC", route: "lan" as const }
          : undefined;
      return {
        ...detail,
        chat: {
          ...detail.chat,
          modelRef,
          thinking,
          thinkingLevel: thinking ? thinkingLevel : null,
          browserKeepSignins: Boolean(state.browserKeepSignins[id]),
          archived: chatArchived({ id, archived: CHATS.find((c) => c.id === id)?.archived }),
          ...(cloudChats ? { cloudHost: "openrouter.ai" } : {}),
          ...(computer ? { computer } : {}),
        },
      };
    }
    case "get_messages_after": {
      previewCounters.getMessagesAfter += 1;
      return messagesAfter(Number(a.chatId), Number(a.afterId));
    }
    case "set_chat_thinking":
      state.thinking[Number(a.chatId)] = Boolean(a.on);
      if (!a.on) state.thinkingLevel[Number(a.chatId)] = null;
      return null;
    case "set_chat_thinking_level": {
      const id = Number(a.chatId);
      const level = a.level as "off" | "short" | "medium" | "long" | null;
      if (level === "off") {
        state.thinking[id] = false;
        state.thinkingLevel[id] = null;
      } else if (level === "short" || level === "medium" || level === "long") {
        state.thinking[id] = true;
        state.thinkingLevel[id] = level;
      } else {
        state.thinking[id] = true;
        state.thinkingLevel[id] = null;
      }
      return null;
    }
    // A message sent, or Regenerate: the reply is written piece by piece (mock/chats.ts).
    case "send_message":
      return writeReply(Number(a.chatId), String(a.text ?? ""), a.onEvent);
    case "regenerate":
      return writeReply(Number(a.chatId), null, a.onEvent);
    // [0.4.0 A3] The preview has one list of chats: carrying a chat over opens that same chat.
    case "continue_in_new_chat":
      return { chat: chatFor(Number(a.chatId)).chat };
    case "fork_chat": {
      const from = Number(a.chatId);
      const id = 9000 + state.createdChats.length + 1;
      const old = state.createdChats.find((c) => c.id === from) ?? CHATS.find((c) => c.id === from);
      const chat = chatFor(from).chat;
      const modelRef = state.chatModel[from] ?? chat.modelRef;
      const created = { id, title: `${old?.title ?? "New chat"} (branch)`.slice(0, 48), updatedAt: Date.now(), modelRef };
      branchInto(id, from, Number(a.upToMessageId));
      state.createdChats.unshift(created);
      return { ...chat, id, title: created.title, modelRef };
    }
    // 0.4.0 B1 + 0.6.5 B8: "Undo file changes", Redo, and View changes diff.
    case "undo_reply_changes":
      setReplyUndone(Number(a.chatId), Number(a.firstMessageId), true);
      return { restored: ["/home/me/docs/gpu-notes.md", "/home/me/docs/old-log.txt"], removed: [], skipped: [] };
    case "redo_reply_changes":
      setReplyUndone(Number(a.chatId), Number(a.firstMessageId), false);
      return { restored: ["/home/me/docs/gpu-notes.md", "/home/me/docs/old-log.txt"], removed: [], skipped: [] };
    case "reply_change_diff": {
      const p = String(a.path ?? "");
      if (p.endsWith(".png") || p.endsWith(".jpg")) {
        throw { code: "diff_not_text", message: "This file is not text, so its changes can't be shown.", nextStep: "", details: "" };
      }
      return `--- ${p}\n+++ ${p}\n@@ -1,2 +1,3 @@\n # Notes\n-Old line\n+Updated line from reply\n+Extra details\n`;
    }
    // 0.6.5 C2 step 2: full backup & restore mocks (`?backup=new|broken`).
    case "backup_overview":
      return { galleryBytes: 42_500_000, galleryFiles: 18 };
    case "backup_create": {
      void emit("backup-progress", { done: 100, total: 100 });
      return {
        path: "/home/me/Desktop/harnessUI backup 2026-12-16.zip",
        bytes: a.includeGallery ? 48_000_000 : 5_500_000,
        files: a.includeGallery ? 32 : 14,
        missing: 0,
      };
    }
    case "backup_inspect": {
      const flag = new URLSearchParams(window.location.search).get("backup");
      if (flag === "broken") {
        throw {
          code: "backup_broken",
          message: "This file is not a valid harnessUI backup or it is damaged.",
          nextStep: "Choose another backup file.",
          details: "mock broken backup",
        };
      }
      if (flag === "new") {
        return {
          token: "",
          info: {
            createdAt: "2027-06-01T10:00:00Z",
            appVersion: "1.2.0",
            chats: 24,
            voices: 3,
            bytes: 12_400_000,
            includesGallery: false,
            tooNew: true,
          },
        };
      }
      return {
        token: "preview-backup-token",
        info: {
          createdAt: "2026-12-16T09:30:00Z",
          appVersion: "0.6.5",
          chats: 12,
          voices: 2,
          bytes: 8_200_000,
          includesGallery: true,
          tooNew: false,
        },
      };
    }
    case "backup_restore":
      void emit("restore-progress", { done: 100, total: 100 });
      return null;
    case "stop_generation":
      stopReply();
      return null;
    // [0.4.0 A6] Ending one command: the preview runs none, so there is never one to end.
    case "kill_command":
      return true;
    // The message box's `@` and the check of a message's mentions (mock/chats.ts).
    case "search_mentions":
      return searchMentions(String(a.query ?? ""));
    case "resolve_mentions":
      return resolveMentions((a.mentions ?? []) as MentionInput[]);
    // An approval card's answer, to the reply that waits for it (`?agent=ask`).
    case "resolve_approval":
      answerApproval(String(a.decision));
      return null;
    // A picture attached to a message, as a `data:` URI.
    case "get_attachment": {
      const bytes = new Uint8Array(await pictureBytes(`attachment-${a.id}`, "fox", 640, 480, "image/jpeg"));
      let binary = "";
      for (const byte of bytes) binary += String.fromCharCode(byte);
      return `data:image/jpeg;base64,${btoa(binary)}`;
    }
    case "runtime_status": {
      const base = previewRuntime ?? (loadedFlag === "long" ? LOADED_LONG : RUNTIME);
      if (connectFlag === "split" && base.state === "ready") {
        return {
          ...base,
          split: {
            state: "active" as const,
            peerName: "MacBook Air",
            localPercent: 58,
            remotePercent: 42,
            localFreeBytes: 17179869184,
            remoteFreeBytes: 12884901888,
          },
        };
      }
      return base;
    }
    case "keep_chat_model_awake":
      previewCounters.keepAwake += 1;
      return null;
    // [1.1.0 V5] Unload, from the header's menu or the loaded model's row in the model menu: the
    // model leaves memory.
    case "unload_model": {
      const now = previewRuntime ?? RUNTIME;
      previewRuntime = {
        ...now,
        state: "stopped" as const,
        modelPath: null,
        modelName: null,
        unloadedPath: now.modelPath,
        unloadReason: { kind: "user" },
      };
      void emit("runtime-status", previewRuntime);
      return true;
    }
    case "load_local_model":
      if (loadFlag === "progress") {
        const path = String(a.path ?? "");
        const opt = MODEL_OPTIONS.find((o) => o.ref === `local:${path}`);
        previewRuntime = {
          ...RUNTIME,
          state: "starting" as const,
          modelPath: path,
          modelName: opt?.label ?? path.split("/").pop() ?? path,
          progress: 0.45,
          loadStage: { kind: "readingModel" as const },
        };
        void emit("runtime-status", previewRuntime);
      } else if (unloadedFlag === "idle" || unloadedFlag === "user") {
        const path = String(a.path ?? RUNTIME.modelPath);
        const opt = MODEL_OPTIONS.find((o) => o.ref === `local:${path}`);
        const name = opt?.label ?? path.split("/").pop() ?? path;
        previewRuntime = {
          ...RUNTIME,
          state: "starting" as const,
          modelPath: path,
          modelName: name,
          unloadedPath: null,
          unloadReason: null,
          progress: 0.5,
          loadStage: { kind: "readingModel" as const },
        };
        void emit("runtime-status", previewRuntime);
        window.setTimeout(() => {
          previewRuntime = {
            ...RUNTIME,
            state: "ready" as const,
            modelPath: path,
            modelName: name,
            unloadedPath: null,
            unloadReason: null,
          };
          void emit("runtime-status", previewRuntime);
        }, 180);
      }
      return null;
    case "list_model_options": {
      const speed = speedtestFlag ? PREVIEW_MEASURED_SPEEDS.multi : PREVIEW_MEASURED_SPEEDS.single;
      const computerOptions = connectState.devices
        .filter((d) => d.iUseTheirs)
        .map((d, idx) => ({
          ref: `provider:${900 + idx}:`,
          label:
            d.link.state === "connected" && d.link.model
              ? `${d.link.model.name} — on ${d.name}`
              : d.name,
          source: "computer" as const,
          contextLength: d.link.state === "connected" ? (d.link.model?.ctx ?? null) : null,
          deviceId: d.id,
          computerName: d.name,
          ...(d.link.state !== "connected"
            ? { disabledReason: "Can't be reached" }
            : !d.link.model
              ? { disabledReason: "No model loaded" }
              : {}),
        }));
      return [
        ...MODEL_OPTIONS.map((o, i) => ({
          ...o,
          ...(i === 0 && cantOpen ? { friendlyName: "Qwen3 8B" } : {}),
          ...(i === 0 ? { measuredSpeed: speed } : {}),
        })),
        ...computerOptions,
      ];
    }
    case "pending_approvals":
      return [];
    case "running_turn":
      return null;
    case "list_downloads":
      return state.downloads;
    // Pause, Resume and Cancel on a download (Task U7): its new state, as the download manager
    // would send it.
    case "download_pause":
    case "download_resume":
    case "download_cancel": {
      const status = cmd === "download_pause" ? "paused" : cmd === "download_resume" ? "downloading" : "cancelled";
      state.downloads = state.downloads.map((g) => (g.id === a.groupId ? { ...g, status } : g));
      const changed = state.downloads.find((g) => g.id === a.groupId);
      if (changed) void emit("download-progress", changed);
      // A voice model's download that was cancelled is no longer its card's.
      if (cmd === "download_cancel") {
        for (const [catalogId, group] of Object.entries(voice.downloading)) if (group === a.groupId) delete voice.downloading[catalogId];
      }
      return null;
    }
    case "list_installed_models": {
      const speed = speedtestFlag ? PREVIEW_MEASURED_SPEEDS.multi : PREVIEW_MEASURED_SPEEDS.single;
      const base = INSTALLED_CHAT_MODELS.map((m, i) =>
        i === 0
          ? {
              ...m,
              measuredSpeed: speed,
              ...(speedupFlag === "offered"
                ? {
                    speedupOffer: {
                      repoPath: "mtp-Qwen3.6-35B-A3B-Q4_0.gguf",
                      fileName: "mtp-Qwen3.6-35B-A3B-Q4_0.gguf",
                      size: 952_000_000,
                    },
                  }
                : {}),
            }
          : m,
      );
      return cantOpen ? [...base, INSTALLED_CANT_OPEN] : base;
    }
    // Models -> Browse and Compare (`?cantopen=1`); without the flag they answer nothing, as before.
    case "hub_search":
      return cantOpen ? searchPage() : null;
    case "hub_search_next":
      return cantOpen ? { items: [], next: null } : null;
    case "hub_repo":
      return cantOpen ? repoViewFor(String(a.repoId)) : null;
    case "hub_file_checks":
      return cantOpen ? fileChecksFor(String(a.repoId), checksMode) : null;
    case "compare_facts":
      return cantOpen ? (a.items as Record<string, string>[]).map(compareFacts) : null;
    case "catalog_list":
      return cantOpen ? recommendedList() : null;
    // [0.5.0 E8.3] Settings → Browser (see agentBrowser above).
    case "browser_status":
      return browserStatus();
    case "download_agent_browser":
      void downloadAgentBrowser();
      return null;
    case "cancel_agent_browser_download":
      releaseBrowserDownload(true);
      return null;
    case "remove_agent_browser":
      agentBrowser.installed = null;
      return null;
    case "set_chat_browser_keep_signins":
      state.browserKeepSignins[Number(a.chatId)] = Boolean(a.keep);
      return null;
    case "clear_browser_signins":
      return null;
    case "set_browser_settings":
      agentBrowser.settings = { ...agentBrowser.settings, ...a.settings };
      return null;
    case "choose_browser_path":
      return null;
    case "disk_usage":
      return { modelsDir: "/home/me/models", totalBytes: 12_327_783_488 };
    case "disk_overview":
      return {
        modelsDir: "/home/me/models",
        freeBytes: 84_000_000_000,
        totalBytes: 12_327_783_488,
        otherBytes: 150_000_000,
        groups: [
          {
            kind: "chat",
            bytes: 4_800_000_000,
            items: [
              {
                id: "1",
                name: "Qwen/Qwen3-8B · Q4_K_M.gguf",
                sizeBytes: 4_800_000_000,
                shared: false,
                outside: false,
                lastUsedAt: Date.now(),
                lastUseRecorded: true,
                inUse: true,
                lora: false,
                upscaler: false,
              },
            ],
          },
          {
            kind: "pictures",
            bytes: 6_200_000_000,
            items: [
              {
                id: "flux-schnell",
                name: "FLUX.1 schnell",
                sizeBytes: 6_200_000_000,
                shared: true,
                outside: false,
                lastUsedAt: Date.now() - 86_400_000,
                lastUseRecorded: true,
                inUse: false,
                lora: false,
                upscaler: false,
              },
            ],
          },
          { kind: "voice", bytes: 900_000_000, items: [] },
          { kind: "speech", bytes: 277_783_488, items: [] },
        ],
      };
    case "set_setting":
      return null;
    case "get_setting":
      return null;
    case "list_providers":
      return [
        { id: 1, name: "OpenRouter", kind: "openrouter", baseUrl: "https://openrouter.ai/api/v1", hasApiKey: true, enabled: true, cloud: true },
        ...connectState.devices
          .filter((d) => d.iUseTheirs)
          .map((d, idx) => ({
            id: 900 + idx,
            name: d.name,
            kind: "computer",
            baseUrl: "http://127.0.0.1:41234/v1",
            hasApiKey: true,
            enabled: true,
            cloud: false,
            computer: true,
          })),
      ];
    // [0.5.0 A7] No server in the preview turns the tools down unless `?toolsrefused=1` says so (that
    // chat's model); forgetting one that is not remembered changes nothing, as in the app. *Try tools
    // again* forgets the model and the app says the list changed, as `tools_refused.rs` does.
    case "tools_refused_models":
      return refusedList();
    case "tools_refusal_forget":
      if (refused.delete(String(a.modelRef))) void emit("tools-refusal-changed", refusedList());
      return null;
    // [0.5.0 E10.2] Preview fake data for Settings → Local models, MCP servers, Diagnostics, and Computer use.
    case "list_backends":
      return [
        {
          kind: "vulkan",
          source: "bundled",
          build: "b12977",
          available: true,
          devices: [
            { name: "Vulkan0", description: "AMD Radeon RX 7600", totalMib: 8192, freeMib: 7420 },
          ],
          error: null,
        },
        ...(speedtestFlag
          ? [
              {
                kind: "rocm",
                source: "download",
                build: "lemonade-b1409",
                available: true,
                devices: [
                  { name: "ROCm0", description: "AMD Radeon RX 7600", totalMib: 8192, freeMib: 7420 },
                ],
                error: null,
              },
            ]
          : []),
        {
          kind: "cpu",
          source: "bundled",
          build: "b12977",
          available: true,
          devices: [
            { name: "CPU", description: "AMD Ryzen 7 7800X3D (16 threads)", totalMib: 32768, freeMib: 21504 },
          ],
          error: null,
        },
      ];
    // [0.5.0 D5.1] The downloads list under Settings → Local models (see PACK_OFFERS above).
    case "list_packs":
      return PACK_OFFERS;
    // [0.5.0 D5.1] The same tab's two other answers, which the screens of D5.1 open: the defaults for
    // every model as a fresh install has them (Automatic context, all of the graphics card, nothing
    // saved), and the tested-settings box for the loaded model, not checked yet.
    case "get_local_model_settings":
      return { ...previewLocalModelSettings };
    case "set_local_model_settings":
      if (a.settings && typeof a.settings === "object") {
        previewLocalModelSettings = { ...previewLocalModelSettings, ...(a.settings as Partial<typeof previewLocalModelSettings>) };
      }
      return { ...previewLocalModelSettings };
    case "get_model_profile":
      return { available: true, reason: null, label: "Qwen3-8B-Q4_K_M.gguf", key: "modelProfile:0123456789abcdef", profile: null };
    case "start_capability_check":
    case "forget_model_profile":
    case "cancel_eval":
      return null;
    case "list_mcp_servers":
      return [
        {
          id: null,
          name: "files",
          kind: "builtin",
          state: { type: "ready" },
          enabled: true,
          builtin: true,
          summary: "Built-in files tools",
          protocolVersion: "2025-03-26",
          stderrTail: [],
          toolCount: 8,
        },
        {
          id: 1,
          name: "github",
          kind: "stdio",
          state: { type: "ready" },
          enabled: true,
          builtin: false,
          summary: "npx -y @modelcontextprotocol/server-github",
          protocolVersion: "2025-03-26",
          stderrTail: [],
          toolCount: 3,
        },
        {
          id: 2,
          name: "docs",
          kind: "http",
          state: { type: "stopped" },
          enabled: false,
          builtin: false,
          summary: "https://docs.example.test/mcp",
          protocolVersion: null,
          stderrTail: [],
          toolCount: 0,
        },
      ];
    case "list_server_tools":
      if (a.server === "github") {
        return [
          {
            exposed: "mcp__github__list_issues",
            server: "github",
            original: "list_issues",
            description: "List open issues in a repository.",
            builtin: false,
            enabledInChat: true,
            available: true,
            changed: false,
            allowAnyArgs: false,
            alwaysAsk: false,
            destructive: false,
            ready: true,
            schemaError: null,
            tokenEstimate: 140,
            companion: false,
            shown: true,
          },
          {
            exposed: "mcp__github__get_pull_request",
            server: "github",
            original: "get_pull_request",
            description: "Read details and diff summary for a pull request.",
            builtin: false,
            enabledInChat: true,
            available: true,
            changed: false,
            allowAnyArgs: false,
            alwaysAsk: false,
            destructive: false,
            ready: true,
            schemaError: null,
            tokenEstimate: 165,
            companion: false,
            shown: true,
          },
          {
            exposed: "mcp__github__create_issue",
            server: "github",
            original: "create_issue",
            description: "Open a new issue in a repository.",
            builtin: false,
            enabledInChat: false,
            available: true,
            changed: false,
            allowAnyArgs: false,
            alwaysAsk: true,
            destructive: true,
            ready: true,
            schemaError: null,
            tokenEstimate: 180,
            companion: false,
            shown: false,
          },
        ];
      }
      return [];
    case "preview_mcp_config":
      return [
        {
          name: "filesystem",
          kind: "stdio",
          summary: "npx -y @modelcontextprotocol/server-filesystem",
          exists: false,
          findings: [],
          envKeys: [],
          headerKeys: [],
        },
      ];
    case "add_mcp_servers":
    case "set_mcp_server_enabled":
    case "restart_mcp_server":
    case "remove_mcp_server":
    case "set_mcp_tool_pref":
      return null;
    case "list_bench_tasks":
      return [
        { name: "fix_off_by_one", title: "Fix off-by-one pagination", kind: "python", needs: "python3", runnable: true },
        { name: "parse_csv_quotes", title: "Parse quoted CSV fields", kind: "python", needs: "python3", runnable: true },
        { name: "sort_semver", title: "Sort semantic versions", kind: "node", needs: "node", runnable: true },
        { name: "debounce_timer", title: "Fix debounce cancellation", kind: "node", needs: "node", runnable: true },
        { name: "rust_ring_buffer", title: "Ring buffer wrap-around", kind: "rust", needs: "cargo", runnable: true },
      ];
    case "list_bench_runs":
      return [
        {
          id: "bench-2026-12-10-01",
          startedAt: Date.UTC(2026, 11, 10, 14, 20),
          model: "Qwen3-8B-Q4_K_M.gguf",
          cancelled: false,
          totals: {
            tasks: 5,
            ran: 5,
            completed: 4,
            skipped: 0,
            brokenEdits: 0,
            toolFailures: 1,
            failedCommands: 1,
            blocked: 0,
            steps: 19,
            tokens: 18420,
            timeMs: 42800,
          },
        },
      ];
    case "get_bench_run":
      return {
        id: String(a.id ?? "bench-2026-12-10-01"),
        startedAt: Date.UTC(2026, 11, 10, 14, 20),
        finishedAt: Date.UTC(2026, 11, 10, 14, 21),
        model: "Qwen3-8B-Q4_K_M.gguf",
        modelRef: "local:/models/Qwen3-8B-Q4_K_M.gguf",
        settings: { thinkingOff: false, temperature: 0.2 },
        toolchains: ["python3", "node", "cargo"],
        cancelled: false,
        tasks: [
          {
            name: "fix_off_by_one",
            title: "Fix off-by-one pagination",
            kind: "python",
            status: "passed",
            note: "",
            checks: [{ check: "pytest", passed: true, detail: "4 passed" }],
            failedEdits: 0,
            unparsable: [],
            brokenEdits: 0,
            toolFailures: 0,
            failedCommands: 0,
            blocked: 0,
            steps: 3,
            promptTokens: 2800,
            completionTokens: 420,
            timeMs: 6400,
            arrival: "native",
            runStatus: "done",
          },
          {
            name: "parse_csv_quotes",
            title: "Parse quoted CSV fields",
            kind: "python",
            status: "passed",
            note: "",
            checks: [{ check: "pytest", passed: true, detail: "6 passed" }],
            failedEdits: 0,
            unparsable: [],
            brokenEdits: 0,
            toolFailures: 0,
            failedCommands: 0,
            blocked: 0,
            steps: 4,
            promptTokens: 3200,
            completionTokens: 510,
            timeMs: 8100,
            arrival: "native",
            runStatus: "done",
          },
          {
            name: "rust_ring_buffer",
            title: "Ring buffer wrap-around",
            kind: "rust",
            status: "failed",
            note: "test wrap_around failed",
            checks: [{ check: "cargo test", passed: false, detail: "1 failed" }],
            failedEdits: 0,
            unparsable: [],
            brokenEdits: 0,
            toolFailures: 1,
            failedCommands: 1,
            blocked: 0,
            steps: 5,
            promptTokens: 4100,
            completionTokens: 890,
            timeMs: 12100,
            arrival: "native",
            runStatus: "done",
          },
        ],
        totals: {
          tasks: 5,
          ran: 5,
          completed: 4,
          skipped: 0,
          brokenEdits: 0,
          toolFailures: 1,
          failedCommands: 1,
          blocked: 0,
          steps: 19,
          tokens: 18420,
          timeMs: 42800,
        },
      };
    case "run_diagnostics":
      return {
        text: "Backends found:\n- vulkan (bundled b12977): Vulkan0 — AMD Radeon RX 7600 (8,192 MiB)\n- cpu (bundled b12977): 16 threads\n\nTimed generation (Qwen3-8B-Q4_K_M.gguf):\n- vulkan: 68.4 tokens/s\n- cpu: 11.2 tokens/s\n",
        savedTo: "/home/me/.local/share/harnessUI/logs/diagnostics-2026-12-15.txt",
      };
    case "open_logs_folder":
      return null;
    case "computer_status":
      return {
        available: true,
        screenRecording: true,
        accessibility: true,
        screenRecordingUrl: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
        accessibilityUrl: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        profile:
          a.modelRef ?? a.model
            ? {
                convention: "grid1000",
                automatic: true,
                autoConvention: "grid1000",
                autoGuess: false,
              }
            : null,
      };
    case "set_computer_profile":
      return null;
    case "list_chat_tools":
    case "list_tool_titles":
      return [];
    case "list_approved_folders":
      return [];
    case "loaded_skills":
      return [];
    case "list_audit":
      return [];
    case "get_audit_keep_days":
      return null;
    case "set_audit_keep_days":
      return a.days ?? null;
    case "erase_audit_history":
      return 0;
    case "get_chat_approval_mode":
      return state.approval[Number(a.chatId)] ?? approval;
    case "set_chat_approval_mode":
      state.approval[Number(a.chatId)] = String(a.mode);
      return a.mode;
    case "get_default_approval_mode":
      return approval;
    case "update_status":
      return { checking: false, checked: true, downloading: null, available: null, ready: null, error: null, configured: true, autoCheck: true, currentVersion: "0.6.5" };
    case "stop_hotkey_status":
      // The app's own default (src-tauri/src/hotkey.rs), which the shortcut sheet's row draws as keys.
      return { accelerator: "Control+Alt+Backspace", registered: true, error: null };
    case "usage_now":
      return {
        graphics: { kind: "value", value: { name: "Radeon RX 7600", busyPercent: { kind: "value", value: 4 }, memoryUsedBytes: { kind: "value", value: 5.6e9 }, memoryTotalBytes: 8589934592 } },
        processorPercent: { kind: "value", value: 7 },
        threads: 16,
        memory: { kind: "value", value: { usedBytes: 14.2e9, totalBytes: 34359738368 } },
        unified: false,
      };
    case "artifact_isolation":
      return { state: "proven" };
    case "list_sources":
      return [];
    // The panel beside the chat, one answer per tab: no artifacts (unless `?artifacts=1`) and no
    // task yet, no pinned instructions, and what the next request would hold.
    case "list_artifacts":
      return artifacts ? listArtifacts(Number(a.chatId)) : [];
    case "get_artifact":
      if (!artifacts) throw artifactNotFound("artifact");
      return getArtifact(Number(a.chatId), Number(a.id), a.version === null || a.version === undefined ? null : Number(a.version));
    case "get_task":
      return null;
    case "list_pins":
      return { pins: [], max: 20, maxChars: 1000 };
    case "inspect_context":
      return {
        model: "Qwen3-8B-Q4_K_M.gguf",
        totals: { tokens: 1432, exact: true, nCtx: 16384, budget: 14336, trigger: 12288, tools: null, pinned: { used: 0, allowed: 1638 } },
        sections: [
          { id: "system", title: "System prompt", detail: "The app's own instructions", tokens: 212, text: "You are a helpful assistant." },
          { id: "messages", title: "Messages", detail: "2 messages", tokens: 1220, text: "user: The download queue in our app is one big loop…" },
        ],
        nextDrop: "Nothing is left out yet.",
        refusal: null,
        notes: [],
      };
    // [0.5.0 E1.1] Settings → Reverse engineering with nothing installed: each row has Download, and
    // Download asks its question (the longest words of the Settings dialogs, with licence links).
    case "reverse_status":
      return REVERSE_STATUS;
    case "reverse_dropped": {
      if (!dropped) return null;
      const paths = (a.paths as string[] | undefined) ?? [];
      const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
      return {
        installed: true,
        groupOn: false,
        items: paths.map((path, i) => (i === 0 ? { kind: "insert", path, fileName: fileName(path) } : { kind: "addFolder", fileName: fileName(path) })),
      };
    }
    // Who uses the loaded model, for the waiting line (`?wait=line`): one reply being written.
    // [1.1.0 V7] Not with `?compare=reasoning`: a model switch in Compare then asks nothing.
    case "model_busy":
      return {
        chatTurns: new URLSearchParams(location.search).get("compare") === "reasoning" ? 0 : 1,
        modelChecks: 0,
        otherApps: 0,
        pairedComputers: connectFlag === "busy" ? 1 : 0,
      };
    // Read by the chat screen; nothing on the screens taken depends on them.
    case "share_status":
      return {
        enabled: false,
        port: null,
        listening: false,
        error: null,
        refused: 0,
        inUse: false,
        modelCtx: 32768,
      };
    // Settings → Git, Search and Skills; with `?empty=1` nothing is saved or installed yet.
    case "git_info":
      return {
        backend: empty ? "libgit2" : "system",
        notice: empty ? "Git is not installed on this computer, so the built-in one is used. Push and commit work, hooks do not run." : null,
        tokenHosts: empty ? [] : ["github.com", "git.example.org"],
        identity: { name: empty ? "" : "Ada", email: empty ? "" : "ada@example.org" },
      };
    case "get_search_settings":
      return { provider: "duckduckgo", searxngUrl: "", pages: 3, versionMatching: true, braveKeySet: false, tavilyKeySet: false };
    case "list_skills":
      return {
        skills: empty
          ? []
          : [
              { name: "release-notes", description: "Writes release notes from the commits since the last tag.", dir: "/data/skills/release-notes", enabled: true, shared: false, license: "MIT", compatibility: null, allowedTools: ["git", "file"], warnings: [] },
              { name: "data-check", description: "Looks through a table for missing and doubled values.", dir: "/shared/skills/data-check", enabled: false, shared: true, license: null, compatibility: null, allowedTools: [], warnings: ["The description is longer than advised."] },
            ],
        problems: [],
        sharedEnabled: !empty,
        sharedPath: null,
        folder: null,
      };
    // [0.5.0 D1.1] Settings for this model, with `?modelsettings=1`: the facts for the saved choices, or
    // for the unsaved ones the panel asks about (`overrides`); Save keeps them, Reset forgets them.
    case "model_load_info":
      return modelSettingsOn ? modelLoadInfoFor(String(args?.path), (args?.overrides as ModelLoadSettings | undefined) ?? null) : null;
    case "set_model_load_settings":
      return modelSettingsOn ? saveModelOverrides(String(args?.path), args?.overrides as ModelLoadSettings) : null;
    case "reset_model_load_settings":
      return modelSettingsOn ? resetModelOverrides(String(args?.path)) : null;
    case "download_speedup_file":
      markPreviewSpeedupDownloaded();
      return "speedup-group";
    case "forget_unreadable_speedup_file":
      forgetPreviewSpeedupUnreadable();
      return true;
    case "test_engine_speeds": {
      if (speedtestFlag === "running") {
        void emit("engine-speed-progress", { backend: "vulkan", step: 1, total: 2 });
        return await new Promise((resolve) => {
          cancelPreviewSpeedtest = () => {
            cancelPreviewSpeedtest = null;
            resolve({
              path: String(a.path ?? ""),
              results: [],
              repliesVerdict: { kind: "none" },
              readingVerdict: { kind: "none" },
              stopped: true,
            });
          };
        });
      }
      void emit("engine-speed-progress", { backend: "vulkan", step: 1, total: 2 });
      void emit("engine-speed-progress", { backend: "rocm", step: 2, total: 2 });
      return {
        path: String(a.path ?? ""),
        results: [
          { backend: "vulkan", replyTps: 48.0, promptTps: 410.0 },
          { backend: "rocm", replyTps: 56.0, promptTps: 520.0 },
        ],
        repliesVerdict: { kind: "faster", engine: "rocm", percent: 17 },
        readingVerdict: { kind: "faster", engine: "rocm", percent: 27 },
        stopped: false,
      };
    }
    case "stop_engine_speed_test":
      cancelPreviewSpeedtest?.();
      return null;
    case "list_network_contacts": {
      if (new URLSearchParams(location.search).get("contacts") === "empty") return [];
      const now = Date.now();
      return [
        {
          atMs: now - 120_000,
          reason: "ModelSearchAndDownload",
          scheme: "https",
          host: "huggingface.co",
          port: 443,
          count: 3,
        },
        {
          atMs: now - 540_000,
          reason: "UpdateCheck",
          scheme: "https",
          host: "github.com",
          port: 443,
          count: 1,
        },
        {
          atMs: now - 900_000,
          reason: "ReadingSources",
          scheme: "https",
          host: "docs.example-very-long-documentation-host-name.org",
          port: 443,
          count: 2,
        },
      ];
    }
    // [0.6.0 CN1] Connect Part 1 commands (Settings → My computers, pairing, remote load).
    case "connect_status":
      if (connectFlag === "pair-request" && !pairRequestEmitted) {
        pairRequestEmitted = true;
        window.setTimeout(() => {
          void emit("connect:pair-request", { name: "MacBook Air", check: "42 91" });
        }, 120);
      }
      return connectStatusSnapshot();
    case "set_connect_sharing": {
      connectState.sharing = Boolean(a.on);
      connectState.firstNoticeSeen = true;
      if (!connectState.sharing) connectState.usingNow = [];
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "set_connect_name": {
      const cleaned = String(a.name ?? "").trim();
      if (!cleaned) {
        throw { code: "bad_request", message: "Give this computer a name.", nextStep: "", detail: "" };
      }
      connectState.name = cleaned;
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "set_connect_options": {
      const patch = (a.options ?? a) as { allowRemoteLoad?: boolean; autoStopMinutes?: number; keepAwake?: boolean };
      if (typeof patch.allowRemoteLoad === "boolean") connectState.allowRemoteLoad = patch.allowRemoteLoad;
      if (typeof patch.autoStopMinutes === "number") connectState.autoStopMinutes = patch.autoStopMinutes;
      if (typeof patch.keepAwake === "boolean") connectState.keepAwake = patch.keepAwake;
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "set_connect_relay": {
      const kind = String(a.kind ?? "off") as "off" | "n0" | "own";
      if (kind === "off") {
        connectState.relay = { kind: "off", region: null, url: null, state: "off", failure: null };
      } else if (kind === "n0") {
        connectState.relayNoticeSeen = true;
        connectState.relay = {
          kind: "n0",
          region: (a.region ?? "euc1") as "use1" | "usw1" | "euc1" | "aps1",
          url: null,
          state: "ready",
          failure: null,
        };
      } else {
        connectState.relayNoticeSeen = true;
        connectState.relay = {
          kind: "own",
          region: null,
          url: String(a.url ?? "https://relay.example.com"),
          state: "ready",
          failure: null,
        };
      }
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "connect_stop_now": {
      connectState.sharing = false;
      connectState.usingNow = [];
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "connect_pair_open": {
      connectState.firstNoticeSeen = true;
      connectState.window = {
        qr: previewQrMatrix(),
        text: PREVIEW_QR_TEXT,
        code: "482 193",
        expiresAt: Math.floor(Date.now() / 1000) + 300,
      };
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return connectState.window;
    }
    case "connect_pair_cancel": {
      connectState.window = undefined;
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return null;
    }
    case "connect_pair_answer": {
      const accepted = Boolean(a.accept);
      void emit("connect:pair-result", {
        ok: accepted,
        ...(accepted ? { name: "MacBook Air" } : { reason: "declined" }),
      });
      return null;
    }
    case "connect_pair_list_nearby":
      return [{ id: PREVIEW_HOST_ID, name: "Desk PC" }];
    case "connect_pair_with_qr":
    case "connect_pair_with_code": {
      const res = { ok: true, name: "Desk PC", check: "42 91" };
      void emit("connect:pair-result", res);
      return res;
    }
    case "connect_scan_begin":
    case "connect_scan_end":
      return null;
    case "connect_scan_frame":
      return { text: null };
    case "connect_remove": {
      const id = String(a.id ?? "");
      connectState.devices = connectState.devices.filter((d) => d.id !== id);
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "connect_set_device_allowed": {
      const id = String(a.id ?? "");
      connectState.devices = connectState.devices.map((d) =>
        d.id === id
          ? {
              ...d,
              ...(typeof a.canUseMine === "boolean" ? { canUseMine: a.canUseMine } : {}),
              ...(typeof a.iUseTheirs === "boolean" ? { iUseTheirs: a.iUseTheirs } : {}),
              ...(typeof a.lendMemory === "boolean" ? { lendMemory: a.lendMemory } : {}),
              ...(typeof a.borrowMemory === "boolean" ? { borrowMemory: a.borrowMemory } : {}),
            }
          : d,
      );
      const snap = connectStatusSnapshot();
      void emit("connect:status", snap);
      return snap;
    }
    case "connect_list_engines": {
      return {
        voice: [{ id: "catalog:kokoro", name: "Kokoro", voices: ["af_heart"], defaultVoice: "af_heart" }],
        studio: [],
      };
    }
    case "connect_clear_rpc_cache":
      return 0;
    case "connect_load_on": {
      const id = String(a.id ?? "");
      const key = String(a.key ?? "");
      const dev = connectState.devices.find((d) => d.id === id);
      const chosen = dev?.link.canLoad?.find((c) => c.key === key);
      if (dev && chosen && dev.link.state === "connected") {
        dev.link = { ...dev.link, model: { name: chosen.name, ctx: 32768 } };
        void emit("connect:status", connectStatusSnapshot());
        return { ok: true };
      }
      return { ok: false, reason: "not_allowed" };
    }
    // [0.6.5 C5] Saved prompts & MCP prompts/resources.
    case "list_saved_prompts":
      return wave3State.savedPrompts;
    case "save_saved_prompt": {
      const p = (a.prompt as Record<string, unknown> | undefined) ?? {};
      const id = typeof p.id === "string" && p.id ? p.id : `sp_mock_${++wave3State.nextPromptId}`;
      const saved = {
        id,
        name: String(p.name ?? "Prompt"),
        text: String(p.text ?? ""),
        modelRef: typeof p.modelRef === "string" ? p.modelRef : null,
        systemPrompt: typeof p.systemPrompt === "string" ? p.systemPrompt : null,
        tools: Array.isArray(p.tools) ? (p.tools as string[]) : null,
        starterKey: typeof p.starterKey === "string" ? p.starterKey : null,
      };
      const idx = wave3State.savedPrompts.findIndex((x) => x.id === id);
      if (idx >= 0) wave3State.savedPrompts[idx] = saved;
      else wave3State.savedPrompts.push(saved);
      return saved;
    }
    case "delete_saved_prompt": {
      const id = String(a.id ?? "");
      wave3State.savedPrompts = wave3State.savedPrompts.filter((x) => x.id !== id);
      return null;
    }
    case "restore_starter_prompts":
      wave3State.savedPrompts = defaultSavedPrompts();
      return wave3State.savedPrompts;
    case "list_prompt_tools":
      return [
        { exposed: "read_file", server: "files", original: "read_file", description: "Read a file", enabledInChat: true, available: true, ready: true, builtin: true, companion: false, changed: false, shown: true, tokenEstimate: 120, guideTokens: 0, schemaError: null },
        { exposed: "load_skill", server: "skills", original: "load_skill", description: "Load a skill", enabledInChat: true, available: true, ready: true, builtin: true, companion: false, changed: false, shown: true, tokenEstimate: 90, guideTokens: 0, schemaError: null },
      ];
    case "start_chat_with_prompt": {
      const id = String(a.id ?? "");
      const found = wave3State.savedPrompts.find((x) => x.id === id);
      const now = Date.now();
      const chatId = 9000 + state.createdChats.length + 1;
      // [1.1.0 V6] As the backend does: the fallback takes the place of a model that is not listed.
      const own = found?.modelRef ?? null;
      const fallback = (a.fallbackModelRef as string | null | undefined) || null;
      const listed = own !== null && MODEL_OPTIONS.some((o) => o.ref === own);
      const modelRef = listed ? own : fallback === own ? null : fallback;
      const created = { id: chatId, title: "New chat", updatedAt: now, modelRef };
      state.createdChats.unshift(created);
      state.chatModel[chatId] = modelRef;
      return {
        id: chatId,
        title: created.title,
        modelRef,
        systemPrompt: found?.systemPrompt ?? null,
        leafMessageId: null,
        createdAt: now,
        updatedAt: now,
        thinking: true,
        thinkingLevel: null,
        projectId: null,
      };
    }
    case "list_mcp_prompts":
      return [
        {
          server: "docs",
          name: "review_pr",
          title: "Review PR",
          description: "Review a pull request diff for risks",
          arguments: [{ name: "pr", description: "PR number", required: true }],
        },
      ];
    case "preview_mcp_prompt": {
      const server = String(a.server ?? "docs");
      const name = String(a.name ?? "prompt");
      return {
        previewId: `prev_${++wave3State.nextPreviewId}`,
        server,
        name,
        text: `user: Previewed prompt ${name} from ${server}.`,
        truncated: false,
      };
    }
    case "list_mcp_resources": {
      const q = String(a.query ?? "").toLowerCase();
      const all = [
        { server: "docs", uri: "docs://guide/style", name: "Style guide", description: "Writing conventions", mimeType: "text/markdown" },
      ];
      return q ? all.filter((r) => r.name.toLowerCase().includes(q) || r.uri.toLowerCase().includes(q)) : all;
    }
    case "preview_mcp_resource": {
      const server = String(a.server ?? "docs");
      const uri = String(a.uri ?? "");
      return {
        previewId: `prev_${++wave3State.nextPreviewId}`,
        server,
        name: uri,
        text: `Resource contents for ${uri}`,
        truncated: false,
      };
    }
    // [0.6.5 C3] Projects.
    case "list_projects":
      return wave3State.projects;
    case "create_project": {
      const name = String(a.name ?? "Project").trim();
      const created = {
        id: ++wave3State.nextProjectId,
        name,
        folder: null as string | null,
        defaultModelRef: null as string | null,
        folded: false,
        chats: 0,
        libraryId: null as number | null,
      };
      wave3State.projects.push(created);
      void emit("projects-changed", null);
      return created;
    }
    case "update_project": {
      const id = Number(a.id);
      const patch = (a.patch as Record<string, unknown> | undefined) ?? {};
      let updated = wave3State.projects.find((p) => p.id === id);
      if (updated) {
        if (typeof patch.name === "string") updated.name = patch.name.trim();
        if ("defaultModelRef" in patch) {
          updated.defaultModelRef = typeof patch.defaultModelRef === "string" ? patch.defaultModelRef : null;
        }
        if (typeof patch.folded === "boolean") updated.folded = patch.folded;
        if (typeof patch.ownLibrary === "boolean") {
          updated.libraryId = patch.ownLibrary ? (updated.libraryId ?? id + 100) : null;
        }
        updated = { ...updated };
        wave3State.projects = wave3State.projects.map((p) => (p.id === id ? updated! : p));
        void emit("projects-changed", null);
      }
      return updated ?? null;
    }
    case "delete_project": {
      const id = Number(a.id);
      wave3State.projects = wave3State.projects.filter((p) => p.id !== id);
      for (const [chatId, pid] of Object.entries(wave3State.chatProject)) {
        if (pid === id) delete wave3State.chatProject[Number(chatId)];
      }
      void emit("projects-changed", null);
      return null;
    }
    case "set_chat_project": {
      const chatId = Number(a.chatId);
      const pid = a.projectId == null ? null : Number(a.projectId);
      wave3State.chatProject[chatId] = pid;
      void emit("projects-changed", null);
      return {
        id: chatId,
        title: CHATS.find((c) => c.id === chatId)?.title ?? "Chat",
        modelRef: state.chatModel[chatId] ?? null,
        systemPrompt: null,
        leafMessageId: null,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        thinking: true,
        thinkingLevel: null,
        projectId: pid,
      };
    }
    case "approve_project_folder": {
      const id = Number(a.id);
      const p = wave3State.projects.find((x) => x.id === id);
      if (!p) return null;
      p.folder = `/home/me/Projects/${p.name.toLowerCase().replace(/\s+/g, "-")}`;
      void emit("projects-changed", null);
      return { ...p };
    }
    case "remove_project_folder": {
      const id = Number(a.id);
      const p = wave3State.projects.find((x) => x.id === id);
      if (!p) return null;
      p.folder = null;
      void emit("projects-changed", null);
      return { ...p };
    }
    case "list_project_tools":
      return [
        { exposed: "read_file", server: "files", original: "read_file", description: "Read a file", enabledInChat: true, available: true, ready: true, builtin: true, companion: false, changed: false, shown: true, tokenEstimate: 120, guideTokens: 0, schemaError: null },
        { exposed: "run_command", server: "terminal", original: "run_command", description: "Run a shell command", enabledInChat: false, available: true, ready: true, builtin: true, companion: false, changed: false, shown: false, tokenEstimate: 160, guideTokens: 0, schemaError: null },
      ];
    case "set_project_tools":
      return null;
    case "library_status": {
      const libId = Number(a.libraryId ?? 1);
      const mode = new URLSearchParams(location.search).get("library") ?? "reading";
      const folders =
        libId === 1
          ? [
              { id: 1, name: "Work", path: "/home/me/Documents/Work", ready: 812, skipped: 10, failed: 4, missing: false },
              { id: 2, name: "Notes", path: "/home/me/Notes", ready: 95, skipped: 0, failed: 0, missing: false },
            ]
          : [];
      return {
        libraryId: libId,
        model:
          mode === "nomodel"
            ? { state: "notOffered" }
            : { state: "ready", name: "bge-small-en", size: 134_000_000, dev: false },
        reranker: { state: "notOffered" },
        folders,
        state: mode === "idle" ? "idle" : mode === "nomodel" ? "needsModel" : "reading",
        done: mode === "reading" ? 120 : 0,
        total: mode === "reading" ? 900 : 0,
        passages: libId === 1 ? 4820 : 0,
        lastCheckedAt: Date.now() - 120_000,
      };
    }
    case "library_rescan":
    case "library_set_paused": {
      const libId = Number(a.libraryId ?? 1);
      return {
        libraryId: libId,
        model: { state: "ready", name: "bge-small-en", size: 134_000_000, dev: false },
        reranker: { state: "notOffered" },
        folders:
          libId === 1
            ? [
                { id: 1, name: "Work", path: "/home/me/Documents/Work", ready: 812, skipped: 10, failed: 4, missing: false },
                { id: 2, name: "Notes", path: "/home/me/Notes", ready: 95, skipped: 0, failed: 0, missing: false },
              ]
            : [],
        state: cmd === "library_set_paused" && Boolean(a.paused) ? "paused" : "idle",
        done: 0,
        total: 0,
        passages: 4820,
        lastCheckedAt: Date.now(),
      };
    }
    case "library_add_folder":
      return { added: true, refused: null };
    case "library_remove_folder":
    case "library_delete_index":
      return null;
    case "library_files":
      return a.filter === "failed"
        ? [{ docId: 103, folderName: "Work", relPath: "corrupt.pdf", kind: "pdf", state: "failed", reason: null }]
        : [
            { docId: 101, folderName: "Work", relPath: "scanned-receipt.pdf", kind: "pdf", state: "skipped", reason: "scanned" },
            { docId: 102, folderName: "Work", relPath: "protected.docx", kind: "docx", state: "skipped", reason: "locked" },
          ];
    case "library_create":
      return { id: 2 };
    case "library_delete":
    case "library_open_file":
    case "library_show_in_folder":
    case "library_model_remove":
      return null;
    case "library_model_download":
      return "library-dl-1";
    // [0.6.5 E3.6, E5.5, E9.5] Terminal confinement, sealed preview status, synthetic click test.
    case "get_terminal_confinement":
      return { ...previewConfinement };
    case "set_terminal_unconfined": {
      previewConfinement.unconfined = Boolean(a.on);
      const next = { ...previewConfinement };
      void emit("terminal-confinement-changed", next);
      return next;
    }
    case "preview_network_status":
      return { sealed: previewSealed };
    case "test_clicks": {
      const round = Number(a.round ?? 1);
      return {
        answered: true,
        hits: {
          pixels: round <= 2,
          grid1000: true,
          box1000: round <= 3,
          box1000Yx: false,
        },
      };
    }
    // [0.7.0 C10/C14/C15] Compare answers, schedules, Quick ask preview mocks.
    // [1.1.0 V7] `?compare=reasoning`: the answers stream their reasoning (compare.ts).
    case "answer_with":
      return new URLSearchParams(location.search).get("compare") === "reasoning" ? answerWithPreview(a.onEvent) : null;
    case "compare_differences":
    case "quickask_open":
      return null;
    case "schedules_list":
    case "schedule_runs":
      return [];
    case "schedule_save":
      return {
        id: 1,
        name: String(a.input?.name ?? "Task"),
        sourceChatId: a.input?.sourceChatId ?? null,
        prompt: String(a.input?.prompt ?? ""),
        modelRef: "local:preview",
        workingFolder: null,
        rule: a.input?.rule ?? { kind: "daily", weekday: null, hour: 9, minute: 0 },
        paused: false,
        lastRunAt: null,
        createdAt: Date.now(),
        lastRun: null,
        missedRun: null,
      };
    case "schedule_delete":
      return true;
    case "schedule_set_paused":
      return null;
    case "schedule_run_now":
      return { chatId: 1 };
    case "quickask_settings":
      return { shortcut: null, includeCopied: false };
    case "set_quickask_hotkey":
      return { shortcut: (a.combo as string | null) ?? null, includeCopied: false };
    case "set_quickask_include_copied":
      return { shortcut: null, includeCopied: Boolean(a.on) };
    case "handsfree_status":
    case "handsfree_request_permissions":
    case "handsfree_prepare_voice":
    case "handsfree_install_voice":
      return {
        phase: "idle",
        mode: "act",
        speed: "turbo",
        goal: "",
        stepIndex: 0,
        maxSteps: 24,
        caption: "",
        lastLatencyMs: null,
        modelName: "Qwen3-VL-8B-Instruct",
        supportsVision: true,
        computerAvailable: true,
        screenRecordingGranted: true,
        accessibilityGranted: true,
        pendingConfirmation: null,
        pausedReason: null,
        error: null,
        errorCode: null,
        guideMessage: null,
        speakStatus: true,
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
        speechLoaded: true,
        speechLoading: false,
        speechDownloading: false,
        speechOfferName: "Qwen3-ASR 0.6B",
        speechOfferBytes: 640_000_000,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        voiceLoaded: true,
        voiceLoading: false,
        voiceDownloading: false,
        voiceOfferName: "Kokoro Fast",
        voiceOfferBytes: 340_000_000,
      };
    case "handsfree_open":
      return {
        phase: "idle",
        mode: (a.mode as string | null) ?? "act",
        speed: "turbo",
        goal: "",
        stepIndex: 0,
        maxSteps: 24,
        caption: "",
        lastLatencyMs: null,
        modelName: "Qwen3-VL-8B-Instruct",
        supportsVision: true,
        computerAvailable: true,
        screenRecordingGranted: true,
        accessibilityGranted: true,
        pendingConfirmation: null,
        pausedReason: null,
        error: null,
        errorCode: null,
        guideMessage: null,
        speakStatus: true,
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
        speechLoaded: true,
        speechLoading: false,
        speechDownloading: false,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        voiceLoaded: true,
        voiceLoading: false,
        voiceDownloading: false,
      };
    case "handsfree_close":
    case "handsfree_resize":
    case "handsfree_next_guide":
    case "handsfree_open_main":
    case "handsfree_voice_start":
    case "handsfree_voice_append":
    case "handsfree_voice_cancel":
    case "handsfree_speak_cancel":
      return null;
    case "handsfree_speak":
      return new ArrayBuffer(0);
    case "handsfree_voice_commit":
    case "handsfree_voice_transcribe":
      return "Open my downloads folder";
    case "handsfree_start_task":
      return {
        phase: a.mode === "guide" ? "guiding" : "acting",
        mode: a.mode ?? "act",
        speed: a.speed ?? "turbo",
        goal: String(a.goal ?? ""),
        stepIndex: 2,
        maxSteps: 24,
        caption: a.mode === "guide" ? "Click the Models button" : "Opening Settings…",
        lastLatencyMs: 380,
        modelName: "Qwen3-VL-8B-Instruct",
        supportsVision: true,
        computerAvailable: true,
        screenRecordingGranted: true,
        accessibilityGranted: true,
        pendingConfirmation: null,
        pausedReason: null,
        error: null,
        errorCode: null,
        guideMessage: a.mode === "guide" ? "Click the Models button" : null,
        speakStatus: true,
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
        speechLoaded: true,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        voiceLoaded: true,
      };
    case "handsfree_steer":
    case "handsfree_pause":
    case "handsfree_resume":
    case "handsfree_stop":
    case "handsfree_confirm_action":
      return {
        phase: "idle",
        mode: "act",
        speed: "turbo",
        goal: "",
        stepIndex: 0,
        maxSteps: 24,
        caption: "",
        lastLatencyMs: 380,
        modelName: "Qwen3-VL-8B-Instruct",
        supportsVision: true,
        computerAvailable: true,
        screenRecordingGranted: true,
        accessibilityGranted: true,
        pendingConfirmation: null,
        pausedReason: null,
        error: null,
        errorCode: null,
        guideMessage: null,
        speakStatus: true,
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
        speechLoaded: true,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        voiceLoaded: true,
      };
    case "handsfree_list_vision_models":
      return [
        {
          path: "/models/Qwen3-VL-8B-Instruct-Q4_K_M.gguf",
          name: "Qwen3-VL 8B",
          sizeBytes: 5_200_000_000,
          loaded: false,
        },
        {
          path: "/models/Gemma-3-12B-it-Q4_K_M.gguf",
          name: "Gemma 3 12B Vision",
          sizeBytes: 7_400_000_000,
          loaded: false,
        },
      ];
    case "handsfree_load_vision_model":
      return {
        phase: "idle",
        mode: "act",
        speed: "turbo",
        goal: "",
        stepIndex: 0,
        maxSteps: 24,
        caption: "",
        lastLatencyMs: null,
        modelName: "Qwen3-VL 8B",
        supportsVision: true,
        computerAvailable: true,
        screenRecordingGranted: true,
        accessibilityGranted: true,
        pendingConfirmation: null,
        pausedReason: null,
        error: null,
        errorCode: null,
        guideMessage: null,
        speakStatus: true,
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
        speechLoaded: true,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        voiceLoaded: true,
      };
    case "handsfree_settings":
      return {
        shortcut: "Alt+Space",
        defaultMode: "act",
        speed: "turbo",
        pauseOnMouseMove: true,
        confirmSensitive: false,
        speakStatus: true,
        customInstructions: "",
      };
    case "handsfree_set_settings":
      return a.settings;
    case "handsfree_set_hotkey":
      return {
        shortcut: (a.combo as string | null) ?? null,
        defaultMode: "act",
        speed: "turbo",
        pauseOnMouseMove: true,
        confirmSensitive: false,
        speakStatus: true,
        customInstructions: "",
      };
    case "chat_memory_status":
      return { enabled: false, usedBytes: 0, snapshotCount: 0, maxBytes: 4 * 1024 * 1024 * 1024 };
    case "set_chat_memory_enabled":
      return { enabled: Boolean(a.enabled), usedBytes: 0, snapshotCount: 0, maxBytes: 4 * 1024 * 1024 * 1024 };
    case "clear_chat_memory":
      return { enabled: false, usedBytes: 0, snapshotCount: 0, maxBytes: 4 * 1024 * 1024 * 1024 };
    case "mcp_sign_in":
      return "auth.example.com";
    case "mcp_cancel_sign_in":
    case "mcp_sign_out":
      return null;
    case "studio_run": {
      const id = String(a.runId ?? "");
      return studio.runs.find((r) => r.id === id) ?? null;
    }
    case "studio_run_preview":
      return new ArrayBuffer(0);
    case "studio_upscalers":
      return [];
    case "studio_upscaler_download":
      return "dl-upscaler-1";
    case "studio_upscaler_delete":
      return null;
    case "studio_upscale":
      throw { code: "studio_no_upscaler", message: "Make bigger needs an upscaler.", nextStep: "", details: "" };
    case "voice_clip": {
      const id = String(a.id ?? "");
      return voice.clips.find((c) => c.id === id) ?? null;
    }
    case "plugin:event|listen":
    case "plugin:event|unlisten":
    case "plugin:event|emit":
      return null;
  }
  if (!unhandled.has(cmd)) {
    unhandled.add(cmd);
    console.info(`[preview] unhandled command ${cmd}`, args);
  }
  return null;
}

export function installMocks() {
  mockWindows("main");
  mockIPC((cmd, args) => handle(cmd, args as Args), { shouldMockEvents: true });
  (window as unknown as { __preview: unknown }).__preview = {
    unhandled,
    state,
    counters: previewCounters,
    /** Voice's records (the mock's own; `?voice=none` and `?voice=model` choose the state). */
    voice,
    finishVoiceDownload,
    /** Get models (Task W5): a repository's download finished at once. */
    finishVoiceRepoDownload,
    /** Get models (Task VP2): every repository's page read from now on is refused, for want of
     *  a connection ("offline"), a token ("token") or the model's terms ("terms"); `null` reads. */
    refuseVoiceRepo: (how: "offline" | "token" | "terms" | null) => {
      voice.repoRefused = how;
    },
    /** Get models (Task VP2): installed model `id` deleted, as the backend says it. */
    deleteVoiceModel: (id: string) => {
      voice.installed = voice.installed.filter((m) => m.id !== id);
      void emit("voice-models-changed", null);
    },
    /** Making clips (Task W2): a working clip's next piece, its failure, a clip whose sound
     *  cannot be read (`null` clears them), and a held model load let go. */
    stepVoiceClip,
    failVoiceClip,
    failVoiceBytes: (id: string | null) => {
      if (id === null) voice.unreadable.clear();
      else voice.unreadable.add(id);
    },
    releaseVoicePrepare: () => {
      for (const release of voice.releasePrepare.splice(0)) release();
    },
    /** Reading aloud (Task W4): the pieces `&speak=hold` holds are let go. */
    releaseVoiceSpeak: () => {
      for (const held of voice.heldSpeak.splice(0)) held.go();
    },
    /** Files dropped on the window, as the webview reports them (Task W3: *Make a voice*). */
    dropFiles: (paths: string[]) => emit("tauri://drag-drop", { paths, position: { x: 0, y: 0 } }),
    /** Speaking instead of typing (0.4.0): the speech model's download finished at once. */
    finishDictateDownload,
    /** Settings → Browser (0.5.0 E8.3): a held download of the agent's browser goes on. */
    finishBrowserDownload: () => releaseBrowserDownload(false),
    /** Sends an app event, as the backend would (`studio-progress`, `download-progress`…). */
    emit: (event: string, payload: unknown) => emit(event, payload),
  };
}
