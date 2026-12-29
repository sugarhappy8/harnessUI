import { useId, type ReactNode } from "react";

// The app's one kind of drawing (docs/architecture/DESIGN.md): the two panes of the mark in front of
// a wall, with the light they let through. In each place they become what the place is for: two
// pages of a talk, a picture, a strip of film, two screens. Where something is wrong, they are out
// of the light. Drawn once from tokens, so both themes are right without a second file.

export type SceneName =
  | "welcome"
  | "chat"
  | "search"
  | "pictures"
  | "video"
  | "voice"
  | "downloads"
  | "computers"
  | "schedule"
  | "library"
  | "tools"
  | "compare"
  | "documents"
  | "steps"
  | "error"
  | "offline";

/** The two panes, where they stand unless a drawing says otherwise. */
const NEAR = { x: 46, y: 40, w: 100, h: 78 };
const FAR = { x: 104, y: 20, w: 90, h: 72 };

interface Ids {
  near: string;
  far: string;
  cast: string;
}

/** What a drawing puts on each pane, and how it stands. */
interface Drawing {
  near?: ReactNode;
  far?: ReactNode;
  /** Over both. */
  over?: ReactNode;
  /** Under both, on the floor. */
  under?: ReactNode;
  nearAt?: typeof NEAR;
  farAt?: typeof FAR;
  /** No light comes through: the panes are grey, and nothing falls on the floor. */
  dark?: boolean;
  tilt?: number;
}

const bars = (at: [number, number][]) => at.map(([x, h]) => `M${x} ${79 - h / 2}v${h}`).join("");
const holes = (x: number, y: number, n: number, step: number, className: string) =>
  Array.from({ length: n }, (_, i) => <rect key={`${x}-${i}`} className={className} x={x} y={y + i * step} width="5" height="6" rx="1.5" />);

