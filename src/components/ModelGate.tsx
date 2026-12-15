import { useRef } from "react";
import { HardDrive } from "lucide-react";
import { useApp } from "../store/app";
import { holdsModel } from "../store/modelChange";
import { CHAT_WORDS } from "../lib/words";
import { LINK_BUTTON, NOTICE_CARD, PRIMARY_BUTTON } from "./studio/styles";
import { CutName, useCutNames } from "./studio/CutName";
import { CHAT_COLUMN } from "./chatStyles";
import { visiblePath } from "./FolderChip";
import { localModelName } from "../lib/modelName";
import type { ModelOption, RuntimeStatus } from "../lib/types";

/** [0.4.0 A3] The name a model goes by here, as the header and the reply byline name it: its
 *  catalog name when the model list gives one (B5), else its file's name, made visible. */
export function modelLabel(path: string, options: ModelOption[] = []): string {
  return visiblePath(localModelName(path, null, options)?.text ?? path.split(/[\\/]/).pop() ?? path);
}

/** [0.5.0 B3.1] Whether ModelGate shows for this chat: a local model, a runtime, a file this
 *  version can open, no switch on its way, and nothing loaded or another model ready, starting
 *  or failed. Shared with ChatView so the quiet header, placeholder, and main-button precedence
 *  always agree with the card. */
export function gateShows(
  modelRef: string | null,
  runtime: RuntimeStatus | null,
  cantOpen: boolean,
  switching: boolean,
): boolean {
  if (!modelRef?.startsWith("local:") || !runtime || cantOpen || switching) return false;
  const path = modelRef.slice(6);
  const nothingLoaded = runtime.state === "stopped";
  const otherModel =
    !nothingLoaded &&
    !holdsModel(runtime, path) &&
    (runtime.state === "ready" || runtime.state === "starting" || runtime.state === "failed");
  return nothingLoaded || otherModel;
}

/**
 * [0.5.0 B3.1, B3.2] One card above the message box when the chat's local model is not loaded:
 * names the model (middle-cut when long), offers Load it as the main button, and when another
 * model is ready or loading offers "Use <other> instead" as an underlined link.
 */
export function ModelGate(props: { modelRef: string | null; cantOpen: boolean; switching: boolean }) {
  const runtime = useApp((s) => s.runtime);
  const pickModel = useApp((s) => s.pickModel);
  const options = useApp((s) => s.modelOptions);
  const cardRef = useRef<HTMLDivElement>(null);
  const { modelRef } = props;
  const show = gateShows(modelRef, runtime, props.cantOpen, props.switching);
  const path = show && modelRef ? modelRef.slice(6) : null;
  const name = path ? modelLabel(path, options) : "";
  const otherModel =
    show && runtime !== null && runtime.state !== "stopped" && path !== null && !holdsModel(runtime, path);
  const keep =
    otherModel && runtime !== null && (runtime.state === "ready" || runtime.state === "starting")
      ? runtime.modelPath
      : null;
  const keepName = keep ? modelLabel(keep, options) : "";
  const [cut = name] = useCutNames(cardRef, "gate", show ? [name] : [], 40);
  const [keepCut = keepName] = useCutNames(cardRef, "gate-other", keep ? [keepName] : [], 40);

  if (!show || !modelRef) return null;

  const g = CHAT_WORDS.modelGate;
  const [usesBefore = "", usesAfter = ""] = g.uses("\u0000").split("\u0000");
  const [insteadBefore = "", insteadAfter = ""] = g.useInstead("\u0000").split("\u0000");

  return (
    <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
      <div
        ref={cardRef}
        role="group"
        aria-label={g.group}
        data-model-gate
        className={`${NOTICE_CARD} flex flex-wrap items-center gap-x-3 gap-y-2`}
      >
        <span aria-hidden className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent/10 text-accent">
          <HardDrive size={16} />
        </span>
        <p data-gate-text className="flex min-w-0 grow basis-48 items-baseline text-sm">
          <span className="shrink-0 whitespace-pre">{usesBefore}</span>
          <CutName mark="gate" full={name} shown={cut} className="font-medium" />
          <span className="shrink-0 whitespace-pre">{usesAfter}</span>
        </p>
        <div className="flex min-w-0 items-center gap-2">
          <button
            type="button"
            className={`${PRIMARY_BUTTON} shrink-0`}
            title={keep ? g.loadHint(name) : g.loadHintFree(name)}
            onClick={() => void pickModel(modelRef)}
          >
            {g.loadIt}
          </button>
          {keep && (
            <button
              type="button"
              className={`${LINK_BUTTON} min-w-0 max-w-64`}
              aria-label={g.useInstead(keepName)}
              title={g.continueHint(keepName)}
              onClick={() => void pickModel(`local:${keep}`)}
            >
              <span className="flex min-w-0 items-baseline">
                <span className="shrink-0 whitespace-pre">{insteadBefore}</span>
                <CutName mark="gate-other" full={keepName} shown={keepCut} title={null} />
                <span className="shrink-0 whitespace-pre">{insteadAfter}</span>
              </span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
