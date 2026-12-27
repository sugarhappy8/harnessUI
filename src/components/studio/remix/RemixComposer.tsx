import { useMemo, useRef, useState } from "react";
import clsx from "clsx";
import {
  ArrowLeftRight,
  AudioLines,
  Camera,
  Clapperboard,
  Download,
  Film,
  ImagePlus,
  Layers,
  Sparkles,
  Volume2,
  Wand2,
  X,
} from "lucide-react";
import { STUDIO_REMIX } from "../../../lib/words";
import { composeRemixPrompt, matchingRemixModels, useRemix } from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import { readImage } from "../../Composer";
import { CheckboxField } from "../../ui/CheckboxField";
import { SelectField } from "../../ui/SelectField";
import { FOCUS_RING } from "../../ui/styles";
import { Tip } from "../../ui/Tip";
import * as api from "../api";
import { AUDIO_TYPES, PICTURE_TYPES, RefThumb, VIDEO_TYPES } from "../RefTray";
import { CARD_BUTTON, PICTURE_TILE } from "../styles";
import type { RefItem, RemixFlowMode, RemixIngredient } from "../types";

const MODES: readonly { id: RemixFlowMode; icon: typeof Layers }[] = [
  { id: "ingredients", icon: Layers },
  { id: "frames", icon: Clapperboard },
  { id: "motion", icon: Film },
  { id: "sound", icon: AudioLines },
  { id: "image", icon: Wand2 },
];

const MAX_MEDIA_BYTES = 100 * 1024 * 1024;

/** Bottom docked Google Flow creation workbench with 5 Flow modes, Camera/Framing/Sound director pills,
 *  smart model selection, and 1-click "Get recommended model" jump into Get models. */