const DRAWINGS: Record<SceneName, Drawing> = {
  // A page nobody wrote on yet: the first words are coming.
  welcome: {
    near: (
      <>
        <path className="scene-ink" d="M62 64h36" />
        <rect className="scene-lamp" x="105" y="55" width="10" height="18" rx="2.5" />
        <path className="scene-ink" opacity="0.22" d="M62 84h66M62 100h42" />
      </>
    ),
    far: <path className="scene-ink-far" opacity="0.75" d="m154 78 24-38M168 80l14-22" />,
  },
  chat: {
    near: <path className="scene-ink" d="M62 62h58M62 77h68M62 92h34" />,
    far: <path className="scene-ink-far" d="M156 40h24M156 54h16" />,
  },
  search: {
    near: <path className="scene-ink" opacity="0.4" strokeDasharray="1 9" d="M62 62h62M62 77h62M62 92h36" />,
    far: <path className="scene-ink-far" opacity="0.6" strokeDasharray="1 9" d="M156 40h26M156 54h26" />,
    over: (
      <>
        <path className="scene-lens-arm" d="m162 113 13 13" />
        <circle className="scene-lens" cx="149" cy="100" r="18" />
      </>
    ),
  },
  pictures: {
    near: (
      <>
        <circle className="scene-lamp" cx="74" cy="62" r="8" />
        <path className="scene-fill" opacity="0.85" d="M47 109l26-24c3-3 7-3 10 0l12 11 15-17c3-3 7-3 10 0l25 26v5a8 8 0 0 1-8 8H55a8 8 0 0 1-8-8z" />
      </>
    ),
    far: <path className="scene-fill-far" opacity="0.6" d="M147 80V66l12-11c2-2 5-2 7 0l27 25v3a8 8 0 0 1-8 8h-38z" />,
  },
  video: {
    near: (
      <>
        {holes(52, 48, 5, 13.5, "scene-fill")}
        {holes(135, 48, 5, 13.5, "scene-fill")}
        <path className="scene-fill" d="M86 65.500c0-2.300 2.500-3.700 4.500-2.500l22 13.500c1.900 1.100 1.900 3.800 0 5l-22 13.500c-2 1.200-4.500-.2-4.500-2.500z" />
      </>
    ),
    far: holes(182, 28, 5, 12.5, "scene-fill-far"),
  },
  voice: {
    near: <path className="scene-ink" style={{ strokeWidth: 4 }} d={bars([[62, 12], [72, 28], [82, 46], [92, 24], [102, 52], [112, 34], [122, 18], [132, 8]])} />,
    far: <path className="scene-ink-far" style={{ strokeWidth: 4 }} d="M157 48v12M167 40v28M177 47v14" />,
  },
  downloads: {
    near: (
      <>
        <path className="scene-fill" opacity="0.16" d="M47 92h98v17a8 8 0 0 1-8 8H55a8 8 0 0 1-8-8z" />
        <path className="scene-ink" style={{ strokeWidth: 4 }} d="M96 54v38M82 79l14 14 14-14M76 106h40" />
      </>
    ),
    far: <path className="scene-ink-far" d="M170 36v24M161 52l9 9 9-9" />,
  },
  computers: {
    nearAt: { x: 34, y: 46, w: 88, h: 60 },
    farAt: { x: 126, y: 28, w: 80, h: 56 },
    under: (
      <>
        <path className="scene-ink-dim" d="M78 106v13M60 121h36M166 84v35M150 121h32" />
      </>
    ),
    near: <path className="scene-ink" d="M50 64h34M50 78h22" />,
    far: <path className="scene-ink-far" d="M142 46h32M142 58h18" />,
    over: <path className="scene-ink-dim" style={{ stroke: "var(--lit-ink)" }} strokeDasharray="0.5 7" d="M112 38c4-12 10-18 22-19" />,
  },
  schedule: {
    near: (
      <>
        <path className="scene-ink" style={{ strokeWidth: 2.5 }} opacity="0.6" d="M47 60h98" />
        <path className="scene-ink" d="M70 34v12M122 34v12" />
        <path className="scene-ink" style={{ strokeWidth: 6 }} opacity="0.35" d="M66 76h.01M86 76h.01M106 76h.01M126 76h.01M66 97h.01M106 97h.01M126 97h.01" />
        <circle className="scene-fill" cx="86" cy="97" r="8" />
      </>
    ),
    far: <path className="scene-ink-far" d="M170 38v16l10 7" />,
  },
  library: {
    near: (
      <>
        <path className="scene-ink" d="M62 74h52M62 89h62M62 104h38" opacity="0.8" />
        <path className="scene-lamp" d="M118 40h14v26l-7-6-7 6z" />
      </>
    ),
    far: <path className="scene-ink-far" d="M156 40h26M156 54h26M156 68h14" />,
  },
  tools: {
    near: (
      <>
        <path className="scene-ink" opacity="0.45" d="M62 66h68M62 92h68" />
        <circle className="scene-fill" cx="108" cy="66" r="8" />
        <circle className="scene-fill" cx="80" cy="92" r="8" />
      </>
    ),
    far: (
      <>
        <path className="scene-ink-far" opacity="0.6" d="M156 48h26" />
        <circle className="scene-fill-far" cx="172" cy="48" r="6" />
      </>
    ),
  },
  // Two models side by side, the same questions on both.
  compare: {
    nearAt: { x: 34, y: 42, w: 80, h: 76 },
    farAt: { x: 126, y: 42, w: 80, h: 76 },
    near: <path className="scene-ink" style={{ strokeWidth: 5 }} d="M50 62h46M50 80h34M50 98h22" />,
    far: <path className="scene-ink-far" style={{ strokeWidth: 5 }} d="M142 62h28M142 80h46M142 98h34" />,
  },
  // A page the model made: its heading, its words and a small chart.
  documents: {
    near: (
      <>
        <path className="scene-ink" d="M62 60h36" />
        <path className="scene-ink" opacity="0.45" d="M62 76h24M62 90h24M62 104h18" />
        <path className="scene-ink" style={{ strokeWidth: 7 }} d="M106 104v-12M119 104v-28M132 104v-19" />
      </>
    ),
    far: <path className="scene-ink-far" d="M156 40h26M156 54h16" />,
  },
  // Steps ticked off, and the one that is next.
  steps: {
    near: (
      <>
        <path className="scene-ink" d="m60 61 5 5 9-10M60 81l5 5 9-10" />
        <path className="scene-ink" opacity="0.45" d="M86 62h42M86 82h34M86 102h40" />
        <circle className="scene-lamp" cx="67" cy="102" r="6" />
      </>
    ),
    far: <path className="scene-ink-far" d="m156 42 5 5 9-10M178 42h8M156 60l5 5 9-10" />,
  },
  error: {
    dark: true,
    tilt: 6,
    near: <path className="scene-ink-dim" style={{ stroke: "var(--danger)" }} d="M84 40l10 20-12 13 17 12-8 33" />,
    far: <path className="scene-ink-dim" opacity="0.5" d="M160 42h20M160 56h12" />,
  },
  offline: {
    dark: true,
    nearAt: { x: 26, y: 48, w: 78, h: 62 },
    farAt: { x: 136, y: 32, w: 78, h: 62 },
    near: <path className="scene-ink-dim" d="M42 68h34M42 82h20" />,
    far: <path className="scene-ink-dim" opacity="0.6" d="M152 52h34M152 66h20" />,
    over: <path className="scene-ink-dim" style={{ stroke: "var(--lit-ink)" }} d="M104 78h8M128 66h8M116 63l-3-7M123 82l3 7" />,
  },
};

const WIDTH = { sm: 112, md: 176, lg: 232 } as const;

