import { useEffect, useRef, useState } from "react";
import * as ipc from "../../lib/ipc";
import { CONNECT } from "../../lib/words";

type CameraState = "starting" | "live" | "noCamera" | "denied" | "newer";

const SCAN_INTERVAL_MS = 200; // 5 fps (well within backend's 8 fps cap)
const MAX_W = 640;
const MAX_H = 480;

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

  useEffect(() => {
    onDecodedRef.current = onDecoded;
  }, [onDecoded]);

  useEffect(() => {
    let alive = true;
    let stream: MediaStream | null = null;
    let timer: ReturnType<typeof setInterval> | null = null;
    let busy = false;
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d", { willReadFrequently: true });

    const stopEverything = () => {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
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
      void ipc.connectScanEnd().catch(() => undefined);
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

      try {
        await ipc.connectScanBegin();
      } catch {
        // Proceed to let getUserMedia fail cleanly if unavailable
      }
      if (!alive) {
        stopEverything();
        return;
      }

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
        const name = err instanceof Error ? err.name : "";
        if (name === "NotFoundError" || name === "DevicesNotFoundError") {
          setCameraState("noCamera");
        } else {
          setCameraState("denied");
        }
        void ipc.connectScanEnd().catch(() => undefined);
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
            if (!alive) return;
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
  }, []);

  return (
    <div className="space-y-3" data-connect-scan>
      {cameraState === "noCamera" ? (
        <p className="rounded-lg border border-border bg-bg-muted/60 px-3 py-4 text-sm text-fg-muted">
          {CONNECT.noCamera}
        </p>
      ) : cameraState === "denied" ? (
        <p className="rounded-lg border border-border bg-bg-muted/60 px-3 py-4 text-sm text-fg-muted">
          {CONNECT.cameraDenied}
        </p>
      ) : (
        <div className="flex flex-col items-center gap-2">
          <div className="relative h-[240px] w-[320px] max-w-full overflow-hidden rounded-xl border border-border bg-black">
            <video
              ref={videoRef}
              muted
              playsInline
              className="h-full w-full object-cover"
              aria-label={CONNECT.scanTab}
            />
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
