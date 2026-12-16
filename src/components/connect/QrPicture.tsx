import type { QrMatrixDto } from "../../lib/types";

const QUIET_MODULES = 4;

/**
 * Pure SVG `<rect>` QR code renderer (CN1.3, CN1.11a).
 *
 * Renders strictly black modules on a white background in both light and dark themes with a
 * 4-module quiet zone and at least 280 px side length. Never uses HTML injection or data URLs.
 */
export function QrPicture(props: { matrix: QrMatrixDto; label?: string }) {
  const { size, cells } = props.matrix;
  const total = size + QUIET_MODULES * 2;
  const rects: { x: number; y: number }[] = [];
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (cells.charCodeAt(y * size + x) === 49 /* '1' */) {
        rects.push({ x: x + QUIET_MODULES, y: y + QUIET_MODULES });
      }
    }
  }

  return (
    <div
      data-qr-picture
      className="inline-flex shrink-0 items-center justify-center rounded-xl border border-border bg-white p-1"
    >
      <svg
        role="img"
        aria-label={props.label ?? "Pairing QR code"}
        viewBox={`0 0 ${total} ${total}`}
        width={280}
        height={280}
        className="block h-[280px] w-[280px] min-h-[280px] min-w-[280px]"
        shapeRendering="crispEdges"
      >
        <rect x={0} y={0} width={total} height={total} fill="#ffffff" />
        {rects.map((r) => (
          <rect key={`${r.x}-${r.y}`} x={r.x} y={r.y} width={1} height={1} fill="#000000" />
        ))}
      </svg>
    </div>
  );
}
