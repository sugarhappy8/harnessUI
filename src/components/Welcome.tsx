import {
  FileText,
  FolderOpen,
  FolderSearch,
  Globe,
  HardDrive,
  History,
  ShieldCheck,
  Sparkles,
  TerminalSquare,
  WifiOff,
  type LucideIcon,
} from "lucide-react";
import { useApp } from "../store/app";
import { APP_NAME } from "../lib/app";
import { backendWords, COMPOSER_ACTION_WORDS, loadStageWords, readyLine } from "../lib/words";
import { runtimeModelText } from "../lib/modelName";
import { BrandMark } from "./Brand";
import { CHAT_COLUMN } from "./chatStyles";
import { visiblePath } from "./FolderChip";
import { GHOST_BUTTON, NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

/** Things to try. Choosing one writes it into the message box; nothing is sent. The
 *  wording avoids the labels of buttons elsewhere in the app. */
const IDEAS = [
  {
    icon: FolderSearch,
    title: "Understand a project",
    text: "Look through my project folder and explain what it does and how it is organised.",
  },
  {
    icon: TerminalSquare,
    title: "Run and fix",
    text: "Run the tests in my project folder and fix whatever fails.",
  },
  {
    icon: Globe,
    title: "Research on the web",
    text: "Search the web for the latest on this topic and summarise it with sources: ",
  },
  {
    icon: FileText,
    title: "Summarise a document",
    text: "Summarise the document I attach in ten short points.",
  },
];

/** [0.3.0 C3] A card's icon in a soft tile of the accent, as Studio's empty states draw it. */
function Tile(props: { icon: LucideIcon }) {
  const Icon = props.icon;
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent">
      <Icon size={20} aria-hidden />
    </span>
  );
}

/** Puts `text` into the message box (the composer listens for this). */
function compose(text: string) {
  window.dispatchEvent(new CustomEvent("app:compose", { detail: text }));
}

