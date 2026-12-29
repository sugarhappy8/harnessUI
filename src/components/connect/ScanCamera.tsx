import { useEffect, useRef, useState } from "react";
import * as ipc from "../../lib/ipc";
import { CONNECT } from "../../lib/words";
import { FOCUS_RING } from "../ui/styles";

type CameraState = "starting" | "live" | "noCamera" | "denied" | "failed" | "ended" | "newer";

const SCAN_INTERVAL_MS = 200; // 5 fps (well within backend's 8 fps cap)
const MAX_W = 640;
const MAX_H = 480;
/** The backend reads frames for five minutes after `connect_scan_begin` (SCAN_PERMISSION_SECS) and
 *  refuses every later one: the camera goes off just before that, and says so. */
const SCAN_WINDOW_MS = 295_000;

/**
 * Live camera preview for scanning a pairing QR picture (CN1.11a, CN1.11b).
 *
 * - Opens camera permission only while mounted (`connect_scan_begin`), closes it on unmount
 *   (`connect_scan_end`), and always stops every `MediaStreamTrack`.
 * - Converts video frames into greyscale bytes (`u16 LE w`, `u16 LE h`, `w * h` luma) in memory
 *   and drops them immediately after decoding.
 */
export function ScanCamera(props: { onDecoded: (qrText: string) => void }) {
  const { onDecoded } = props;
  const videoRef = useRef<HTMLVideoElement>(null);
  const onDecodedRef = useRef(onDecoded);
  const [cameraState, setCameraState] = useState<CameraState>("starting");
  const [run, setRun] = useState(0);

  useEffect(() => {
    onDecodedRef.current = onDecoded;
  }, [onDecoded]);

  useEffect(() => {
    let alive = true;
    let stream: MediaStream | null = null;
    let timer: ReturnType<typeof setInterval> | null = null;
    let ending: ReturnType<typeof setTimeout> | null = null;
    // Sent once per begin: a second end could overtake the begin of the run that follows.
    let opened = false;
    let busy = false;
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d", { willReadFrequently: true });

    const stopEverything = () => {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
      }
      if (ending !== null) {
        clearTimeout(ending);
        ending = null;
      }
      if (stream) {
        for (const track of stream.getTracks()) {
          try {
            track.stop();
          } catch {
            // ignore already-stopped tracks
          }
        }
        stream = null;
      }
      if (videoRef.current) {
        videoRef.current.srcObject = null;
      }
      if (opened) {
        opened = false;
        void ipc.connectScanEnd().catch(() => undefined);
      }
    };

    const start = async () => {
      if (
        typeof navigator === "undefined" ||
        !navigator.mediaDevices ||
        typeof navigator.mediaDevices.getUserMedia !== "function"
      ) {
        if (alive) setCameraState("noCamera");
        return;
      }

      opened = true;
      try {
        await ipc.connectScanBegin();
      } catch {
        // Proceed to let getUserMedia fail cleanly if unavailable
      }
      // Again: stopped while that ran, the end sent then may have come before the begin.
      opened = true;
      if (!alive) {
        stopEverything();
        return;
      }
      const openedAt = Date.now();

      try {
        stream = await navigator.mediaDevices.getUserMedia({
          video: {
            facingMode: "environment",
            width: { ideal: MAX_W },
            height: { ideal: MAX_H },
          },
          audio: false,
        });
      } catch (err) {
        if (!alive) return;
        const name = (err as { name?: string } | null)?.name;
        if (name === "NotFoundError" || name === "DevicesNotFoundError") {
          setCameraState("noCamera");
        } else if (
          name === "NotAllowedError" ||
          name === "SecurityError" ||
          name === "PermissionDeniedError"
        ) {
          setCameraState("denied");
        } else {
          setCameraState("failed");
        }
        stopEverything();
        return;
      }

      if (!alive) {
        stopEverything();
        return;
      }

      const video = videoRef.current;
      if (video) {
        video.srcObject = stream;
        void Promise.resolve(video.play()).catch(() => undefined);
      }
      setCameraState("live");

      ending = setTimeout(
        () => {
          stopEverything();
          setCameraState("ended");
        },
        Math.max(0, SCAN_WINDOW_MS - (Date.now() - openedAt)),
      );

      timer = setInterval(() => {
        if (!alive || busy || !ctx || !videoRef.current) return;
        const v = videoRef.current;
        const vw = v.videoWidth;
        const vh = v.videoHeight;
        if (!vw || !vh) return;
        const scale = Math.min(1, MAX_W / vw, MAX_H / vh);
        const w = Math.max(1, Math.min(MAX_W, Math.floor(vw * scale)));
        const h = Math.max(1, Math.min(MAX_H, Math.floor(vh * scale)));
        canvas.width = w;
        canvas.height = h;
        ctx.drawImage(v, 0, 0, w, h);
        const img = ctx.getImageData(0, 0, w, h).data;
        const buf = new Uint8Array(4 + w * h);
        buf[0] = w & 0xff;
        buf[1] = (w >> 8) & 0xff;
        buf[2] = h & 0xff;
        buf[3] = (h >> 8) & 0xff;
        for (let i = 0, p = 4; i < img.length; i += 4, p++) {
          buf[p] = (img[i]! * 77 + img[i + 1]! * 150 + img[i + 2]! * 29) >> 8;
        }
        busy = true;
        void ipc
          .connectScanFrame(buf)
          .then((res) => {
            // A frame still in flight when the camera went off says nothing any more.
            if (!alive || timer === null) return;
            if (res.newer) {
              setCameraState("newer");
              return;
            }
            if (res.text) {
              const found = res.text;
              stopEverything();
              onDecodedRef.current(found);
            }
          })
          .catch(() => undefined)
          .finally(() => {
            busy = false;
          });
      }, SCAN_INTERVAL_MS);
    };

    void start();

    return () => {
      alive = false;
      stopEverything();
    };
  }, [run]);

  return (
    <div className="space-y-3" data-connect-scan>
      {cameraState === "noCamera" ? (
        <p className="niche rounded-xl px-3 py-4 text-sm text-fg-muted">
          {CONNECT.noCamera}
        </p>
      ) : cameraState === "denied" ? (
        <p className="niche rounded-xl px-3 py-4 text-sm text-fg-muted">
          {CONNECT.cameraDenied}
        </p>
      ) : cameraState === "failed" || cameraState === "ended" ? (
        <div className="niche space-y-3 rounded-xl px-3 py-4 text-sm text-fg-muted">
          <p role="status">{cameraState === "failed" ? CONNECT.cameraFailed : CONNECT.scanEnded}</p>
          <button
            type="button"
            onClick={() => {
              setCameraState("starting");
              setRun((n) => n + 1);
            }}
            className={`raised rounded-lg inline-flex items-center px-3 py-1.5 text-sm text-fg ${FOCUS_RING}`}
          >
            {CONNECT.scanAgain}
          </button>
        </div>
      ) : (
        <div className="flex flex-col items-center gap-2">
          <div className="relative h-60 w-80 max-w-full overflow-hidden rounded-xl bg-black">
            <video
              ref={videoRef}
              muted
              playsInline
              className={`h-full w-full object-cover transition-opacity duration-200 ${cameraState === "live" ? "" : "opacity-0"}`}
              aria-label={CONNECT.scanTab}
            />
            {/* Where the code goes. */}
            <div className="pointer-events-none absolute inset-6 text-white" aria-hidden>
              <span className="absolute top-0 left-0 size-6 rounded-tl-lg border-t-2 border-l-2 border-current" />
              <span className="absolute top-0 right-0 size-6 rounded-tr-lg border-t-2 border-r-2 border-current" />
              <span className="absolute bottom-0 left-0 size-6 rounded-bl-lg border-b-2 border-l-2 border-current" />
              <span className="absolute right-0 bottom-0 size-6 rounded-br-lg border-r-2 border-b-2 border-current" />
            </div>
          </div>
          {cameraState === "newer" && (
            <p role="alert" className="text-xs text-warning">
              {CONNECT.newerCode}
            </p>
          )}
        </div>
      )}
      <div className="space-y-1 text-xs text-fg-muted">
        <p>{CONNECT.scanLine1}</p>
        <p>{CONNECT.scanLine2}</p>
      </div>
    </div>
  );
}