function Pane(props: { at: typeof NEAR; fill: string; edge: string; dark?: boolean; children?: ReactNode }) {
  const { at } = props;
  return (
    <>
      <rect
        x={at.x}
        y={at.y}
        width={at.w}
        height={at.h}
        rx="9"
        strokeWidth="1.5"
        className={props.dark ? "scene-dim" : props.edge}
        fill={props.dark ? undefined : `url(#${props.fill})`}
        fillOpacity="0.93"
      />
      {!props.dark && <path d={`M${at.x + 9} ${at.y + 2}h${at.w - 18}`} stroke="#fff" strokeOpacity="0.55" strokeWidth="1.5" strokeLinecap="round" />}
      {props.children}
    </>
  );
}

/** A drawing for an empty place, a first run, an error or no connection. Always beside words that
 *  say the same, so it is hidden from a screen reader. It is put together once as it appears;
 *  `still`: just there. */
export function Scene(props: { name: SceneName; size?: keyof typeof WIDTH; still?: boolean; className?: string }) {
  const d = DRAWINGS[props.name];
  const id = useId().replace(/[^\w-]/g, "");
  const ids: Ids = { near: `${id}n`, far: `${id}f`, cast: `${id}c` };
  const near = d.nearAt ?? NEAR;
  const far = d.farAt ?? FAR;
  const width = WIDTH[props.size ?? "md"];
  return (
    <svg
      aria-hidden
      data-scene={props.name}
      data-still={props.still ? "" : undefined}
      width={width}
      height={(width * 150) / 240}
      viewBox="0 0 240 150"
      fill="none"
      className={`scene ${props.className ?? ""}`}
    >
      <defs>
        <linearGradient id={ids.near} x1="0" y1="0" x2="0.6" y2="1">
          <stop className="scene-near-hi" />
          <stop className="scene-near-lo" offset="1" />
        </linearGradient>
        <linearGradient id={ids.far} x1="0" y1="0" x2="0.6" y2="1">
          <stop className="scene-far-hi" />
          <stop className="scene-far-lo" offset="1" />
        </linearGradient>
        <linearGradient id={ids.cast} x1="0" y1="0" x2="0.35" y2="1">
          <stop className="scene-cast-stop" stopOpacity="0.75" />
          <stop className="scene-cast-stop" offset="1" stopOpacity="0" />
        </linearGradient>
      </defs>
      {!d.dark && (
        <path className="scene-cast" fill={`url(#${ids.cast})`} d={`M${near.x + 4} 122h${near.w - 4}l42 24h-${near.w + 2}z`} />
      )}
      <path className="scene-floor" strokeOpacity="0.8" strokeLinecap="round" d="M20 122h200" />
      {d.under}
      <g className="scene-far">
        <Pane at={far} fill={ids.far} edge="scene-edge-far" dark={d.dark}>
          {d.far}
        </Pane>
      </g>
      <g className="scene-near">
        <g transform={d.tilt ? `rotate(${d.tilt} ${near.x} ${near.y + near.h})` : undefined}>
          <Pane at={near} fill={ids.near} edge="scene-edge-near" dark={d.dark}>
            {d.near}
          </Pane>
        </g>
      </g>
      {d.over}
    </svg>
  );
}

/** An empty place: its drawing, what it says, one line more, and what to do about it. `row`: the
 *  drawing at the left of the words, for a card or a narrow panel. `titleAs` when the words are the
 *  place's heading. */
export function EmptyPanel(props: {
  scene: SceneName;
  title?: ReactNode;
  titleAs?: "p" | "h2" | "h3";
  titleId?: string;
  children?: ReactNode;
  actions?: ReactNode;
  row?: boolean;
  size?: keyof typeof WIDTH;
  className?: string;
}) {
  const Title = props.titleAs ?? "p";
  const { row } = props;
  return (
    <div
      data-empty-panel={props.scene}
      className={
        (row ? "flex flex-wrap items-center gap-x-5 gap-y-3 text-left" : "flex flex-col items-center gap-3 px-4 py-8 text-center") +
        ` ${props.className ?? ""}`
      }
    >
      <Scene name={props.scene} size={props.size ?? (row ? "sm" : "md")} />
      <div className={`flex min-w-0 flex-col gap-1 ${row ? "min-w-48 flex-1" : "max-w-md items-center"}`}>
        {props.title && (
          <Title id={props.titleId} className="text-title text-balance">
            {props.title}
          </Title>
        )}
        {props.children && <div className="text-sm text-pretty text-fg-muted">{props.children}</div>}
        {props.actions && <div className={`mt-2.5 flex flex-wrap items-center gap-2 ${row ? "" : "justify-center"}`}>{props.actions}</div>}
      </div>
    </div>
  );
}
