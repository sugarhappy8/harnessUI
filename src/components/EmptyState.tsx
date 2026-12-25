// [0.7.0 B10] Unified empty-chat / welcome surface: greeting, conditional model card, and promises.
import { FolderOpen, Globe, HardDrive, History, ShieldCheck, Sparkles, WifiOff, type LucideIcon } from "lucide-react";
import { APP_NAME } from "../lib/app";
import { COMPOSER_ACTION_WORDS, EMPTY } from "../lib/words";
import { useApp } from "../store/app";
import { BrandMark } from "./Brand";
import { CHAT_COLUMN } from "./chatStyles";
import { visiblePath } from "./FolderChip";
import { GHOST_BUTTON, NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

function Tile(props: { icon: LucideIcon }) {
  const Icon = props.icon;
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent">
      <Icon size={20} aria-hidden />
    </span>
  );
}

/** Shown only while no local model is ready or loading (0.7.0 B10.3). */
function ModelCard(props: { onOpenModels: () => void }) {
  const runtime = useApp((s) => s.runtime);
  const options = useApp((s) => s.modelOptions);
  const pickModel = useApp((s) => s.pickModel);
  const openModelFile = useApp((s) => s.openModelFile);

  if (runtime?.state === "ready" || runtime?.state === "starting") {
    return null;
  }

  const recent = options.filter((o) => !o.cantOpen).slice(0, 3);
  return (
    <div data-empty-model-card className={`${NOTICE_CARD} flex w-full items-start gap-3.5`}>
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
              className={`flex max-w-full items-center gap-1.5 transition-colors ${SECONDARY_BUTTON}`}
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
            className={`flex items-center gap-1.5 transition-colors ${SECONDARY_BUTTON}`}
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

/** Renders the brand name in accent color inside `EMPTY.greeting`. */
function GreetingHeading() {
  const idx = EMPTY.greeting.indexOf(APP_NAME);
  if (idx === -1) {
    return <h1 className="text-2xl font-semibold tracking-tight">{EMPTY.greeting}</h1>;
  }
  const before = EMPTY.greeting.slice(0, idx);
  const after = EMPTY.greeting.slice(idx + APP_NAME.length);
  return (
    <h1 className="text-2xl font-semibold tracking-tight">
      {before}
      <span className="brand-text">{APP_NAME}</span>
      {after}
    </h1>
  );
}

/** Unified welcome and empty-chat header shown above the centered Composer. */
export function EmptyState() {
  const openModels = () => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }));
  return (
    <div data-empty-state className="w-full px-4 pt-6 pb-3">
      <div className={`mx-auto flex w-full ${CHAT_COLUMN} flex-col items-center gap-4`}>
        <div className="enter flex flex-col items-center gap-2 text-center">
          <BrandMark size={44} glow />
          <GreetingHeading />
          <p className="max-w-xl text-sm text-fg-muted">{EMPTY.lead}</p>
        </div>
        <ModelCard onOpenModels={openModels} />
        <ul className="enter-fade flex flex-wrap items-center justify-center gap-x-5 gap-y-1 text-meta">
          <li className="flex items-center gap-1.5">
            <ShieldCheck size={13} className="shrink-0" aria-hidden /> {EMPTY.promiseAsks}
          </li>
          <li className="flex items-center gap-1.5">
            <WifiOff size={13} aria-hidden /> {EMPTY.promiseOffline}
          </li>
        </ul>
        <div className="enter-fade flex flex-wrap items-center justify-center gap-x-4 gap-y-1 text-xs text-fg-muted">
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event("app:open-palette"))}
            className={`rounded-md px-1 py-0.5 text-fg-muted underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
          >
            Quick actions
          </button>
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
