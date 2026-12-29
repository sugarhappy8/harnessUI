import { useRef, useState, type CSSProperties, type ReactNode } from "react";
import clsx from "clsx";
import { Popover } from "radix-ui";
import { ArrowLeft, ArrowRight, FastForward, Film, FolderPlus, Scissors, SkipForward, Trash2, Volume2, VolumeX } from "lucide-react";
import { STUDIO_REMIX } from "../../../lib/words";
import { useRemix } from "../../../store/remix";
import { ListMotion } from "../../light/ListMotion";
import { FOCUS_RING } from "../../ui/styles";
import { Tip } from "../../ui/Tip";
import * as api from "../api";
import { BOX, CARD_BUTTON } from "../styles";
import type { RemixClip } from "../types";
import { OutputPreview } from "./GalleryPickerDialog";
import { captureLastFrameFromOutput } from "./ScenePlayer";

function formatTrimBadge(clip: RemixClip): string | null {
  if (clip.trimStartMs === 0 && clip.trimEndMs === null) return null;
  const start = (clip.trimStartMs / 1000).toFixed(1);
  const end = clip.trimEndMs !== null ? `${(clip.trimEndMs / 1000).toFixed(1)}s` : "end";
  return `${start}s – ${end}`;
}

/** Horizontal Google Flow SceneBuilder timeline strip with Extend, Jump To, Motion Remix, Trim, and Reorder. */
export function SceneTimeline(props: {
  projectId: string;
  clips: RemixClip[];
  /** Shots being made that will be added here, each with how far it is (0 to 1, `null` unknown). */
  making?: readonly { id: string; label: string; share: number | null }[];
  onAddFromGallery(): void;
  onNotice(msg: string): void;
  onError(e: unknown): void;
}) {
  const activeIndex = useRemix((s) => s.activeClipIndex);
  const setActiveIndex = useRemix((s) => s.setActiveClipIndex);
  const reorderClips = useRemix((s) => s.reorderClips);
  const updateClip = useRemix((s) => s.updateClip);
  const removeClip = useRemix((s) => s.removeClip);
  const setMode = useRemix((s) => s.setMode);
  const setStartFrame = useRemix((s) => s.setStartFrame);
  const setMotionVideo = useRemix((s) => s.setMotionVideo);
  const setHighlightEndFrame = useRemix((s) => s.setHighlightEndFrame);
  const making = props.making ?? [];
  const strip = useRef<HTMLDivElement>(null);
  const [busyClipId, setBusyClipId] = useState<string | null>(null);

  async function moveClip(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= props.clips.length) return;
    const ids = props.clips.map((c) => c.id);
    const [moved] = ids.splice(index, 1);
    ids.splice(target, 0, moved!);
    try {
      // The shot selected stays selected, wherever it is now.
      await reorderClips(props.projectId, ids);
    } catch (e) {
      props.onError(e);
    }
  }

  async function handleExtendOrJump(clip: RemixClip, jumpTo: boolean) {
    setBusyClipId(clip.id);
    try {
      const lastFrame = await captureLastFrameFromOutput(clip);
      setStartFrame({ ...lastFrame, role: "startFrame" });
      setMode("frames");
      setHighlightEndFrame(jumpTo);
      props.onNotice(
        jumpTo
          ? "Last frame set as Start Frame — pick an End Frame to bridge the transition."
          : "Last frame loaded as Start Frame — describe how the shot continues.",
      );
    } catch (e) {
      props.onError(e);
    } finally {
      setBusyClipId(null);
    }
  }

  async function handleMotionRemix(clip: RemixClip) {
    setBusyClipId(clip.id);
    try {
      const ref = await api.studioMediaRefFromOutput(clip.outputId);
      setMotionVideo({ ...ref, role: "controlVideo" });
      setMode("motion");
      props.onNotice("Clip loaded into Motion Remix — describe your new look or style.");
    } catch (e) {
      props.onError(e);
    } finally {
      setBusyClipId(null);
    }
  }

  const current = props.clips[activeIndex] ?? null;
  const busy = current !== null && busyClipId === current.id;

  return (
    <section aria-label={STUDIO_REMIX.timeline.title} data-remix-timeline className="flex shrink-0 flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <h3 className="text-section">
            {STUDIO_REMIX.timeline.title}
          </h3>
          <span className="text-meta tabular-nums">
            {STUDIO_REMIX.timeline.clipCount(props.clips.length)}
          </span>
        </div>
        <button
          type="button"
          onClick={props.onAddFromGallery}
          className={`inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-accent hover:bg-accent/10 ${FOCUS_RING}`}
        >
          <FolderPlus size={13} aria-hidden />
          {STUDIO_REMIX.timeline.addFromGallery}
        </button>
      </div>

      {/* A strip of film: the shots side by side in one groove, the lamp under the one that is shown
          and that the row below works on. */}
      <div ref={strip} className="niche relative flex items-stretch gap-1.5 overflow-x-auto rounded-xl p-2">
        {props.clips.map((clip, idx) => {
          const selected = idx === activeIndex;
          const trimBadge = formatTrimBadge(clip);
          return (
            <div
              key={clip.id}
              data-remix-clip={clip.id}
              data-item={clip.id}
              className={clsx(
                "group relative flex w-48 shrink-0 flex-col rounded-lg p-1",
                selected && "bg-surface shadow-soft after:absolute after:inset-x-3 after:bottom-0 after:h-0.5 after:rounded-full after:bg-lit-ink",
              )}
            >
              <button
                type="button"
                aria-current={selected ? "true" : undefined}
                onClick={() => setActiveIndex(idx)}
                className={`block w-full rounded-md text-left ${FOCUS_RING}`}
              >
                <span className="relative block aspect-video w-full overflow-hidden rounded-md">
                  <OutputPreview
                    outputId={clip.outputId}
                    hasThumb={true}
                    mime="video/webm"
                    alt={clip.label || `Shot ${idx + 1}`}
                    className="h-full w-full"
                  />
                </span>
                <span className="flex items-baseline gap-1.5 px-1 pt-1.5 pb-1 text-xs">
                  <span className="text-fg-muted tabular-nums">{idx + 1}</span>
                  <span className="min-w-0 flex-1 truncate font-medium text-fg">{clip.label || `Shot ${idx + 1}`}</span>
                  {trimBadge && <span className="shrink-0 text-fg-muted tabular-nums">{trimBadge}</span>}
                </span>
              </button>
              {/* Over the picture's corner while the pointer or the keyboard is on the shot. */}
              <div className="absolute top-2 right-2 flex items-center rounded-md bg-black/70 p-0.5 text-white opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
                <TileAction label={STUDIO_REMIX.timeline.moveLeft} disabled={idx === 0} onClick={() => void moveClip(idx, -1)}>
                  <ArrowLeft size={13} aria-hidden />
                </TileAction>
                <TileAction
                  label={STUDIO_REMIX.timeline.moveRight}
                  disabled={idx + 1 >= props.clips.length}
                  onClick={() => void moveClip(idx, 1)}
                >
                  <ArrowRight size={13} aria-hidden />
                </TileAction>
                <TileAction
                  label={clip.muted ? STUDIO_REMIX.timeline.unmuteClip : STUDIO_REMIX.timeline.muteClip}
                  onClick={() => void updateClip(clip.id, { muted: !clip.muted }).catch(props.onError)}
                >
                  {clip.muted ? <VolumeX size={13} aria-hidden /> : <Volume2 size={13} aria-hidden />}
                </TileAction>
                <TileAction label={STUDIO_REMIX.timeline.removeClip} onClick={() => void removeClip(clip.id).catch(props.onError)}>
                  <Trash2 size={13} aria-hidden />
                </TileAction>
              </div>
            </div>
          );
        })}

        {making.map((shot) => (
          // Only a picture of where it will stand: the bar above says it in words.
          <div key={shot.id} data-item={shot.id} data-remix-making aria-hidden className="flex w-48 shrink-0 flex-col p-1">
            <span
              className="niche developing block aspect-video w-full rounded-md"
              style={{ "--done": Math.max(0.06, shot.share ?? 0) } as CSSProperties}
            >
              <i />
            </span>
            <span className="truncate px-1 pt-1.5 pb-1 text-xs text-fg-muted">{shot.label}</span>
          </div>
        ))}

        <button
          type="button"
          data-item="add"
          onClick={props.onAddFromGallery}
          className={`flex w-36 shrink-0 flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border-strong p-3 text-xs font-medium text-fg-muted hover:border-accent hover:text-fg ${FOCUS_RING}`}
        >
          <FolderPlus size={18} aria-hidden />
          {STUDIO_REMIX.timeline.addFromGallery}
        </button>
      </div>
      {/* Another project's shots are another strip: they do not go from place to place. */}
      <ListMotion key={props.projectId} list={strip} items={[...props.clips, ...making].map((c) => c.id)} />

      {current && (
        <div data-remix-shot-actions className="flex flex-wrap items-center gap-1.5">
          <Tip content={STUDIO_REMIX.timeline.extendTip}>
            <button type="button" disabled={busy} onClick={() => void handleExtendOrJump(current, false)} className={SHOT_ACTION}>
              <FastForward size={13} aria-hidden />
              {STUDIO_REMIX.timeline.extend}
            </button>
          </Tip>
          <Tip content={STUDIO_REMIX.timeline.jumpToTip}>
            <button type="button" disabled={busy} onClick={() => void handleExtendOrJump(current, true)} className={SHOT_ACTION}>
              <SkipForward size={13} aria-hidden />
              {STUDIO_REMIX.timeline.jumpTo}
            </button>
          </Tip>
          <Tip content={STUDIO_REMIX.timeline.remixClipTip}>
            <button type="button" disabled={busy} onClick={() => void handleMotionRemix(current)} className={SHOT_ACTION}>
              <Film size={13} aria-hidden />
              {STUDIO_REMIX.timeline.remixClip}
            </button>
          </Tip>
          <ClipTrimPopover
            key={current.id}
            clip={current}
            onSave={(patch) => void updateClip(current.id, patch).catch(props.onError)}
          />
        </div>
      )}
    </section>
  );
}