function Ideas() {
  return (
    // [0.3.0 C3] Studio's cards in a grid: two columns where the column is wide enough, one in a
    // narrow window, never three (four ideas, two by two).
    <div className="@container w-full">
      <div className="grid gap-3 @lg:grid-cols-2">
        {IDEAS.map((idea, i) => (
          <button
            key={idea.title}
            type="button"
            onClick={() => compose(idea.text)}
            className={`card-interactive enter flex items-start gap-3.5 rounded-2xl p-3.5 text-left ${FOCUS_RING}`}
            style={{ animationDelay: `${80 + i * 50}ms` }}
          >
            <Tile icon={idea.icon} />
            <span className="flex min-w-0 flex-col gap-0.5">
              <span className="text-title">{idea.title}</span>
              <span className="text-sm text-fg-muted">{idea.text}</span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

/** The model that is loaded, or the ones that can be loaded with one click. */
function ModelCard(props: { onOpenModels: () => void }) {
  const runtime = useApp((s) => s.runtime);
  const options = useApp((s) => s.modelOptions);
  const pickModel = useApp((s) => s.pickModel);
  const openModelFile = useApp((s) => s.openModelFile);

  if (runtime?.state === "ready" || runtime?.state === "starting") {
    const ready = runtime.state === "ready";
    // Plain words (D4): where it runs and how much it remembers, never "vulkan · Vulkan0".
    const where = runtime.backend ? ` on ${backendWords(runtime.backend)}` : "";
    const remembers = runtime.nCtx ? ` · ${readyLine(runtime.nCtx, runtime.ctxSource)}` : "";
    return (
      <div className={`${NOTICE_CARD} flex w-full items-center gap-3.5`}>
        <Tile icon={HardDrive} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-title">
            <bdi dir="ltr">{visiblePath(runtimeModelText(runtime, options))}</bdi>
          </p>
          <p className="flex items-center gap-1.5 text-sm text-fg-muted">
            <span className={"size-2 shrink-0 rounded-full " + (ready ? "bg-success" : "pulse bg-warning")} aria-hidden />
            <span className="truncate">
              {ready
                ? `Ready${where}${remembers}`
                : runtime.loadStage
                  ? `Loading · ${loadStageWords(runtime.loadStage)}`
                  : "Loading…"}
            </span>
          </p>
        </div>
        {ready && runtime.modelPath && (
          // No focus ring of its own: `.btn-primary`'s shadow would cover it, so it keeps the
          // page's focus outline.
          <button
            type="button"
            onClick={() => void pickModel(`local:${runtime.modelPath}`)}
            className={`${PRIMARY_BUTTON} shrink-0`}
          >
            Chat with it
          </button>
        )}
      </div>
    );
  }

  // A model this version can't use is not one click away: the picker lists it with its reason.
  const recent = options.filter((o) => !o.cantOpen).slice(0, 3);
  return (
    <div className={`${NOTICE_CARD} flex w-full items-start gap-3.5`}>
      <Tile icon={recent.length > 0 ? History : Sparkles} />
      <div className="flex min-w-0 flex-1 flex-col gap-2 pt-1">
        <p className="text-title">{recent.length > 0 ? "Pick up where you left off" : "Start with a model"}</p>
        <div className="flex flex-wrap gap-2">
          {recent.map((o) => (
            <button
              key={o.ref}
              type="button"
              onClick={() => void pickModel(o.ref)}
              title={visiblePath(o.label)} // title: shows the whole cut-off name
              className={`flex max-w-full items-center gap-1.5 ${SECONDARY_BUTTON}`}
            >
              {o.source === "local" ? <HardDrive size={14} aria-hidden /> : <Globe size={14} aria-hidden />}
              <bdi dir="ltr" className="truncate">
                {visiblePath(o.label)}
              </bdi>
            </button>
          ))}
          <button
            type="button"
            onClick={() => void openModelFile()}
            className={`flex items-center gap-1.5 ${SECONDARY_BUTTON}`}
          >
            <FolderOpen size={14} aria-hidden /> Open a GGUF file…
          </button>
          <button
            type="button"
            onClick={props.onOpenModels}
            className={recent.length === 0 ? PRIMARY_BUTTON : GHOST_BUTTON}
          >
            Find a model to download
          </button>
        </div>
      </div>
    </div>
  );
}

/** The first thing on screen when no chat is open. */
export function Welcome() {
  const openModels = () => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }));
  return (
    // [0.3.0 C3] The message box's column, so the cards line up with it; short enough to be whole
    // above the box in the window's first size (1200x800), with or without a model loaded.
    // [0.3.0 P1] With room to spare there with nothing loaded (the tallest card), also in the
    // wider fonts of Windows and macOS: the gaps, the mark and the cards' padding a step smaller.
    <div className="flex min-h-full flex-col justify-center px-4 py-3">
      <div className={`mx-auto flex w-full ${CHAT_COLUMN} flex-col items-center gap-3`}>
        <div className="enter flex flex-col items-center gap-2 text-center">
          <BrandMark size={44} glow />
          <h1 className="text-2xl font-semibold tracking-tight">
            What should <span className="brand-text">{APP_NAME}</span> work on?
          </h1>
          <p className="max-w-xl text-sm text-fg-muted">
            Start a new chat or pick one from the list. The model runs on this computer.
          </p>
        </div>
        <ModelCard onOpenModels={openModels} />
        <Ideas />
        <ul className="enter-fade flex flex-wrap items-center justify-center gap-x-5 gap-y-1 text-meta">
          <li className="flex items-center gap-1.5">
            <ShieldCheck size={13} className="shrink-0" aria-hidden /> It asks before it changes anything, unless you
            choose Allow all or Full access.
          </li>
          <li className="flex items-center gap-1.5">
            <WifiOff size={13} aria-hidden /> Works offline, no account
          </li>
        </ul>
      </div>
    </div>
  );
}

/** An open chat with nothing in it yet. */
export function EmptyChat() {
  const modelRef = useApp((s) => s.detail?.chat.modelRef ?? null);
  const hasDetail = useApp((s) => s.detail !== null);
  const needsModel = hasDetail && modelRef === null;
  return (
    <div className="px-4 py-12">
      <div className={`mx-auto flex ${CHAT_COLUMN} flex-col items-center gap-5`}>
        <div className="enter flex flex-col items-center gap-2 text-center">
          <BrandMark size={40} glow />
          <p className="text-title">Send a message to start.</p>
          <p className="text-sm text-fg-muted">Or begin with one of these.</p>
        </div>
        {needsModel && (
          <div className={`${NOTICE_CARD} flex w-full flex-wrap items-center justify-between gap-3`}>
            <div className="flex min-w-0 items-center gap-3">
              <Tile icon={Sparkles} />
              <div className="min-w-0">
                <p className="text-sm font-semibold text-fg">Pick a model for this chat</p>
                <p className="text-xs text-fg-muted">Choose an installed model or download one that fits your computer.</p>
              </div>
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => window.dispatchEvent(new Event("app:choose-model"))}
                className={PRIMARY_BUTTON}
              >
                Choose a model
              </button>
              <button
                type="button"
                onClick={() => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }))}
                className={SECONDARY_BUTTON}
              >
                Find a model to download
              </button>
            </div>
          </div>
        )}
        <Ideas />
        <div className="enter-fade flex flex-wrap items-center justify-center gap-x-4 gap-y-1 text-xs text-fg-muted">
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event("app:open-slash"))}
            className={`rounded-md px-1 py-0.5 text-fg-muted underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
          >
            {COMPOSER_ACTION_WORDS.whatCanItDo}
          </button>
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event("app:open-shortcuts"))}
            className={`rounded-md px-1 py-0.5 text-fg-muted underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
          >
            {COMPOSER_ACTION_WORDS.shortcuts}
          </button>
        </div>
      </div>
    </div>
  );
}
