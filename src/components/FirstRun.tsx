import { useEffect, useState } from "react";
import { ChevronRight, Cpu, Download, FileUp, Globe } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import * as ipc from "../lib/ipc";
import type { CatalogSuggestion, ErrorInfo, FirstRunInfo } from "../lib/types";
import { formatBytes } from "../lib/format";
import { APP_NAME } from "../lib/app";
import { openVoiceModels } from "../lib/openVoice";
import { FIRST_RUN, firstRunDetails, firstRunLead } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { switchModel } from "../store/modelChange";
import { ErrorBanner } from "./ErrorBanner";
import { BrandMark } from "./Brand";
import { QuestionHost } from "./ModelSettings";
import { Outside } from "./models/Compare";
import { LINK_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { RadioField } from "./ui/RadioField";
import { FOCUS_RING } from "./ui/styles";
import { Scene } from "./light/Scene";
import { Skeleton } from "./light/Skeleton";
import { UPDATE_BOX_SPACE } from "./UpdateBox";

function hardwareLine(info: FirstRunInfo): string {
  const h = info.hardware;
  if (h.target === "gpu" && h.gpuName) {
    return `${h.gpuName} with ${formatBytes(h.gpuFreeBytes)} free${h.backend ? ` (${h.backend})` : ""}.`;
  }
  if (h.target === "apple") {
    return `Apple silicon; the GPU can use about ${formatBytes(h.usableBytes)}.`;
  }
  // A Mac with an Intel processor: its graphics are unreliable for this, so the processor is
  // used. Not a missing GPU, so the line does not say one was not found.
  if (h.intelMac) {
    return `Intel Mac: models run on the processor, with ${formatBytes(h.ramAvailableBytes)} of free memory.`;
  }
  return `No supported GPU found; models will run on the CPU with ${formatBytes(h.ramAvailableBytes)} of free memory.`;
}

/**
 * First run (ARCHITECTURE.md 6.3): detect the hardware, suggest a model that fits,
 * and let the user download it, import a file, or connect an endpoint instead.
 */
export function FirstRun(props: { onDone: () => void; onOpenEndpoints: () => void; onOpenModels: () => void }) {
  const [info, setInfo] = useState<FirstRunInfo | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [showAll, setShowAll] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    let alive = true;
    ipc
      .firstRunInfo()
      .then((i) => {
        if (!alive) return;
        setInfo(i);
        // Only a tested pick is preselected; an untested entry never is (ARCHITECTURE.md 11).
        setSelected(i.pick ?? null);
      })
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  /** Runs `action`, then ends first run; an action that resolves `false` was cancelled. Whether
   *  first run ended. */
  async function finish(action: () => Promise<unknown>): Promise<boolean> {
    setBusy(true);
    setError(null);
    try {
      if ((await action()) === false) return false;
      await ipc.completeFirstRun();
      props.onDone();
      return true;
    } catch (err) {
      setError(toErrorInfo(err));
      return false;
    } finally {
      setBusy(false);
    }
  }

  /** Task WW1: a voice model file can't be used from this screen, which has no way to Voice:
   *  first run ends and Voice opens at Get models, where the file can be added. */
  async function skipToVoice() {
    if (await finish(async () => undefined)) openVoiceModels();
  }

  async function importFile() {
    const picked = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "GGUF model", extensions: ["gguf"] }],
    });
    if (typeof picked !== "string") return;
    await finish(async () => {
      const m = await ipc.importModel(picked);
      // With the model's own settings; asks first if another model is busy (D3).
      if (!(await switchModel(useApp.getState().runtime, m.path))) return false;
      // Open a chat with the model, so the first screen after this one is ready to use.
      await useApp.getState().setChatModel(`local:${m.path}`);
    });
  }

  const list: CatalogSuggestion[] = info
    ? showAll
      ? info.suggestions
      : info.suggestions.filter((s) => s.fits).slice(0, 4)
    : [];
  const chosen = info?.suggestions.find((s) => s.id === selected) ?? null;
  // The "not tested" note on a row only means something next to a tested one; with none tested,
  // one notice under the list says it.
  const anyTested = info?.suggestions.some((s) => s.tested) ?? false;

  return (
    <div
      className="flex h-full overflow-y-auto p-6"
      // Room at the end for the update box in the bottom left corner, so the buttons can be
      // scrolled above it (UpdateBox.tsx).
      style={{ paddingBottom: `calc(1.5rem + var(${UPDATE_BOX_SPACE}, 0px))` }}
    >
      {/* [0.5.0 E1.1] Centred by its auto margins, not by the scroller's `items-center`: a card
          taller than the window (the smallest one, or a zoomed one) starts at the top and scrolls,
          where the centring left its top above the start of the scroll, out of reach. */}
      <div className="slab enter m-auto w-full max-w-2xl space-y-5 rounded-2xl p-8">
        <div>
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <BrandMark size={44} />
              <h1 className="mt-4 text-hero">
                Welcome to <span className="brand-text">{APP_NAME}</span>
              </h1>
            </div>
            <Scene name="welcome" className="-mt-3 -mr-2 max-sm:hidden!" />
          </div>
          <p className="mt-1 text-sm text-fg-muted">
            Everything runs on this computer. Pick a model to download, or use one you already have.
          </p>
        </div>
        {error && (
          <ErrorBanner
            // A voice model's file (Task WW4): Voice is offered instead, and the chat can wait.
            error={error.code === "voice_model" ? { ...error, nextStep: FIRST_RUN.chatLater } : error}
            onDismiss={() => setError(null)}
            action={error.code === "voice_model" ? { label: FIRST_RUN.openVoice, onClick: () => void skipToVoice() } : undefined}
          />
        )}
        {info && (
          <p className="niche enter-fade flex items-center gap-2.5 rounded-xl px-3.5 py-2.5 text-sm">
            <Cpu size={17} aria-hidden className="icon-glass shrink-0 text-accent" /> {hardwareLine(info)}
          </p>
        )}
        {/* The place of what this computer has and of the first models, so the card does not grow. */}
        {!info && !error && (
          <div aria-hidden className="space-y-5">
            <Skeleton className="h-10 rounded-xl!" />
            <div className="space-y-2">
              <Skeleton className="h-4 w-36" />
              {[0, 1, 2].map((k) => (
                <Skeleton key={k} className="h-[4.75rem] rounded-xl!" />
              ))}
            </div>
          </div>
        )}
        {info && (
          <div className="enter-fade space-y-2">
            {list.length > 0 ? (
              <RadioField
                label="Suggested models"
                card
                value={selected ?? ""}
                options={list.map((s) => ({
                  value: s.id,
                  label: s.name,
                  description: (
                    <>
                      <span className="block text-sm text-fg">{firstRunLead(s.goodAt, s.totalBytes)}</span>
                      <span className="mt-0.5 block text-xs text-fg-muted">
                        {firstRunDetails(s)}
                        {anyTested && !s.tested && ` · ${FIRST_RUN.untestedRow}`}
                      </span>
                    </>
                  ),
                  extra:
                    selected === s.id ? (
                      <details className="group/fold mt-1.5 pl-6 text-xs text-fg-muted">
                        <summary className={`flex w-fit cursor-pointer list-none items-center gap-1 rounded select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}>
                          <ChevronRight size={13} aria-hidden className="shrink-0 transition-transform group-open/fold:rotate-90" />
                          {FIRST_RUN.details}
                        </summary>
                        <p className="mt-1 font-mono">
                          {s.quant}
                          {s.repo ? ` · ${s.repo}` : ""}
                        </p>
                      </details>
                    ) : undefined,
                }))}
                onChange={setSelected}
              />
            ) : (
              <>
                <p className="text-sm font-medium">Suggested models</p>
                <p className="text-sm text-fg-muted">
                  None of the suggested models fits the free memory on this computer. You can still
                  pick one from the full list, use a smaller model file from this computer, or connect an endpoint.
                </p>
              </>
            )}
            <button type="button" className={`${LINK_BUTTON} -ml-2`} onClick={() => setShowAll((v) => !v)}>
              {showAll ? "Show only models that fit" : "Show all suggestions"}
            </button>
          </div>
        )}
        {chosen?.summary && (
          <figure className="space-y-1 text-xs text-fg-muted">
            <blockquote>
              “<Outside text={chosen.summary} cap={600} />”
            </blockquote>
            <figcaption>{FIRST_RUN.publisherQuote}</figcaption>
          </figure>
        )}
        {info && !info.pick && !anyTested && info.suggestions.some((s) => s.fits) && (
          <p className="text-xs text-fg-muted">{FIRST_RUN.untestedAll}</p>
        )}
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={!chosen || busy}
            onClick={() =>
              void finish(async () => {
                if (chosen && !chosen.installed) await ipc.startCatalogDownload(chosen.id);
                props.onOpenModels();
              })
            }
            className="btn-primary flex items-center gap-1.5 rounded-lg px-4 py-2 text-sm font-medium"
          >
            <Download size={14} aria-hidden />
            {chosen ? (chosen.installed ? `Use ${chosen.name}` : `Download ${chosen.name}`) : "Download"}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void importFile()}
            className={`${SECONDARY_BUTTON} flex items-center gap-1.5 px-4 py-2`}
          >
            <FileUp size={14} aria-hidden /> {FIRST_RUN.fileButton}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void finish(async () => props.onOpenEndpoints())}
            className={`${SECONDARY_BUTTON} flex items-center gap-1.5 px-4 py-2`}
          >
            <Globe size={14} aria-hidden /> Use Ollama, LM Studio or another server
          </button>
          <button
            type="button"
            disabled={busy}
            className={`${SECONDARY_BUTTON} px-4 py-2`}
            onClick={() => void finish(async () => undefined)}
          >
            Skip for now
          </button>
        </div>
        <p className="text-xs text-fg-muted">{FIRST_RUN.afterLine}</p>
      </div>
      <QuestionHost />
    </div>
  );
}