/** What can be done with the shot that is shown. */
const SHOT_ACTION = `${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs font-medium`;

/** A small action over a shot's picture. */
function TileAction(props: { label: string; disabled?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <Tip content={props.label}>
      <button
        type="button"
        aria-label={props.label}
        disabled={props.disabled}
        onClick={props.onClick}
        className={`rounded p-1 hover:bg-white/20 disabled:opacity-40 ${FOCUS_RING}`}
      >
        {props.children}
      </button>
    </Tip>
  );
}

function ClipTrimPopover(props: {
  clip: RemixClip;
  onSave(patch: { label?: string; trimStartMs?: number; trimEndMs?: number | null; notes?: string }): void;
}) {
  const [open, setOpen] = useState(false);
  const [label, setLabel] = useState(props.clip.label);
  const [startSec, setStartSec] = useState((props.clip.trimStartMs / 1000).toString());
  const [endSec, setEndSec] = useState(props.clip.trimEndMs !== null ? (props.clip.trimEndMs / 1000).toString() : "");
  const [notes, setNotes] = useState(props.clip.notes);

  function save() {
    const startMs = Math.max(0, Math.round((Number.parseFloat(startSec) || 0) * 1000));
    const parsedEnd = endSec.trim() === "" ? null : Math.max(startMs + 100, Math.round((Number.parseFloat(endSec) || 0) * 1000));
    props.onSave({
      label: label.trim(),
      trimStartMs: startMs,
      trimEndMs: parsedEnd,
      notes: notes.trim(),
    });
    setOpen(false);
  }

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) {
          setLabel(props.clip.label);
          setStartSec((props.clip.trimStartMs / 1000).toString());
          setEndSec(props.clip.trimEndMs !== null ? (props.clip.trimEndMs / 1000).toString() : "");
          setNotes(props.clip.notes);
        }
      }}
    >
      <Popover.Trigger asChild>
        <button
          type="button"
          className={SHOT_ACTION}
        >
          <Scissors size={13} aria-hidden />
          {STUDIO_REMIX.timeline.trim}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={6}
          className="z-50 flex w-64 flex-col gap-2.5 rounded-xl border border-border bg-surface p-3 shadow-pop"
        >
          <label className="flex flex-col gap-1 text-xs text-fg-muted">
            {STUDIO_REMIX.timeline.shotLabel}
            <input
              type="text"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              className={BOX}
            />
          </label>
          <div className="grid grid-cols-2 gap-2">
            <label className="flex flex-col gap-1 text-xs text-fg-muted">
              {STUDIO_REMIX.timeline.trimStart}
              <input
                type="number"
                min={0}
                step={0.1}
                value={startSec}
                onChange={(e) => setStartSec(e.target.value)}
                className={BOX}
              />
            </label>
            <label className="flex flex-col gap-1 text-xs text-fg-muted">
              {STUDIO_REMIX.timeline.trimEnd}
              <input
                type="number"
                min={0}
                step={0.1}
                placeholder={STUDIO_REMIX.timeline.clearEnd}
                value={endSec}
                onChange={(e) => setEndSec(e.target.value)}
                className={BOX}
              />
            </label>
          </div>
          <label className="flex flex-col gap-1 text-xs text-fg-muted">
            {STUDIO_REMIX.timeline.shotNotes}
            <textarea
              rows={2}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className={`${BOX} resize-none`}
            />
          </label>
          <div className="flex justify-end gap-1.5">
            <button type="button" onClick={() => setOpen(false)} className={`${CARD_BUTTON} text-xs`}>
              Cancel
            </button>
            <button
              type="button"
              onClick={save}
              className={`btn-primary rounded-lg px-3 py-1 text-xs font-medium ${FOCUS_RING}`}
            >
              Save
            </button>
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
