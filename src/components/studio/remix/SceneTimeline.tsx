import { useState } from "react";
import clsx from "clsx";
import { Popover } from "radix-ui";
import {
  ArrowLeft,
  ArrowRight,
  FastForward,
  Film,
  FolderPlus,
  Scissors,
  Sparkles,
  Trash2,
  Volume2,
  VolumeX,
} from "lucide-react";
import { STUDIO_REMIX } from "../../../lib/words";
import { useRemix } from "../../../store/remix";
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

  return (
    <section aria-label={STUDIO_REMIX.timeline.title} data-remix-timeline className="flex shrink-0 flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <h3 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">
            {STUDIO_REMIX.timeline.title}
          </h3>
          <span className="rounded-full bg-bg-muted px-2 py-0.5 text-xs text-fg-muted tabular-nums">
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

      <div className="flex items-stretch gap-2.5 overflow-x-auto pb-1">
        {props.clips.map((clip, idx) => {
          const selected = idx === activeIndex;
          const trimBadge = formatTrimBadge(clip);
          const busy = busyClipId === clip.id;
          return (
            <div
              key={clip.id}
              data-remix-clip={clip.id}
              className={clsx(
                "flex w-56 shrink-0 flex-col overflow-hidden rounded-xl border bg-surface transition-all",
                selected ? "border-accent ring-2 ring-accent/20" : "border-border hover:border-border-strong",
              )}
            >
              <button
                type="button"
                onClick={() => setActiveIndex(idx)}
                className={`relative aspect-video w-full overflow-hidden bg-bg-muted text-left ${FOCUS_RING}`}
              >
                <OutputPreview
                  outputId={clip.outputId}
                  hasThumb={true}
                  mime="video/webm"
                  alt={clip.label || `Shot ${idx + 1}`}
                  className="h-full w-full"
                />
                <span className="absolute top-1.5 left-1.5 rounded-md bg-surface/90 px-1.5 py-0.5 text-xs font-semibold text-fg tabular-nums backdrop-blur-xs">
                  #{idx + 1}
                </span>
                {trimBadge && (
                  <span className="absolute right-1.5 bottom-1.5 rounded-md bg-surface/90 px-1.5 py-0.5 text-xs font-medium text-fg backdrop-blur-xs tabular-nums">
                    {trimBadge}
                  </span>
                )}
              </button>

              <div className="flex flex-col gap-1.5 p-2">
                <div className="flex items-center justify-between gap-1">
                  <p className="min-w-0 flex-1 truncate text-xs font-medium text-fg">
                    {clip.label || `Shot ${idx + 1}`}
                  </p>
                  <div className="flex items-center gap-0.5">
                    <Tip content={STUDIO_REMIX.timeline.moveLeft}>
                      <button
                        type="button"
                        aria-label={STUDIO_REMIX.timeline.moveLeft}
                        disabled={idx === 0}
                        onClick={() => void moveClip(idx, -1)}
                        className={`rounded p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-35 ${FOCUS_RING}`}
                      >
                        <ArrowLeft size={12} aria-hidden />
                      </button>
                    </Tip>
                    <Tip content={STUDIO_REMIX.timeline.moveRight}>
                      <button
                        type="button"
                        aria-label={STUDIO_REMIX.timeline.moveRight}
                        disabled={idx + 1 >= props.clips.length}
                        onClick={() => void moveClip(idx, 1)}
                        className={`rounded p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-35 ${FOCUS_RING}`}
                      >
                        <ArrowRight size={12} aria-hidden />
                      </button>
                    </Tip>
                    <Tip content={clip.muted ? STUDIO_REMIX.timeline.unmuteClip : STUDIO_REMIX.timeline.muteClip}>
                      <button
                        type="button"
                        aria-label={clip.muted ? STUDIO_REMIX.timeline.unmuteClip : STUDIO_REMIX.timeline.muteClip}
                        onClick={() => void updateClip(clip.id, { muted: !clip.muted }).catch(props.onError)}
                        className={`rounded p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
                      >
                        {clip.muted ? <VolumeX size={12} aria-hidden /> : <Volume2 size={12} aria-hidden />}
                      </button>
                    </Tip>
                    <Tip content={STUDIO_REMIX.timeline.removeClip}>
                      <button
                        type="button"
                        aria-label={STUDIO_REMIX.timeline.removeClip}
                        onClick={() => void removeClip(clip.id).catch(props.onError)}
                        className={`rounded p-0.5 text-fg-muted hover:bg-danger/10 hover:text-danger ${FOCUS_RING}`}
                      >
                        <Trash2 size={12} aria-hidden />
                      </button>
                    </Tip>
                  </div>
                </div>

                {/* Flow shot continuity actions */}
                <div className="flex flex-wrap items-center gap-1">
                  <Tip content={STUDIO_REMIX.timeline.extendTip}>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleExtendOrJump(clip, false)}
                      className={`inline-flex items-center gap-1 rounded-md border border-border bg-bg px-1.5 py-0.5 text-xs font-medium text-fg hover:border-accent hover:text-accent disabled:opacity-50 ${FOCUS_RING}`}
                    >
                      <FastForward size={10} aria-hidden />
                      {STUDIO_REMIX.timeline.extend}
                    </button>
                  </Tip>
                  <Tip content={STUDIO_REMIX.timeline.jumpToTip}>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleExtendOrJump(clip, true)}
                      className={`inline-flex items-center gap-1 rounded-md border border-border bg-bg px-1.5 py-0.5 text-xs font-medium text-fg hover:border-accent hover:text-accent disabled:opacity-50 ${FOCUS_RING}`}
                    >
                      <Sparkles size={10} aria-hidden />
                      {STUDIO_REMIX.timeline.jumpTo}
                    </button>
                  </Tip>
                  <Tip content={STUDIO_REMIX.timeline.remixClipTip}>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleMotionRemix(clip)}
                      className={`inline-flex items-center gap-1 rounded-md border border-border bg-bg px-1.5 py-0.5 text-xs font-medium text-fg hover:border-accent hover:text-accent disabled:opacity-50 ${FOCUS_RING}`}
                    >
                      <Film size={10} aria-hidden />
                      {STUDIO_REMIX.timeline.remixClip}
                    </button>
                  </Tip>
                  <ClipTrimPopover clip={clip} onSave={(patch) => void updateClip(clip.id, patch).catch(props.onError)} />
                </div>
              </div>
            </div>
          );
        })}

        <button
          type="button"
          onClick={props.onAddFromGallery}
          className={`flex w-36 shrink-0 flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border-strong bg-bg/60 p-3 text-xs font-medium text-fg-muted hover:border-accent hover:text-fg ${FOCUS_RING}`}
        >
          <FolderPlus size={18} aria-hidden />
          {STUDIO_REMIX.timeline.addFromGallery}
        </button>
      </div>
    </section>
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
          className={`inline-flex items-center gap-1 rounded-md border border-border bg-bg px-1.5 py-0.5 text-xs font-medium text-fg-muted hover:border-border-strong hover:text-fg ${FOCUS_RING}`}
        >
          <Scissors size={10} aria-hidden />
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
