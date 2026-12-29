// [0.7.0 B10] Unified empty-chat / welcome surface: greeting, conditional model card, and promises.
import { FolderOpen, Globe, HardDrive, ShieldCheck, WifiOff } from "lucide-react";
import { COMPOSER_ACTION_WORDS, EMPTY } from "../lib/words";
import { useApp } from "../store/app";
import { BrandMark } from "./Brand";
import { CHAT_COLUMN } from "./chatStyles";
import { visiblePath } from "./FolderChip";
import { GHOST_BUTTON, NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { Scene } from "./light/Scene";
import { FOCUS_RING } from "./ui/styles";

/** Shown only while no local model is ready or loading (0.7.0 B10.3). */
function ModelCard(props: { onOpenModels: () => void; gated: boolean }) {
  const runtime = useApp((s) => s.runtime);
  const options = useApp((s) => s.modelOptions);
  const pickModel = useApp((s) => s.pickModel);
  const openModelFile = useApp((s) => s.openModelFile);

  if (runtime?.state === "ready" || runtime?.state === "starting") {
    return null;
  }

  const recent = options.filter((o) => !o.cantOpen).slice(0, 3);
  return (
    <div data-empty-model-card className={`${NOTICE_CARD} flex w-full flex-wrap items-center gap-x-5 gap-y-3 ${props.gated ? "@max-[26rem]/empty:hidden" : ""}`}>
      {/* Beside the words or not at all: above them it would push the message box, and what it says
          about the approval mode, out of a small window. */}
      <div className="shrink-0 @max-[26rem]/empty:hidden">
        <Scene name={recent.length > 0 ? "computers" : "downloads"} size="sm" />
      </div>
      <div className="flex min-w-56 flex-1 flex-col gap-2">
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

/** The greeting above the message box, on the same left edge as the box under it. `gate`: the
 *  card under this is about the chat's own model (ModelGate.tsx). One that did not load has every
 *  way on there; one that is not loaded has Load it, which is enough in a narrow chat. */
export function EmptyState(props: { gate?: "failed" | "notLoaded" | null } = {}) {
  const openModels = () => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }));
  return (
    <div data-empty-state className="@container/empty w-full px-4 pt-6 pb-4">
      <div className={`mx-auto flex w-full ${CHAT_COLUMN} flex-col items-start gap-5`}>
        <div className="enter flex flex-col items-start gap-3">
          <BrandMark size={40} />
          <h1 className="mt-1 text-hero">{EMPTY.greeting}</h1>
          <p className="max-w-xl text-[0.9375rem] text-fg-muted">{EMPTY.lead}</p>
        </div>
        {props.gate !== "failed" && <ModelCard onOpenModels={openModels} gated={props.gate === "notLoaded"} />}
      </div>
    </div>
  );
}

const FOOT_LINK = `-ml-2 rounded-md px-2 py-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`;

/** Under the starters: what the app promises, and the three ways to find the rest of it. */
export function EmptyFoot() {
  return (
    <div data-empty-foot className="mt-5 flex flex-wrap items-center justify-between gap-x-6 gap-y-2 text-xs text-fg-muted">
      <ul className="flex flex-wrap items-center gap-x-5 gap-y-1">
        <li className="flex items-center gap-1.5">
          <ShieldCheck size={13} className="shrink-0" aria-hidden /> {EMPTY.promiseAsks}
        </li>
        <li className="flex items-center gap-1.5">
          <WifiOff size={13} className="shrink-0" aria-hidden /> {EMPTY.promiseOffline}
        </li>
      </ul>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <button type="button" onClick={() => window.dispatchEvent(new Event("app:open-palette"))} className={FOOT_LINK}>
          Quick actions
        </button>
        <button type="button" onClick={() => window.dispatchEvent(new Event("app:open-slash"))} className={FOOT_LINK}>
          {COMPOSER_ACTION_WORDS.whatCanItDo}
        </button>
        <button type="button" onClick={() => window.dispatchEvent(new Event("app:open-shortcuts"))} className={FOOT_LINK}>
          {COMPOSER_ACTION_WORDS.shortcuts}
        </button>
      </div>
    </div>
  );
}