export function RemixComposer(props: {
  visualBible: string;
  ingredients: RemixIngredient[];
  onError(e: unknown): void;
  onNotice(msg: string): void;
}) {
  const local = useStudio((s) => s.local);
  const endpoints = useStudio((s) => s.endpoints);
  const openModelsForCapability = useStudio((s) => s.openModelsForCapability);

  const mode = useRemix((s) => s.mode);
  const setMode = useRemix((s) => s.setMode);
  const prompt = useRemix((s) => s.prompt);
  const setPrompt = useRemix((s) => s.setPrompt);
  const includeBible = useRemix((s) => s.includeBible);
  const camera = useRemix((s) => s.camera);
  const setCamera = useRemix((s) => s.setCamera);
  const framing = useRemix((s) => s.framing);
  const setFraming = useRemix((s) => s.setFraming);
  const sound = useRemix((s) => s.sound);
  const setSound = useRemix((s) => s.setSound);
  const activeIngredientIds = useRemix((s) => s.activeIngredientIds);
  const toggleIngredientActive = useRemix((s) => s.toggleIngredientActive);
  const startFrame = useRemix((s) => s.startFrame);
  const setStartFrame = useRemix((s) => s.setStartFrame);
  const endFrame = useRemix((s) => s.endFrame);
  const setEndFrame = useRemix((s) => s.setEndFrame);
  const swapFrames = useRemix((s) => s.swapFrames);
  const highlightEndFrame = useRemix((s) => s.highlightEndFrame);
  const motionVideo = useRemix((s) => s.motionVideo);
  const setMotionVideo = useRemix((s) => s.setMotionVideo);
  const drivingAudio = useRemix((s) => s.drivingAudio);
  const setDrivingAudio = useRemix((s) => s.setDrivingAudio);
  const selectedModelKey = useRemix((s) => s.selectedModelKey);
  const setSelectedModelKey = useRemix((s) => s.setSelectedModelKey);
  const autoAddOutput = useRemix((s) => s.autoAddOutput);
  const setAutoAddOutput = useRemix((s) => s.setAutoAddOutput);
  const generateShot = useRemix((s) => s.generateShot);

  const [directorOpen, setDirectorOpen] = useState(true);
  const [busy, setBusy] = useState(false);

  const choices = useMemo(() => matchingRemixModels(mode, local, endpoints), [mode, local, endpoints]);
  const chosen = useMemo(
    () => choices.find((c) => c.key === selectedModelKey) ?? choices[0] ?? null,
    [choices, selectedModelKey],
  );
  const activeIngredients = useMemo(
    () => props.ingredients.filter((i) => activeIngredientIds.includes(i.id)),
    [props.ingredients, activeIngredientIds],
  );

  const effectiveSound = mode === "image" ? null : sound;
  const composedPreview = useMemo(
    () =>
      composeRemixPrompt({
        prompt,
        visualBible: props.visualBible,
        includeBible,
        camera,
        framing,
        sound: effectiveSound,
      }),
    [prompt, props.visualBible, includeBible, camera, framing, effectiveSound],
  );

  async function pickSlotFile(
    file: File,
    kind: "image" | "video" | "audio",
    onStored: (ref: RefItem) => void,
  ) {
    try {
      if (kind === "image") {
        const stored = await api.studioAddRef(await readImage(file));
        onStored(stored);
      } else {
        if (file.size === 0 || file.size > MAX_MEDIA_BYTES) {
          throw new Error("Media clips must be between 1 byte and 100 MB.");
        }
        const stored = await api.studioAddMediaRef(await file.arrayBuffer(), kind);
        onStored(stored);
      }
    } catch (e) {
      props.onError(e);
    }
  }

  async function handleGenerate() {
    if (!chosen || busy) return;
    setBusy(true);
    try {
      const run = await generateShot(chosen);
      // `null`: cancelled at its confirmation.
      if (run === null) return;
      const words = STUDIO_REMIX.composer;
      if (mode === "image") props.onNotice(autoAddOutput ? words.startedAsset : words.startedAssetLoose);
      else props.onNotice(autoAddOutput ? words.startedShot : words.startedShotLoose);
    } catch (e) {
      props.onError(e);
    } finally {
      setBusy(false);
    }
  }

  const modeMeta = STUDIO_REMIX.modes[mode];
  const hasDirectorCues = camera !== null || framing !== null || effectiveSound !== null;
  const needRecommended = !chosen || !chosen.supportsRole;

  return (
    <section
      aria-label="Remix shot composer"
      data-remix-composer
      className="flex shrink-0 flex-col gap-2.5 rounded-2xl border border-border bg-surface p-3.5 shadow-soft"
    >
      {/* Flow mode tabs */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div role="group" aria-label="Flow mode" className="flex flex-wrap items-center gap-1">
          {MODES.map(({ id, icon: Icon }) => {
            const active = mode === id;
            const info = STUDIO_REMIX.modes[id];
            return (
              <Tip key={id} content={info.hint}>
                <button
                  type="button"
                  aria-pressed={active}
                  onClick={() => setMode(id)}
                  className={clsx(
                    "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium transition-colors",
                    active
                      ? "border-accent bg-accent/10 text-accent"
                      : "border-border bg-bg text-fg-muted hover:border-border-strong hover:text-fg",
                    FOCUS_RING,
                  )}
                >
                  <Icon size={12} aria-hidden />
                  {info.short}
                </button>
              </Tip>
            );
          })}
        </div>

        <button
          type="button"
          aria-expanded={directorOpen}
          onClick={() => setDirectorOpen((v) => !v)}
          className={clsx(
            "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium transition-colors",
            hasDirectorCues
              ? "border-accent/50 bg-accent/10 text-accent"
              : "border-border bg-bg text-fg-muted hover:text-fg",
            FOCUS_RING,
          )}
        >
          <Camera size={12} aria-hidden />
          Director controls
          {hasDirectorCues && (
            <span className="rounded-full bg-accent px-1.5 text-xs text-white">
              {[camera, framing, effectiveSound].filter(Boolean).length}
            </span>
          )}
        </button>
      </div>

      {/* Mode-specific slots & active ingredient chips */}
      <div className="flex flex-wrap items-center gap-2">
        {mode === "frames" && (
          <>
            <SlotTile
              label={STUDIO_REMIX.composer.startFrame}
              kind="image"
              item={startFrame}
              onFile={(f) => void pickSlotFile(f, "image", (r) => setStartFrame({ ...r, role: "startFrame" }))}
              onClear={() => setStartFrame(null)}
            />
            {(startFrame || endFrame) && (
              <Tip content="Swap start and end frames">
                <button
                  type="button"
                  aria-label="Swap start and end frames"
                  onClick={swapFrames}
                  className={`${CARD_BUTTON} p-1.5`}
                >
                  <ArrowLeftRight size={13} aria-hidden />
                </button>
              </Tip>
            )}
            <SlotTile
              label={STUDIO_REMIX.composer.endFrame}
              kind="image"
              item={endFrame}
              highlighted={highlightEndFrame}
              onFile={(f) => void pickSlotFile(f, "image", (r) => setEndFrame({ ...r, role: "endFrame" }))}
              onClear={() => setEndFrame(null)}
            />
          </>
        )}

        {mode === "motion" && (
          <SlotTile
            label={STUDIO_REMIX.composer.motionVideo}
            kind="video"
            item={motionVideo}
            onFile={(f) => void pickSlotFile(f, "video", (r) => setMotionVideo({ ...r, role: "controlVideo" }))}
            onClear={() => setMotionVideo(null)}
          />
        )}

        {mode === "sound" && (
          <>
            <SlotTile
              label={STUDIO_REMIX.composer.drivingAudio}
              kind="audio"
              item={drivingAudio}
              onFile={(f) => void pickSlotFile(f, "audio", (r) => setDrivingAudio({ ...r, role: "drivingAudio" }))}
              onClear={() => setDrivingAudio(null)}
            />
            <SlotTile
              label={STUDIO_REMIX.composer.portrait}
              kind="image"
              item={startFrame}
              onFile={(f) => void pickSlotFile(f, "image", (r) => setStartFrame({ ...r, role: "startFrame" }))}
              onClear={() => setStartFrame(null)}
            />
          </>
        )}

        {(mode === "ingredients" || mode === "motion" || mode === "image") &&
          activeIngredients.map((ing) => (
            <span
              key={ing.id}
              className="inline-flex items-center gap-1.5 rounded-full border border-accent/40 bg-accent/10 py-0.5 pr-1.5 pl-1 text-xs font-medium text-accent"
            >
              <RefThumb sha256={ing.refSha256} mime={ing.mime} alt={ing.name} className="size-5 rounded-full" />
              @{ing.name}
              <button
                type="button"
                aria-label={`Deactivate ${ing.name}`}
                onClick={() => toggleIngredientActive(ing.id)}
                className={`rounded-full p-0.5 hover:bg-accent/20 ${FOCUS_RING}`}
              >
                <X size={11} aria-hidden />
              </button>
            </span>
          ))}

        {mode === "ingredients" && activeIngredients.length === 0 && (
          <p className="text-xs text-fg-muted">{modeMeta.hint}</p>
        )}
      </div>

      {/* Camera, Framing & Sound Director Bar */}
      {directorOpen && (
        <div
          data-remix-director
          className="flex flex-col gap-1.5 rounded-xl border border-border bg-bg-subtle/70 px-3 py-2"
        >
          <DirectorRow
            label={STUDIO_REMIX.director.camera}
            items={STUDIO_REMIX.director.cameras}
            selected={camera}
            onSelect={(id) => setCamera(camera === id ? null : id)}
          />
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5">
            <DirectorRow
              label={STUDIO_REMIX.director.framing}
              items={STUDIO_REMIX.director.framings}
              selected={framing}
              onSelect={(id) => setFraming(framing === id ? null : id)}
            />
            {mode !== "image" && (
              <DirectorRow
                label={STUDIO_REMIX.director.sound}
                items={STUDIO_REMIX.director.sounds}
                selected={sound}
                onSelect={(id) => setSound(sound === id ? null : id)}
              />
            )}
          </div>
        </div>
      )}

      {/* Shot Prompt Input */}
      <textarea
        rows={2}
        aria-label="Shot prompt"
        placeholder={STUDIO_REMIX.composer.promptPlaceholder}
        value={prompt}
        onChange={(e) => setPrompt(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            if (!chosen || busy || !composedPreview.trim()) return;
            void handleGenerate();
          }
        }}
        className={`w-full resize-none rounded-xl border border-border bg-bg px-3 py-2 text-sm text-fg placeholder:text-fg-muted focus:border-border-strong ${FOCUS_RING}`}
      />

      {/* Model picker + auto-add + Generate */}
      <div className="flex flex-wrap items-center gap-2.5">
        {choices.length > 0 ? (
          <div className="min-w-52 flex-1 max-w-xs">
            <SelectField
              label={STUDIO_REMIX.composer.model}
              hideLabel
              value={chosen?.key ?? null}
              options={choices.map((c) => ({
                value: c.key,
                label: c.label,
                hint: [
                  c.place === "local" ? "Local" : c.providerName,
                  c.hasNativeAudio ? "Audio" : null,
                ]
                  .filter(Boolean)
                  .join(" · "),
              }))}
              onChange={(v) => setSelectedModelKey(v)}
            />
          </div>
        ) : (
          <span className="text-xs font-medium text-warning">{STUDIO_REMIX.composer.noMatchingModel}</span>
        )}

        {needRecommended && (
          <button
            type="button"
            onClick={() =>
              openModelsForCapability(mode === "image" ? "pictures" : "video", modeMeta.capability)
            }
            className={`${CARD_BUTTON} inline-flex items-center gap-1.5 border-accent/40 text-xs font-medium text-accent hover:bg-accent/10`}
          >
            <Download size={13} aria-hidden />
            {STUDIO_REMIX.composer.getRecommended}
          </button>
        )}

        {chosen?.hasNativeAudio && mode !== "image" && (
          <span className="inline-flex items-center gap-1 rounded-full bg-accent/10 px-2 py-0.5 text-xs font-medium text-accent">
            <Volume2 size={12} aria-hidden />
            Stereo audio
          </span>
        )}

        <div className="ml-auto flex flex-wrap items-center gap-3">
          <CheckboxField
            label={
              mode === "image"
                ? STUDIO_REMIX.composer.autoAddIngredient
                : STUDIO_REMIX.composer.autoAddTimeline
            }
            checked={autoAddOutput}
            onChange={setAutoAddOutput}
          />
          <button
            type="button"
            disabled={busy || !chosen || !composedPreview.trim()}
            onClick={() => void handleGenerate()}
            className={`btn-primary inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-sm font-medium disabled:opacity-50 ${FOCUS_RING}`}
          >
            <Sparkles size={15} aria-hidden />
            {busy
              ? STUDIO_REMIX.composer.generating
              : mode === "image"
                ? STUDIO_REMIX.composer.generateAsset
                : STUDIO_REMIX.composer.generate}
          </button>
        </div>
      </div>
    </section>
  );
}

