import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { OverlayAnnotation, OverlayStatePayload } from "../lib/types";
import { useWindowAppearance } from "../lib/useWindowAppearance";

export const OVERLAY_ANNOTATIONS_EVENT = "overlay-annotations";

function clampPercent(v: number, pad = 0.04): number {
  return Math.max(pad, Math.min(1 - pad, v)) * 100;
}

function AnnotationItem({ item, guide }: { item: OverlayAnnotation; guide: boolean }) {
  const xPct = Math.max(0, Math.min(1, item.x)) * 100;
  const yPct = Math.max(0, Math.min(1, item.y)) * 100;
  const isBox = item.kind === "box" && item.width != null && item.height != null;
  const placeBelow = item.y < 0.16;

  if (isBox) {
    const wPct = Math.max(2, Math.min(100 - xPct, (item.width ?? 0.06) * 100));
    const hPct = Math.max(2, Math.min(100 - yPct, (item.height ?? 0.05) * 100));
    return (
      <div
        className="pointer-events-none fixed"
        style={{
          left: `${xPct}%`,
          top: `${yPct}%`,
          width: `${wPct}%`,
          height: `${hPct}%`,
        }}
        data-annotation-kind="box"
      >
        <div className="hf-spot absolute inset-0 rounded-xl" />
        {item.label && (
          <div
            className={
              "hf-label absolute left-1/2 z-10 w-max max-w-xs -translate-x-1/2 rounded-2xl px-3 py-1.5 text-center text-xs font-medium break-words text-fg " +
              (placeBelow ? "top-full mt-2.5" : "bottom-full mb-2.5")
            }
          >
            {item.step != null && (
              <span className="mr-1.5 inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-xs font-semibold text-accent-fg">
                {item.step}
              </span>
            )}
            {item.label}
          </div>
        )}
      </div>
    );
  }

  const labelLeft = clampPercent(item.x, 0.14);
  const labelTop = placeBelow ? Math.min(92, yPct + 6.5) : Math.max(8, yPct - 6.5);

  return (
    <>
      <div
        className="pointer-events-none fixed -translate-x-1/2 -translate-y-1/2"
        style={{ left: `${xPct}%`, top: `${yPct}%` }}
        data-annotation-kind={item.kind}
      >
        <div className="relative flex h-9 w-9 items-center justify-center">
          {item.kind === "ripple" && <span className="hf-ripple absolute top-1/2 left-1/2 size-12 rounded-full" />}
          <span className={`hf-spot relative flex size-9 items-center justify-center rounded-full ${guide && item.kind !== "ripple" ? "ring-once" : ""}`}>
            <span className="hf-dot size-2.5 rounded-full" />
          </span>
        </div>
      </div>
      {item.label && (
        <div
          className={
            "hf-label pointer-events-none fixed w-max max-w-xs -translate-x-1/2 rounded-2xl px-3 py-1.5 text-center text-xs font-medium break-words text-fg " +
            (placeBelow ? "" : "-translate-y-full")
          }
          // Half a line's box off its middle: more lines grow away from the target.
          style={{ left: `${labelLeft}%`, top: `calc(${labelTop}% ${placeBelow ? "-" : "+"} 0.875rem)` }}
        >
          {item.step != null && guide && (
            <span className="mr-1.5 inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-xs font-semibold text-accent-fg">
              {item.step}
            </span>
          )}
          {item.label}
        </div>
      )}
    </>
  );
}

/**
 * Click-through full-monitor visual overlay stage.
 * - `computer`: classic 4px red perimeter border (unchanged).
 * - `handsfree-act`: subtle warm border + target rings, click ripples, and action caption.
 * - `handsfree-guide`: calm accent border + spotlight highlight boxes and step callouts.
 * - `idle`: renders nothing.
 */
export function OverlayStage(props: { state?: OverlayStatePayload }) {
  useWindowAppearance();
  const [liveState, setLiveState] = useState<OverlayStatePayload>({
    mode: "idle",
    annotations: [],
  });

  useEffect(() => {
    if (props.state !== undefined) return;
    let alive = true;
    const promise = listen<OverlayStatePayload>(OVERLAY_ANNOTATIONS_EVENT, (ev) => {
      if (alive && ev.payload) {
        setLiveState(ev.payload);
      }
    });
    return () => {
      alive = false;
      void promise.then((unlisten) => unlisten());
    };
  }, [props.state]);

  const state = props.state ?? liveState;
  if (state.mode === "idle") return null;

  if (state.mode === "computer") {
    return (
      <div
        className="pointer-events-none fixed inset-0 border-4 border-danger"
        aria-hidden
        data-overlay-mode="computer"
      />
    );
  }

  const isGuide = state.mode === "handsfree-guide";
  return (
    <div
      // `hf-guide` or not is the colour of all of it, and whether its marks land (styles.css).
      className={`hf-edge pointer-events-none fixed inset-0 ${isGuide ? "hf-guide" : ""}`}
      aria-hidden
      data-overlay-mode={state.mode}
    >
      {state.annotations.map((item) => (
        <AnnotationItem key={item.id} item={item} guide={isGuide} />
      ))}
    </div>
  );
}
