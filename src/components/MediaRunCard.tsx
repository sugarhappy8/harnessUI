import { useEffect, useRef, useState, type ReactNode } from "react";
import { ExternalLink, Loader2, MessageSquare } from "lucide-react";
import { listenInEffect } from "../lib/listen";
import { MEDIA_CARD, STUDIO_CHAT_LINK } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { useStudio } from "../store/studio";
import * as studioApi from "./studio/api";
import type { Run } from "./studio/types";
import * as voiceApi from "./voice/api";
import type { VoiceClip } from "./voice/types";
import type { ToolCallView } from "./ToolCallCard";
import { CARD_BUTTON } from "./studio/styles";
import { Tip } from "./ui/Tip";

/** Reference parsed from the anchored first line of a `make_picture`, `make_clip`, or
 *  `make_voice_clip` tool result (`(run <id>)` or `(clip <id>)`). */
export type MediaLink = { kind: "run"; id: string } | { kind: "clip"; id: string };

const RUN_RE = /\(run\s+([A-Za-z0-9-]+)\)/;
const CLIP_RE = /\(clip\s+([A-Za-z0-9-]+)\)/;

/** Extracts the run or clip ID from a `make_picture` / `make_clip` / `make_voice_clip` tool
 *  result text so the card keeps working after an app restart. */
export function parseMediaLink(text: string | undefined): MediaLink | null {
  if (!text) return null;
  const firstLine = text.split("\n", 1)[0] ?? text;
  const runMatch = RUN_RE.exec(firstLine);
  if (runMatch?.[1]) return { kind: "run", id: runMatch[1] };
  const clipMatch = CLIP_RE.exec(firstLine);
  if (clipMatch?.[1]) return { kind: "clip", id: clipMatch[1] };
  return null;
}

function isRunWorking(status: Run["status"]): boolean {
  return (
    status === "queued" ||
    status === "sending" ||
    status === "waiting" ||
    status === "running" ||
    status === "downloading"
  );
}

