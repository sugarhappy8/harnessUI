import { useEffect, useRef, useState } from "react";
import { HardDrive, TriangleAlert } from "lucide-react";
import { toErrorInfo, useApp } from "../store/app";
import { holdsModel, switchModel } from "../store/modelChange";
import { CANT_OPEN, CHAT_WORDS, loadStageWords } from "../lib/words";
import { openVoiceModels } from "../lib/openVoice";
import { LINK_BUTTON, NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { CutName, useCutNames } from "./studio/CutName";
import { CHAT_COLUMN } from "./chatStyles";
import { visiblePath } from "./FolderChip";
import { openModelSettings } from "./ModelSettings";
import { chooseAnotherModel, loadFailureOf } from "./RuntimeIndicator";
import { localModelName } from "../lib/modelName";
import type { ModelOption, RuntimeStatus } from "../lib/types";
import { IconTile } from "./light/IconTile";
import { Progress } from "./light/Progress";
import { Tip } from "./ui/Tip";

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
  // [0.6.5 D3.2] After an idle unload the composer stays usable and Send loads the model first,
  // while the header shows how many quiet minutes elapsed with its Load button.
  if (
    runtime.state === "stopped" &&
    runtime.unloadedPath !== null &&
    runtime.unloadReason?.kind === "idle"
  ) {
    return false;
  }
  const nothingLoaded = runtime.state === "stopped";
  const otherModel =
    !nothingLoaded &&
    !holdsModel(runtime, path) &&
    (runtime.state === "ready" || runtime.state === "starting" || runtime.state === "failed");
  return nothingLoaded || otherModel;
}

/** Whether this chat's own model failed to load, which the card below then says. */
export function gateFailed(modelRef: string | null, runtime: RuntimeStatus | null): boolean {
  return runtime?.state === "failed" && modelRef?.startsWith("local:") === true && holdsModel(runtime, modelRef.slice(6));
}

/** The chat's own model did not load: which one, why, and what to do about it, right above the box
 *  the person writes in. It is said once (`alert`), and stands still. */
