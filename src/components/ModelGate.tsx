import { useApp } from "../store/app";
import { holdsModel } from "../store/modelChange";
import { CHAT_WORDS } from "../lib/words";
import { PANEL_BUTTON } from "./studio/styles";
import { visiblePath } from "./FolderChip";
import { localModelName } from "../lib/modelName";
import type { ModelOption } from "../lib/types";

/** [0.4.0 A3] The name a model goes by here, as the header and the reply byline name it: its
 *  catalog name when the model list gives one (B5), else its file's name, made visible. */
export function modelLabel(path: string, options: ModelOption[] = []): string {
  return visiblePath(localModelName(path, null, options)?.text ?? path.split(/[\\/]/).pop() ?? path);
}

/**
 * [0.4.0 A3] Above the message box when the chat's model is not the one the app holds: one
 * button loads it ("Load b.gguf", what the header's Load does), and when another model is
 * loaded or loading, a second one keeps the model that is there ("Continue with a.gguf"): the
 * chat's model changes to it from then on and nothing is loaded. Nothing shows for a chat whose
 * own model is held (ready, loading or failed: the header says so), for one on an endpoint,
 * for a file this version cannot open, or while a switch to its model is on its way.
 */
export function ModelGate(props: { modelRef: string | null; cantOpen: boolean; switching: boolean }) {
  const runtime = useApp((s) => s.runtime);
  const pickModel = useApp((s) => s.pickModel);
  const options = useApp((s) => s.modelOptions);
  const { modelRef } = props;
  if (!modelRef?.startsWith("local:") || !runtime || props.cantOpen || props.switching) return null;
  const path = modelRef.slice(6);
  const nothingLoaded = runtime.state === "stopped";
  const otherModel =
    !nothingLoaded &&
    !holdsModel(runtime, path) &&
    (runtime.state === "ready" || runtime.state === "starting" || runtime.state === "failed");
  if (!nothingLoaded && !otherModel) return null;
  const name = modelLabel(path, options);
  // The model that stays loaded; none when the other one failed to load or is on its way out.
  const keep =
    otherModel && (runtime.state === "ready" || runtime.state === "starting") ? runtime.modelPath : null;
  const g = CHAT_WORDS.modelGate;
  return (
    <div className="mx-auto w-full max-w-4xl px-4 pb-1">
      <div
        role="group"
        aria-label={g.group}
        data-model-gate
        className="-m-0.5 flex max-h-[35vh] flex-wrap items-center gap-2 overflow-y-auto p-0.5 text-sm text-fg-muted"
      >
        <span className="[@media(max-height:28rem)]:sr-only">{g.notLoaded(name)}</span>
        <button type="button" title={g.loadHint(name)} onClick={() => void pickModel(modelRef)} className={PANEL_BUTTON}>
          {g.load(name)}
        </button>
        {keep && (
          <button
            type="button"
            title={g.continueHint(modelLabel(keep, options))}
            onClick={() => void pickModel(`local:${keep}`)}
            className={PANEL_BUTTON}
          >
            {g.continueWith(modelLabel(keep, options))}
          </button>
        )}
      </div>
    </div>
  );
}