function DirectorRow(props: {
  label: string;
  items: readonly { id: string; label: string }[];
  selected: string | null;
  onSelect(id: string): void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-1">
      <span className="mr-1 text-xs font-medium text-fg-muted">{props.label}</span>
      {props.items.map((item) => {
        const active = props.selected === item.id;
        return (
          <button
            key={item.id}
            type="button"
            aria-pressed={active}
            onClick={() => props.onSelect(item.id)}
            className={clsx(
              "rounded-full border px-2 py-0.5 text-xs font-medium transition-colors",
              active
                ? "border-accent bg-accent/15 text-accent"
                : "border-border bg-surface text-fg-muted hover:border-border-strong hover:text-fg",
              FOCUS_RING,
            )}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}

function SlotTile(props: {
  label: string;
  kind: "image" | "video" | "audio";
  item: RefItem | null;
  highlighted?: boolean;
  onFile(file: File): void;
  onClear(): void;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const accept = props.kind === "video" ? VIDEO_TYPES : props.kind === "audio" ? AUDIO_TYPES : PICTURE_TYPES;
  const Icon = props.kind === "video" ? Film : props.kind === "audio" ? AudioLines : ImagePlus;

  return (
    <div
      className={clsx(
        "relative pr-2.5",
        PICTURE_TILE,
        props.item
          ? "border-border bg-bg pl-1"
          : props.highlighted
            ? "border-dashed border-accent bg-accent/5 pl-2.5 text-accent"
            : "border-dashed border-border-strong pl-2.5 text-fg-muted hover:border-accent hover:text-fg",
      )}
    >
      {props.item ? (
        <RefThumb sha256={props.item.sha256} mime={props.item.mime} alt={props.label} className="size-10 rounded-lg" />
      ) : (
        <Icon size={15} aria-hidden className="shrink-0" />
      )}
      <button
        type="button"
        onClick={() => inputRef.current?.click()}
        className={`text-xs font-medium whitespace-nowrap ${FOCUS_RING}`}
      >
        {props.label}
      </button>
      {props.item && (
        <button
          type="button"
          aria-label={`Clear ${props.label}`}
          onClick={props.onClear}
          className={`rounded-full p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
        >
          <X size={13} aria-hidden />
        </button>
      )}
      <input
        ref={inputRef}
        type="file"
        accept={accept}
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) props.onFile(f);
          e.target.value = "";
        }}
      />
    </div>
  );
}
