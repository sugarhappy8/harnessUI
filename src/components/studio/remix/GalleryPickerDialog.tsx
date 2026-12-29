import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import { Film, Image as ImageIcon, X } from "lucide-react";
import clsx from "clsx";
import type { ErrorInfo } from "../../../lib/types";
import { STUDIO_GRID, STUDIO_REMIX } from "../../../lib/words";
import { toErrorInfo } from "../../../store/app";
import { EmptyPanel } from "../../light/Scene";
import { Skeleton } from "../../light/Skeleton";
import { FOCUS_RING } from "../../ui/styles";
import * as api from "../api";
import { useOutputUrl } from "../results";
import { CARD_BUTTON, DIALOG_CLOSE, DIALOG_OVERLAY, DIALOG_PANEL } from "../styles";
import type { MediaKind, Output, Run, RunsCursor } from "../types";

/** Renders a Studio output thumbnail or video preview frame from `useOutputUrl`. */
export function OutputPreview(props: {
  outputId: string;
  hasThumb?: boolean;
  mime?: string;
  alt: string;
  className?: string;
}) {
  const wantThumb = props.hasThumb ?? true;
  const thumb = useOutputUrl(props.outputId, wantThumb, props.mime, wantThumb);
  const needFallback = !wantThumb || thumb.error !== null;
  const fallback = useOutputUrl(props.outputId, false, props.mime, needFallback);
  const src = thumb.url ?? fallback.url;
  const isVideo = !wantThumb && (props.mime?.startsWith("video/") ?? false);

  if (!src) {
    return (
      <span
        role="img"
        aria-label={props.alt}
        className={`flex items-center justify-center bg-bg-muted text-fg-muted ${props.className ?? ""}`}
      >
        <Film size={16} aria-hidden />
      </span>
    );
  }
  if (isVideo || (!thumb.url && fallback.url && (props.mime?.startsWith("video/") ?? false))) {
    return (
      <video
        src={src}
        muted
        playsInline
        preload="metadata"
        aria-label={props.alt}
        className={`object-cover ${props.className ?? ""}`}
      />
    );
  }
  return <img src={src} alt={props.alt} className={`enter-fade object-cover ${props.className ?? ""}`} />;
}

/** How many runs one read of the gallery asks for. */
const PAGE = 40;

/** What was read of one kind's runs, where the next page starts, and why the last read failed. */
interface Read {
  kind: MediaKind;
  runs: Run[];
  next: RunsCursor | null;
  error: ErrorInfo | null;
}