/** Live card for a `make_picture` or `make_clip` Studio run started from chat (0.7.0 C6). */
function StudioMediaCard(props: { runId: string; isVideo: boolean }) {
  const { runId, isVideo } = props;
  const [run, setRun] = useState<Run | null>(null);
  // Why there is no run to show: it was deleted in Studio, or could not be read.
  const [missing, setMissing] = useState<string | null>(null);
  const [mediaUrl, setMediaUrl] = useState<string | null>(null);
  const urlRef = useRef<string | null>(null);

  useEffect(() => {
    let alive = true;
    studioApi
      .studioRun(runId)
      .then((found) => {
        if (!alive) return;
        if (found) setRun(found);
        else setMissing(isVideo ? MEDIA_CARD.videoGone : MEDIA_CARD.pictureGone);
      })
      .catch(() => {
        if (alive) setMissing(isVideo ? MEDIA_CARD.videoUnread : MEDIA_CARD.pictureUnread);
      });
    const stop = listenInEffect(() =>
      studioApi.onStudioProgress((updated) => {
        if (alive && updated.id === runId) setRun(updated);
      }),
    );
    return () => {
      alive = false;
      stop();
    };
  }, [runId, isVideo]);

  const firstOutput = run?.status === "done" ? (run.outputs[0] ?? null) : null;
  useEffect(() => {
    if (!firstOutput) return;
    let alive = true;
    studioApi
      .studioOutputBytes(firstOutput.id, false)
      .then((buf) => {
        if (!alive) return;
        const next = URL.createObjectURL(new Blob([buf], { type: firstOutput.mime }));
        if (urlRef.current) URL.revokeObjectURL(urlRef.current);
        urlRef.current = next;
        setMediaUrl(next);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [firstOutput]);

  useEffect(() => {
    return () => {
      if (urlRef.current) {
        URL.revokeObjectURL(urlRef.current);
        urlRef.current = null;
      }
    };
  }, []);

  const openInStudio = () => {
    const kind = run?.kind ?? (isVideo ? "video" : "image");
    if (firstOutput) {
      useStudio.getState().openViewer(firstOutput.id);
    }
    window.dispatchEvent(new CustomEvent("app:open-studio", { detail: kind }));
  };

  if (!run && missing !== null) {
    return (
      <div data-media-run-card={runId} className="mt-2 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs text-fg-muted">
        {missing}
      </div>
    );
  }

  if (!run || isRunWorking(run.status)) {
    const pct = run?.progress != null ? Math.round(Math.min(1, Math.max(0, run.progress)) * 100) : null;
    return (
      <div data-media-run-card={runId} className="mt-2 flex flex-wrap items-center gap-2.5 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs">
        <Loader2 size={14} className="shrink-0 animate-spin text-accent" aria-hidden />
        <span className="text-fg">
          {isVideo ? "Making video clip in Studio" : "Making picture in Studio"}
          {pct !== null ? ` · ${pct}%` : "…"}
        </span>
        <button type="button" className={`${CARD_BUTTON} ml-auto inline-flex items-center gap-1`} onClick={openInStudio}>
          <ExternalLink size={12} aria-hidden />
          Open in Studio
        </button>
      </div>
    );
  }

  if (run.status === "done" && firstOutput) {
    return (
      <div data-media-run-card={runId} className="mt-2 flex flex-col gap-2 rounded-xl border border-border bg-bg-subtle p-2.5">
        {mediaUrl &&
          (run.kind === "video" ? (
            <video src={mediaUrl} controls className="max-h-72 max-w-full rounded-lg bg-black" />
          ) : (
            <Tip content="Open in Studio">
              <button
                type="button"
                onClick={openInStudio}
                aria-label="Open in Studio"
                className="group relative block max-w-xs overflow-hidden rounded-lg border border-border text-left"
              >
                <img src={mediaUrl} alt={run.prompt} className="max-h-64 w-auto object-contain" />
              </button>
            </Tip>
          ))}
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className={`${CARD_BUTTON} inline-flex items-center gap-1`} onClick={openInStudio}>
            <ExternalLink size={12} aria-hidden />
            Open in Studio
          </button>
          {run.kind === "image" && (
            <button
              type="button"
              className={`${CARD_BUTTON} inline-flex items-center gap-1`}
              onClick={() =>
                useStudio
                  .getState()
                  .sendToChat(firstOutput)
                  .catch((e: unknown) => useApp.getState().showError(toErrorInfo(e)))
              }
            >
              <MessageSquare size={12} aria-hidden />
              {STUDIO_CHAT_LINK.sendToChat}
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <div data-media-run-card={runId} className="mt-2 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs text-fg-muted">
      {run.error?.message || "Stopped before finishing in Studio."}
    </div>
  );
}

/** Live card for a `make_voice_clip` Voice clip started from chat (0.7.0 C6). */
function VoiceMediaCard(props: { clipId: string }) {
  const { clipId } = props;
  const [clip, setClip] = useState<VoiceClip | null>(null);
  // Why there is no clip to show, as for a Studio run.
  const [missing, setMissing] = useState<string | null>(null);
  const [audioUrl, setAudioUrl] = useState<string | null>(null);
  const urlRef = useRef<string | null>(null);

  useEffect(() => {
    let alive = true;
    voiceApi
      .voiceClip(clipId)
      .then((found) => {
        if (!alive) return;
        if (found) setClip(found);
        else setMissing(MEDIA_CARD.clipGone);
      })
      .catch(() => {
        if (alive) setMissing(MEDIA_CARD.clipUnread);
      });
    const stop = listenInEffect(() =>
      voiceApi.onVoiceClip((updated) => {
        if (alive && updated.id === clipId) setClip(updated);
      }),
    );
    return () => {
      alive = false;
      stop();
    };
  }, [clipId]);

  const playable = clip !== null && clip.state !== "working" && clip.piecesDone > 0;
  useEffect(() => {
    if (!playable) return;
    let alive = true;
    voiceApi
      .voiceClipBytes(clipId)
      .then((buf) => {
        if (!alive) return;
        const next = URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
        if (urlRef.current) URL.revokeObjectURL(urlRef.current);
        urlRef.current = next;
        setAudioUrl(next);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [clipId, playable]);

  useEffect(() => {
    return () => {
      if (urlRef.current) {
        URL.revokeObjectURL(urlRef.current);
        urlRef.current = null;
      }
    };
  }, []);

  const openInVoice = () => {
    window.dispatchEvent(new Event("app:open-voice"));
  };

  if (!clip && missing !== null) {
    return (
      <div data-media-clip-card={clipId} className="mt-2 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs text-fg-muted">
        {missing}
      </div>
    );
  }

  if (!clip || clip.state === "working") {
    const progress =
      clip && clip.piecesTotal > 0 ? ` · ${clip.piecesDone} of ${clip.piecesTotal}` : "…";
    return (
      <div data-media-clip-card={clipId} className="mt-2 flex flex-wrap items-center gap-2.5 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs">
        <Loader2 size={14} className="shrink-0 animate-spin text-accent" aria-hidden />
        <span className="text-fg">Making voice clip{progress}</span>
        <button type="button" className={`${CARD_BUTTON} ml-auto inline-flex items-center gap-1`} onClick={openInVoice}>
          <ExternalLink size={12} aria-hidden />
          Open in Voice
        </button>
      </div>
    );
  }

  if (playable) {
    return (
      <div data-media-clip-card={clipId} className="mt-2 flex flex-col gap-2 rounded-xl border border-border bg-bg-subtle p-2.5">
        {audioUrl && <audio src={audioUrl} controls className="w-full max-w-sm" />}
        <div className="flex flex-wrap items-center gap-2 text-xs text-fg-muted">
          <span>{clip.voiceLabel}</span>
          <button type="button" className={`${CARD_BUTTON} ml-auto inline-flex items-center gap-1`} onClick={openInVoice}>
            <ExternalLink size={12} aria-hidden />
            Open in Voice
          </button>
        </div>
      </div>
    );
  }

  return (
    <div data-media-clip-card={clipId} className="mt-2 rounded-xl border border-border bg-bg-subtle px-3 py-2 text-xs text-fg-muted">
      {clip.error?.message || "The voice clip did not finish."}
    </div>
  );
}

/** Extra renderer registered in `TOOL_CARD_EXTRAS` for `make_picture`, `make_clip`, `make_voice_clip`. */
export function mediaRunCardExtra(call: ToolCallView): ReactNode {
  if (call.status !== "ok") return null;
  const link = parseMediaLink(call.text);
  if (!link) return null;
  if (link.kind === "run") {
    return <StudioMediaCard runId={link.id} isVideo={call.name === "make_clip"} />;
  }
  return <VoiceMediaCard clipId={link.id} />;
}