function LoadFailed(props: { path: string }) {
  const runtime = useApp((s) => s.runtime);
  const options = useApp((s) => s.modelOptions);
  const showError = useApp((s) => s.showError);
  const cantOpen = options.find((o) => o.ref === `local:${props.path}` && o.cantOpen) ?? null;
  if (!runtime) return null;
  const { dead, unreadable, why } = loadFailureOf(runtime, cantOpen);
  const g = CHAT_WORDS.modelGate;
  return (
    <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
      <div role="alert" aria-label={g.group} data-gate-failed className={`${NOTICE_CARD} flex flex-wrap items-center gap-x-3 gap-y-2.5`}>
        <IconTile icon={TriangleAlert} tone="danger" />
        <div className="min-w-0 grow basis-64">
          <p className="text-sm font-semibold wrap-anywhere">{g.failed(modelLabel(props.path, options))}</p>
          {why && (
            // The short words stand for the failure's own long sentence: that is the tooltip.
            <p className="mt-0.5 text-sm wrap-anywhere text-fg-muted" data-gate-why>
              {unreadable && runtime.error?.message ? <Tip content={runtime.error.message}><span tabIndex={0}>{why}</span></Tip> : why}
            </p>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className={SECONDARY_BUTTON} onClick={() => openModelSettings(props.path)}>
            {g.settings}
          </button>
          {cantOpen?.cantOpenWhy === "voice" && (
            <button type="button" className={SECONDARY_BUTTON} onClick={openVoiceModels}>
              {CANT_OPEN.openVoice}
            </button>
          )}
          <button type="button" className={dead ? PRIMARY_BUTTON : SECONDARY_BUTTON} onClick={chooseAnotherModel}>
            {CANT_OPEN.chooseAnother}
          </button>
          {!dead && (
            <button
              type="button"
              className={PRIMARY_BUTTON}
              onClick={() => void switchModel(runtime, props.path).catch((e: unknown) => showError(toErrorInfo(e)))}
            >
              {g.tryAgain}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/**
 * [0.5.0 B3.1, B3.2; 0.6.0 B6.2] One card above the message box when the chat's local model is
 * not loaded: names the model (middle-cut when long), offers Load it as the main button, and when
 * another model is ready or loading offers "Use <other> instead" as an underlined link. After
 * Load it is pressed in this card, the card stays in a loading form with a progress bar, stage
 * and percent until the model is ready, fails, or another chat opens.
 */
export function ModelGate(props: { modelRef: string | null; cantOpen: boolean; switching: boolean }) {
  const runtime = useApp((s) => s.runtime);
  const activeChatId = useApp((s) => s.activeChatId);
  const pickModel = useApp((s) => s.pickModel);
  const options = useApp((s) => s.modelOptions);
  const cardRef = useRef<HTMLDivElement>(null);
  // [0.6.0 B6.2] Set only when Load it in this card is pressed; a load started elsewhere never
  // brings this card back.
  const [pressed, setPressed] = useState<{ chatId: number | null; modelRef: string } | null>(null);
  const { modelRef } = props;
  const localPath = modelRef?.startsWith("local:") ? modelRef.slice(6) : null;
  const pressedHere = pressed !== null && pressed.chatId === activeChatId && pressed.modelRef === modelRef;
  const startingHere =
    pressedHere &&
    localPath !== null &&
    !props.cantOpen &&
    (props.switching || (runtime?.state === "starting" && holdsModel(runtime, localPath)));
  const showGate = gateShows(modelRef, runtime, props.cantOpen, props.switching);
  const visible = showGate || startingHere;

  // Clear `pressed` once the load finishes (ready/failed/stopped after starting) or the chat/model changes.
  useEffect(() => {
    if (!pressed) return;
    let sawStarting = false;
    const rtNow = useApp.getState().runtime;
    const targetPath = pressed.modelRef.startsWith("local:") ? pressed.modelRef.slice(6) : null;
    if (rtNow?.state === "starting" && targetPath !== null && holdsModel(rtNow, targetPath)) {
      sawStarting = true;
    }
    return useApp.subscribe((state, prev) => {
      if (state.activeChatId !== pressed.chatId) {
        setPressed(null);
        return;
      }
      if (state.runtime === prev.runtime) return;
      const rt = state.runtime;
      if (!rt || targetPath === null) {
        setPressed(null);
        return;
      }
      const holds = holdsModel(rt, targetPath);
      if (holds && rt.state === "starting") {
        sawStarting = true;
        return;
      }
      if ((holds && (rt.state === "ready" || rt.state === "failed")) || (sawStarting && rt.state === "stopped")) {
        setPressed(null);
      }
    });
  }, [pressed]);

  const path = visible && localPath ? localPath : null;
  const name = path ? modelLabel(path, options) : "";
  const otherModel =
    showGate && runtime !== null && runtime.state !== "stopped" && path !== null && !holdsModel(runtime, path);
  const keep =
    otherModel && runtime !== null && (runtime.state === "ready" || runtime.state === "starting")
      ? runtime.modelPath
      : null;
  const keepName = keep ? modelLabel(keep, options) : "";
  const [cut = name] = useCutNames(cardRef, "gate", visible ? [name] : [], 40);
  const [keepCut = keepName] = useCutNames(cardRef, "gate-other", keep ? [keepName] : [], 40);

  if (localPath !== null && gateFailed(modelRef, runtime)) return <LoadFailed key={localPath} path={localPath} />;
  if (!visible || !modelRef) return null;

  const g = CHAT_WORDS.modelGate;

  if (startingHere) {
    const mine = localPath !== null && holdsModel(runtime, localPath) && runtime?.state === "starting";
    const pct = mine && runtime.progress != null ? Math.round(runtime.progress * 100) : null;
    const stage = mine && runtime.loadStage ? loadStageWords(runtime.loadStage) : null;
    const [loadBefore = "", loadAfter = ""] = g.loadingTitle("\u0000").split("\u0000");

    return (
      <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
        <div
          ref={cardRef}
          role="group"
          aria-label={g.group}
          data-model-gate
          data-gate-loading
          className={`${NOTICE_CARD} space-y-2`}
        >
          <div className="flex items-center gap-3">
            <IconTile icon={HardDrive} size="sm" />
            <div className="min-w-0 flex-1">
              <p className="flex min-w-0 items-baseline text-sm">
                <span className="shrink-0 whitespace-pre">{loadBefore}</span>
                <CutName mark="gate" full={name} shown={cut} className="font-medium" />
                <span className="shrink-0 whitespace-pre">{loadAfter}</span>
              </p>
              {(stage !== null || pct !== null) && (
                <p data-gate-stage className="text-meta tabular-nums">
                  {stage}
                  {stage && pct !== null ? " · " : ""}
                  {pct !== null ? g.loadingPct(pct) : ""}
                </p>
              )}
            </div>
          </div>
          <Progress value={pct === null ? null : pct / 100} />
        </div>
      </div>
    );
  }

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
        <IconTile icon={HardDrive} size="sm" />
        <p data-gate-text className="flex min-w-0 grow basis-48 items-baseline text-sm">
          <span className="shrink-0 whitespace-pre">{usesBefore}</span>
          <CutName mark="gate" full={name} shown={cut} className="font-medium" />
          <span className="shrink-0 whitespace-pre">{usesAfter}</span>
        </p>
        <div className="flex min-w-0 items-center gap-2">
          <Tip content={keep ? g.loadHint(name) : g.loadHintFree(name)}>
            <button
              type="button"
              className={`${PRIMARY_BUTTON} shrink-0`}
              onClick={() => {
                setPressed({ chatId: activeChatId, modelRef });
                void pickModel(modelRef);
              }}
            >
              {g.loadIt}
            </button>
          </Tip>
          {keep && (
            <Tip content={g.continueHint(keepName)}>
              <button
                type="button"
                className={`${LINK_BUTTON} min-w-0 max-w-64`}
                aria-label={g.useInstead(keepName)}
                onClick={() => void pickModel(`local:${keep}`)}
              >
                <span className="flex min-w-0 items-baseline">
                  <span className="shrink-0 whitespace-pre">{insteadBefore}</span>
                  <CutName mark="gate-other" full={keepName} shown={keepCut} title={null} />
                  <span className="shrink-0 whitespace-pre">{insteadAfter}</span>
                </span>
              </button>
            </Tip>
          )}
        </div>
      </div>
    </div>
  );
}