/** Modal gallery picker for pulling existing Studio pictures or videos into Remix Ingredients or Timeline. */
export function GalleryPickerDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  allowedKinds: readonly MediaKind[];
  onPick(run: Run, output: Output): void;
}) {
  const [kind, setKind] = useState<MediaKind>(props.allowedKinds[0] ?? "video");
  const effectiveKind = props.allowedKinds.includes(kind) ? kind : (props.allowedKinds[0] ?? "video");
  const [loaded, setLoaded] = useState<Read | null>(null);
  const [reading, setReading] = useState(false);

  useEffect(() => {
    if (!props.open) return;
    let alive = true;
    api
      .studioRuns({ kind: effectiveKind }, null, PAGE)
      .then((page) => {
        if (alive) setLoaded({ kind: effectiveKind, runs: page.runs, next: page.next, error: null });
      })
      .catch((e: unknown) => {
        if (alive) setLoaded({ kind: effectiveKind, runs: [], next: null, error: toErrorInfo(e) });
      });
    return () => {
      alive = false;
    };
  }, [props.open, effectiveKind]);

  /** The next page, or the page that could not be read again. */
  async function readMore() {
    if (loaded === null || reading) return;
    const from = loaded;
    setReading(true);
    let to: Read;
    try {
      const page = await api.studioRuns({ kind: from.kind }, from.next, PAGE);
      const known = new Set(from.runs.map((r) => r.id));
      to = { ...from, runs: [...from.runs, ...page.runs.filter((r) => !known.has(r.id))], next: page.next, error: null };
    } catch (e) {
      to = { ...from, error: toErrorInfo(e) };
    }
    setReading(false);
    // Another kind shown, or the picker opened again, since: this page is old.
    setLoaded((now) => (now === from ? to : now));
  }

  const loading = props.open && (loaded === null || loaded.kind !== effectiveKind);
  const shown = loaded !== null && loaded.kind === effectiveKind ? loaded : null;
  const runs = shown?.runs ?? [];
  const items = runs.flatMap((run) => run.outputs.map((output) => ({ run, output })));

  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className={`${DIALOG_OVERLAY} z-40`} />
        <Dialog.Content className={`${DIALOG_PANEL} z-50 w-[40rem]`}>
          <div className="dialog-bar flex items-center justify-between gap-2 rounded-t-2xl px-4 py-3">
            <Dialog.Title className="text-title">{STUDIO_REMIX.galleryPicker.title}</Dialog.Title>
            <Dialog.Close asChild>
              <button type="button" aria-label={STUDIO_REMIX.galleryPicker.close} className={DIALOG_CLOSE}>
                <X size={16} aria-hidden />
              </button>
            </Dialog.Close>
          </div>
          {props.allowedKinds.length > 1 && (
            <div className="flex items-center gap-1.5 border-b border-border px-4 py-2">
              {props.allowedKinds.map((k) => {
                const active = kind === k;
                const Icon = k === "video" ? Film : ImageIcon;
                return (
                  <button
                    key={k}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setKind(k)}
                    className={clsx(
                      "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium",
                      active
                        ? "border-accent bg-accent/10 text-accent"
                        : "border-border bg-bg text-fg-muted hover:border-border-strong hover:text-fg",
                      FOCUS_RING,
                    )}
                  >
                    <Icon size={12} aria-hidden />
                    {k === "video" ? STUDIO_REMIX.galleryPicker.videos : STUDIO_REMIX.galleryPicker.pictures}
                  </button>
                );
              })}
            </div>
          )}
          <div className="min-h-48 flex-1 overflow-y-auto p-4">
            {loading ? (
              <>
                <p className="text-sm text-fg-muted">Loading gallery…</p>
                <div aria-hidden className="mt-3 grid grid-cols-3 gap-2.5 max-sm:grid-cols-2">
                  {[0, 1, 2].map((i) => (
                    <Skeleton key={i} className="aspect-video w-full" />
                  ))}
                </div>
              </>
            ) : items.length === 0 ? (
              !shown?.error &&
              !shown?.next && (
                <EmptyPanel scene={effectiveKind === "video" ? "video" : "pictures"}>{STUDIO_REMIX.galleryPicker.empty}</EmptyPanel>
              )
            ) : (
              <div className="grid grid-cols-3 gap-2.5 max-sm:grid-cols-2">
                {items.map(({ run, output }) => (
                  <button
                    key={output.id}
                    type="button"
                    onClick={() => {
                      props.onPick(run, output);
                      props.onOpenChange(false);
                    }}
                    className={`group flex flex-col overflow-hidden rounded-xl slab lift text-left ${FOCUS_RING}`}
                  >
                    <div className="relative aspect-video w-full overflow-hidden bg-bg-muted">
                      <OutputPreview
                        outputId={output.id}
                        hasThumb={output.hasThumb}
                        mime={output.mime}
                        alt={run.prompt || "Studio item"}
                        className="h-full w-full"
                      />
                    </div>
                    <p className="truncate px-2 py-1.5 text-xs text-fg-muted group-hover:text-fg">
                      {run.prompt || (run.kind === "video" ? "Video clip" : "Picture")}
                    </p>
                  </button>
                ))}
              </div>
            )}
            {!loading && shown?.error && (
              <p role="alert" className="mt-3 text-sm text-danger first:mt-0">
                {shown.error.message}
                {shown.error.nextStep && <span className="text-fg-muted"> {shown.error.nextStep}</span>}
              </p>
            )}
            {!loading && (shown?.error || shown?.next) && (
              <button
                type="button"
                disabled={reading}
                onClick={() => void readMore()}
                className={`${CARD_BUTTON} mx-auto mt-3 block`}
              >
                {shown.error ? STUDIO_REMIX.galleryPicker.retry : STUDIO_GRID.loadMore}
              </button>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
