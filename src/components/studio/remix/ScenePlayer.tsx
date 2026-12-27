import { useEffect, useRef, useState } from "react";
import {
  Camera,
  Clapperboard,
  FolderPlus,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { STUDIO_REMIX } from "../../../lib/words";
import { clipText, useRemix } from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import { FOCUS_RING } from "../../ui/styles";
import { Tip } from "../../ui/Tip";
import * as api from "../api";
import { detectMediaMime, useOutputUrl } from "../results";
import { CARD_BUTTON, SECONDARY_BUTTON } from "../styles";
import type { ImageInput, RefItem, RemixClip } from "../types";

/** Captures the currently displayed frame of `video` as a JPEG `ImageInput` ready for `studioAddRef`. */
export async function captureVideoFrame(video: HTMLVideoElement, fileName = "captured-frame.jpg"): Promise<ImageInput> {
  const w = video.videoWidth || 1280;
  const h = video.videoHeight || 720;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas context unavailable.");
  ctx.drawImage(video, 0, 0, w, h);
  const dataUrl = canvas.toDataURL("image/jpeg", 0.92);
  const prefix = "data:image/jpeg;base64,";
  if (!dataUrl.startsWith(prefix)) throw new Error("Could not encode captured frame.");
  return { fileName, mime: "image/jpeg", data: dataUrl.slice(prefix.length) };
}

/** Captures the last frame (or frame near `trimEndMs`) of an output video offscreen for Extend / Jump To. */
export async function captureLastFrameFromOutput(clip: RemixClip): Promise<RefItem> {
  const bytes = await api.studioOutputBytes(clip.outputId, false);
  const mime = detectMediaMime(bytes, "video/webm");
  const blob = new Blob([bytes], { type: mime });
  const url = URL.createObjectURL(blob);
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.preload = "auto";
  video.src = url;
  try {
    if (video.readyState < 2) {
      await new Promise<void>((resolve, reject) => {
        const timer = window.setTimeout(() => {
          cleanup();
          reject(new Error("Timed out loading clip video."));
        }, 10_000);
        const cleanup = () => {
          window.clearTimeout(timer);
          video.onloadeddata = null;
          video.onerror = null;
        };
        video.onloadeddata = () => {
          cleanup();
          resolve();
        };
        video.onerror = () => {
          cleanup();
          reject(new Error("Could not decode clip video."));
        };
      });
    }
    const endSec =
      clip.trimEndMs !== null && Number.isFinite(clip.trimEndMs)
        ? Math.max(0, clip.trimEndMs / 1000 - 0.05)
        : Math.max(0, (video.duration || 0) - 0.08);
    if (Number.isFinite(endSec) && endSec > 0) {
      await new Promise<void>((resolve, reject) => {
        const timer = window.setTimeout(() => {
          cleanup();
          reject(new Error("Timed out seeking clip video."));
        }, 10_000);
        const cleanup = () => {
          window.clearTimeout(timer);
          video.onseeked = null;
          video.onerror = null;
        };
        video.onseeked = () => {
          cleanup();
          resolve();
        };
        video.onerror = () => {
          cleanup();
          reject(new Error("Could not seek clip video."));
        };
        video.currentTime = endSec;
      });
    }
    const image = await captureVideoFrame(video, `${clip.label || "shot"}-last-frame.jpg`);
    return await api.studioAddRef(image);
  } finally {
    video.onloadeddata = null;
    video.onseeked = null;
    video.onerror = null;
    video.src = "";
    URL.revokeObjectURL(url);
  }
}

/** Continuous multi-clip Google Flow SceneBuilder player with trim-aware sequencing and frame capture. */
export function ScenePlayer(props: {
  clips: RemixClip[];
  onAddFromGallery(): void;
  onNotice(msg: string): void;
  onError(e: unknown): void;
}) {
  const activeIndex = useRemix((s) => s.activeClipIndex);
  const setActiveIndex = useRemix((s) => s.setActiveClipIndex);
  const addIngredient = useRemix((s) => s.addIngredient);
  const setStartFrame = useRemix((s) => s.setStartFrame);
  const setMode = useRemix((s) => s.setMode);

  const safeIndex = props.clips.length === 0 ? 0 : Math.min(Math.max(0, activeIndex), props.clips.length - 1);
  const clip = props.clips[safeIndex] ?? null;
  const clipId = clip?.id ?? null;
  const clipOutputId = clip?.outputId ?? "";
  const clipTrimStartMs = clip?.trimStartMs ?? 0;
  const clipMime = useStudio((s) => {
    if (!clipOutputId) return "";
    for (const run of s.runs) {
      const match = run.outputs.find((o) => o.id === clipOutputId);
      if (match?.mime) return match.mime;
    }
    return "";
  });
  const hasOutput = Boolean(clipOutputId);
  const { url, error: readError } = useOutputUrl(clipOutputId, false, clipMime, hasOutput);
  const { url: posterUrl } = useOutputUrl(clipOutputId, true, "image/jpeg", hasOutput);
  const videoRef = useRef<HTMLVideoElement>(null);
  const [playing, setPlaying] = useState(false);
  const playingRef = useRef(false);
  const [globalMuted, setGlobalMuted] = useState(false);
  const [progress, setProgress] = useState(0);
  const [capturing, setCapturing] = useState(false);
  const advancePending = useRef(false);

  // Another shot starts from its beginning, however it was chosen.
  const [seenClipId, setSeenClipId] = useState(clipId);
  if (seenClipId !== clipId) {
    setSeenClipId(clipId);
    setProgress(0);
  }
  // A shot that cannot be read ends the playing: there is nothing to pause.
  if (readError && playing) setPlaying(false);

  useEffect(() => {
    playingRef.current = playing;
  }, [playing]);

  // Seek to clip's trimStartMs whenever the active clip or its trim start changes (not on Pause/Play).
  useEffect(() => {
    const v = videoRef.current;
    if (!v || clipId === null || !url) return;
    advancePending.current = false;
    const startSec = Math.max(0, clipTrimStartMs / 1000);
    const applyStart = () => {
      if (v.currentTime < startSec || Math.abs(v.currentTime - startSec) > 0.25) {
        v.currentTime = startSec;
      }
      if (playingRef.current) {
        void v.play().catch(() => setPlaying(false));
      }
    };
    if (v.readyState >= 1) applyStart();
    else v.addEventListener("loadedmetadata", applyStart, { once: true });
    return () => v.removeEventListener("loadedmetadata", applyStart);
  }, [clipId, clipTrimStartMs, url]);

  function togglePlay() {
    const v = videoRef.current;
    if (playing) {
      // Also while the shot is still being read.
      v?.pause();
      setPlaying(false);
    } else if (v && clip) {
      advancePending.current = false;
      const startSec = Math.max(0, clip.trimStartMs / 1000);
      if (v.ended || (clip.trimEndMs !== null && v.currentTime >= clip.trimEndMs / 1000)) {
        v.currentTime = startSec;
      }
      setPlaying(true);
      void v.play().catch(() => setPlaying(false));
    }
  }

  function advanceToNext() {
    if (advancePending.current) return;
    if (safeIndex + 1 < props.clips.length) {
      advancePending.current = true;
      setActiveIndex(safeIndex + 1);
    } else {
      advancePending.current = false;
      setPlaying(false);
      videoRef.current?.pause();
    }
  }

  function handleTimeUpdate() {
    const v = videoRef.current;
    if (!v || !clip) return;
    const startSec = Math.max(0, clip.trimStartMs / 1000);
    const endSec = clip.trimEndMs !== null ? clip.trimEndMs / 1000 : v.duration || 0;
    const span = Math.max(0.01, endSec - startSec);
    setProgress(Math.min(1, Math.max(0, (v.currentTime - startSec) / span)));
    if (clip.trimEndMs !== null && v.currentTime >= clip.trimEndMs / 1000 && playing) {
      advanceToNext();
    }
  }

  async function handleCapture(as: "ingredient" | "startFrame") {
    const v = videoRef.current;
    if (!v || !clip) return;
    setCapturing(true);
    try {
      const image = await captureVideoFrame(v, `${clip.label || "frame"}.jpg`);
      const stored = await api.studioAddRef(image);
      if (as === "ingredient") {
        await addIngredient({
          kind: "image",
          role: "location",
          name: clipText(`${clip.label || `Shot ${safeIndex + 1}`} frame`, 48),
          refSha256: stored.sha256,
          mime: stored.mime,
        });
        props.onNotice(STUDIO_REMIX.player.capturedAsIngredient);
      } else {
        setStartFrame({ ...stored, role: "startFrame" });
        setMode("frames");
        props.onNotice(STUDIO_REMIX.player.capturedAsStart);
      }
    } catch (e) {
      props.onError(e);
    } finally {
      setCapturing(false);
    }
  }

  if (!clip) {
    return (
      <div
        data-remix-player-empty
        className="flex min-h-56 shrink-0 flex-col items-center justify-center gap-3 rounded-2xl border border-dashed border-border bg-surface/60 p-8 text-center"
      >
        <span className="grid size-12 place-items-center rounded-2xl bg-accent/10 text-accent">
          <Clapperboard size={24} aria-hidden />
        </span>
        <div className="max-w-md space-y-1">
          <h3 className="text-base font-semibold text-fg">{STUDIO_REMIX.player.emptyTitle}</h3>
          <p className="text-sm text-fg-muted">{STUDIO_REMIX.player.emptyBody}</p>
        </div>
        <button
          type="button"
          onClick={props.onAddFromGallery}
          className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5 ${FOCUS_RING}`}
        >
          <FolderPlus size={15} aria-hidden className="text-accent" />
          {STUDIO_REMIX.timeline.addFromGallery}
        </button>
      </div>
    );
  }

  const effectiveMuted = globalMuted || clip.muted;

  return (
    <div
      data-remix-player
      className="flex shrink-0 flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-soft"
    >
      <div className="relative flex h-56 items-center justify-center bg-bg-subtle sm:h-64">
        {url ? (
          <video
            ref={videoRef}
            key={clip.id}
            src={url}
            poster={posterUrl ?? undefined}
            muted={effectiveMuted}
            playsInline
            onTimeUpdate={handleTimeUpdate}
            onEnded={advanceToNext}
            className="max-h-full w-full object-contain"
          />
        ) : readError ? (
          <div role="alert" className="flex max-w-md flex-col items-center gap-1 px-4 text-center text-xs text-fg-muted">
            <Clapperboard size={24} aria-hidden />
            <span className="font-medium text-fg">{readError.message}</span>
            <span>{STUDIO_REMIX.player.cannotShow}</span>
          </div>
        ) : (
          <div className="flex flex-col items-center gap-2 text-fg-muted">
            <Clapperboard size={24} aria-hidden />
            <span className="text-xs">Loading shot…</span>
          </div>
        )}
        <div className="pointer-events-none absolute top-3 left-3 flex items-center gap-2">
          <span className="rounded-full bg-surface/90 px-2.5 py-1 text-xs font-medium text-fg shadow-soft backdrop-blur-xs">
            {STUDIO_REMIX.player.shotCounter(safeIndex + 1, props.clips.length)}
            {clip.label ? ` · ${clip.label}` : ""}
          </span>
          {clip.muted && (
            <span className="rounded-full bg-surface/90 px-2 py-0.5 text-xs text-fg-muted backdrop-blur-xs">
              Muted
            </span>
          )}
        </div>
      </div>

      {/* Continuous sequence bar with shot dividers */}
      <div className="flex items-center gap-1 bg-bg px-3 pt-2">
        {props.clips.map((c, idx) => {
          const fill = idx < safeIndex ? 100 : idx === safeIndex ? Math.round(progress * 100) : 0;
          return (
            <button
              key={c.id}
              type="button"
              aria-label={`Jump to shot ${idx + 1}`}
              onClick={() => setActiveIndex(idx)}
              className={`group relative h-2 flex-1 overflow-hidden rounded-full bg-bg-muted ${FOCUS_RING}`}
            >
              <span
                className="block h-full rounded-full bg-accent transition-[width] duration-100"
                style={{ width: `${fill}%` }}
              />
            </button>
          );
        })}
      </div>

      {/* Player controls */}
      <div className="flex flex-wrap items-center gap-2 px-3 py-2">
        <div className="flex items-center gap-1">
          <Tip content={STUDIO_REMIX.player.prevShot}>
            <button
              type="button"
              aria-label={STUDIO_REMIX.player.prevShot}
              disabled={safeIndex === 0}
              onClick={() => setActiveIndex(Math.max(0, safeIndex - 1))}
              className={`${CARD_BUTTON} p-1.5`}
            >
              <SkipBack size={14} aria-hidden />
            </button>
          </Tip>
          <button
            type="button"
            aria-label={playing ? STUDIO_REMIX.player.pause : STUDIO_REMIX.player.play}
            onClick={togglePlay}
            className={`btn-primary inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium ${FOCUS_RING}`}
          >
            {playing ? <Pause size={14} aria-hidden /> : <Play size={14} aria-hidden />}
            {playing ? STUDIO_REMIX.player.pause : STUDIO_REMIX.player.play}
          </button>
          <Tip content={STUDIO_REMIX.player.nextShot}>
            <button
              type="button"
              aria-label={STUDIO_REMIX.player.nextShot}
              disabled={safeIndex + 1 >= props.clips.length}
              onClick={() => setActiveIndex(Math.min(props.clips.length - 1, safeIndex + 1))}
              className={`${CARD_BUTTON} p-1.5`}
            >
              <SkipForward size={14} aria-hidden />
            </button>
          </Tip>
          <Tip content={globalMuted ? STUDIO_REMIX.player.unmute : STUDIO_REMIX.player.mute}>
            <button
              type="button"
              aria-label={globalMuted ? STUDIO_REMIX.player.unmute : STUDIO_REMIX.player.mute}
              onClick={() => setGlobalMuted((m) => !m)}
              className={`${CARD_BUTTON} p-1.5`}
            >
              {globalMuted ? <VolumeX size={14} aria-hidden /> : <Volume2 size={14} aria-hidden />}
            </button>
          </Tip>
        </div>

        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={capturing || !url}
            onClick={() => void handleCapture("ingredient")}
            className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs`}
          >
            <Camera size={13} aria-hidden className="text-accent" />
            {STUDIO_REMIX.player.captureFrame} → Ingredient
          </button>
          <button
            type="button"
            disabled={capturing || !url}
            onClick={() => void handleCapture("startFrame")}
            className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs`}
          >
            <Camera size={13} aria-hidden />
            Use as Start Frame
          </button>
        </div>
      </div>
    </div>
  );
}
