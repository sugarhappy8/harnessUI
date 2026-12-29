import { DropdownMenu } from "radix-ui";
import { Cpu, Gpu, MemoryStick, Settings2 } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { Placement, Reading, UsageNow } from "../lib/types";
import { usePageVisible, usePoll } from "../lib/usePoll";
import {
  amountGb,
  amountNumber,
  capacityGb,
  modelUsesWords,
  partsTotal,
  percentWords,
  placementWords,
  USAGE_MENU,
  usageGapWords,
  usageIcons,
  usageLead,
  usageLine,
  usageParts,
} from "../lib/words";
import { useApp } from "../store/app";
import { visiblePath } from "./FolderChip";
import { Meter } from "./light/Meter";
import { openModelSettings } from "./ModelSettings";
import { FOCUS_RING } from "./ui/styles";
import { Tip } from "./ui/Tip";

/** The usage line asks every 1.5 seconds while the window is visible (I6-9). */
const usageDelay = () => 1500;
/** One reading (looked up when called, so a missing command is just a failed reading). */
const readUsage = () => ipc.usageNow();

const ICON = { graphics: Gpu, processor: Cpu, memory: MemoryStick } as const;

/** One row of the menu: its words, and why a figure is missing on a line of its own. */
function Row(props: { text: string; why?: string | null; indent?: boolean; share?: number | null; model?: number | null }) {
  return (
    <div className={`px-2.5 py-0.5 text-xs ${props.indent ? "pl-5" : ""}`}>
      <p>{props.text}</p>
      {props.share != null && <Meter value={props.share} model={props.model} className="my-1 block! w-full!" />}
      {props.why && <p className="text-fg-muted">{props.why}</p>}
    </div>
  );
}

/** Why a reading is missing, as the visible text on its row; null when it is there. */
function whyOf<T>(r: Reading<T>, what: Parameters<typeof usageGapWords>[1], apple: boolean): string | null {
  return r.kind === "notAvailable" ? usageGapWords(r.why, what, apple) : null;
}

/** What part of the graphics card's and of the computer's memory the model in memory takes, 0 to 1,
 *  where it is known. */
function modelShares(now: UsageNow, placement: Placement | null): { graphicsMemory: number | null; memory: number | null } {
  const g = now.graphics;
  const card = g.kind === "value" ? g.value.memoryTotalBytes : null;
  const m = now.memory.kind === "value" ? now.memory.value.totalBytes : null;
  const share = (used: number, total: number | null) => (total !== null && total > 0 ? used / total : null);
  return {
    graphicsMemory: placement?.graphics && !now.unified ? share(partsTotal(placement.graphics.use), card) : null,
    memory: placement ? share(partsTotal(placement.computer), m) : null,
  };
}

/** One form of the line: whole figures, one after another. What has no room goes onto a second row
 *  that is not seen, so a figure shows whole or not at all, and never its meter without its words.
 *  The dots between them are kept in the text and only not drawn: the gaps part them. `meters`: a
 *  small meter beside each draws that same figure. */
function Figures(props: {
  parts: ReturnType<typeof usageParts>;
  meters?: boolean;
  model: { graphicsMemory: number | null; memory: number | null };
}) {
  return props.parts.map((p, i) => (
    <span
      key={p.kind}
      data-usage-part={p.kind}
      className={`inline-flex shrink-0 items-center gap-1.5 ${i === 0 ? "" : p.kind === "graphicsMemory" ? "ml-2.5" : "ml-4"}`}
    >
      {i > 0 && <span className="sr-only"> · </span>}
      {p.name && <span>{`${p.name} `}</span>}
      {props.meters && (
        <Meter value={p.share} model={p.kind === "graphicsMemory" || p.kind === "memory" ? props.model[p.kind] : null} />
      )}
      <span className="text-fg">{p.value}</span>
    </span>
  ));
}

/** The box a form of the line stands in: one row high. */
const FORM = "h-5 flex-wrap items-center overflow-hidden leading-5";

/** The menu's rows for this computer (6.1). Rows about the model show only while a local model is loaded. */
function UsageMenu(props: { now: UsageNow; localPath: string | null }) {
  const { now, localPath } = props;
  const runtime = useApp((s) => s.runtime);
  const apple = now.unified;
  // A backend without item 6 sends no `placement`.
  const placement = localPath !== null && runtime?.state === "ready" ? (runtime.placement ?? null) : null;
  const g = now.graphics;
  const model = modelShares(now, placement);
  const share = Object.fromEntries(usageParts(now, "wide").map((p) => [p.kind, p.share]));
  const graphicsName = apple ? "Apple graphics" : "Graphics card";

  const graphics =
    g.kind === "notAvailable" && g.why === "noGraphicsCard" ? null : g.kind === "value" ? (
      <>
        <Row text={g.value.name.trim() ? `${graphicsName} · ${visiblePath(g.value.name)}` : graphicsName} />
        <Row
          indent
          text={`Busy: ${percentWords(g.value.busyPercent)}`}
          why={whyOf(g.value.busyPercent, "graphicsBusy", apple)}
          share={share.graphics}
        />
        {(() => {
          const used = g.value.memoryUsedBytes;
          const total = g.value.memoryTotalBytes;
          const why = whyOf(used, "graphicsMemory", apple);
          const shown = used.kind === "value" ? amountNumber(used.value) : used.kind === "measuring" ? "…" : "–";
          if (apple) {
            return (
              <Row
                indent
                text={used.kind === "value" ? `Apple graphics: ${amountGb(used.value)} of the computer's memory` : `Apple graphics: ${shown}`}
                why={why}
              />
            );
          }
          const of = total !== null && total > 0 ? `${shown} of ${capacityGb(total)}` : used.kind === "value" ? amountGb(used.value) : shown;
          return <Row indent text={`Memory: ${of} in use by all programs`} why={why} share={share.graphicsMemory} model={model.graphicsMemory} />;
        })()}
        {placement?.graphics && <Row indent text={modelUsesWords(placement.graphics.use)} />}
      </>
    ) : (
      <>
        <Row text={graphicsName} />
        <Row
          indent
          text={g.kind === "measuring" ? "Busy: …" : "Busy: –"}
          why={whyOf(g, "graphicsBusy", apple)}
        />
      </>
    );

  const cpu = now.processorPercent;
  const threads = `${now.threads.toLocaleString("en-US")} ${now.threads === 1 ? "thread" : "threads"}`;
  const cpuText = cpu.kind === "value" ? `Processor: ${percentWords(cpu)} busy · ${threads}` : `Processor: ${percentWords(cpu)} · ${threads}`;
  const m = now.memory;
  const modelHere = placement ? ` · the model: ${amountGb(partsTotal(placement.computer))}` : "";
  const memText =
    m.kind === "value"
      ? `Memory: ${amountNumber(m.value.usedBytes)} of ${capacityGb(m.value.totalBytes)} in use${modelHere}`
      : `Memory: ${m.kind === "measuring" ? "…" : "–"}${modelHere}`;

  return (
    <>
      <DropdownMenu.Label className="px-2.5 pt-1 pb-1.5 text-xs font-medium">{USAGE_MENU.title}</DropdownMenu.Label>
      <div className="space-y-0.5 pb-1">
        {graphics}
        <Row text={cpuText} why={whyOf(cpu, "processor", apple)} share={share.processor} />
        <Row text={memText} why={whyOf(m, "memory", apple)} share={share.memory} model={model.memory} />
        {placement && <Row text={`Where the model went: ${placementWords(placement, apple)}`} />}
      </div>
      <p className="px-2.5 py-1 text-xs text-fg-muted">{USAGE_MENU.privacy}</p>
      {localPath !== null && (
        <>
          <DropdownMenu.Separator className="my-1 h-px bg-border" />
          <DropdownMenu.Item
            className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
            onSelect={() => openModelSettings(localPath)}
          >
            <Settings2 size={14} aria-hidden /> Model settings…
          </DropdownMenu.Item>
        </>
      )}
    </>
  );
}

/** [0.5.0 B1.1] Plain-text computer usage line shown inside the compact header's More menu while
 *  the menu is open; nothing while the first reading is on its way. */
export function UsageText() {
  const visible = usePageVisible();
  const now = usePoll<UsageNow>(visible, readUsage, usageDelay);
  if (!now) return null;
  const text = usageLine(now, "wide");
  return (
    <span
      data-usage-text
      title={text} // title: shows the whole cut-off name
      className="block truncate text-xs text-fg-muted tabular-nums"
    >
      {text}
    </span>
  );
}

/**
 * This computer's usage beside the model name in the chat header (item 6, 6.1): how busy the
 * graphics card and the processor are and how much memory is in use, read on this computer
 * only, every 1.5 seconds while the window is visible. Always shown, whatever model the chat
 * uses (also none, and on the welcome screen): it is the computer's usage. Its form follows
 * the header's width (the header is the `@container`); the whole line opens a menu with every
 * figure, why one is missing, and where the loaded local model went.
 */
export function UsageLine(props: {
  /** [0.5.0 B2] In a wide header beside the chat's buttons: one figure, by the room its own place
   *  (the `usage` container) has: its icon and number, then its words and meter, then as many of
   *  the three as fit whole. */
  crowded?: boolean;
} = {}) {
  const visible = usePageVisible();
  const now = usePoll<UsageNow>(visible, readUsage, usageDelay);
  const modelRef = useApp((s) => s.detail?.chat.modelRef ?? null);
  const localPath = modelRef?.startsWith("local:") ? modelRef.slice(6) : null;
  // The model in memory, whichever chat is open: it is the computer's usage.
  const placement = useApp((s) => (s.runtime?.state === "ready" ? (s.runtime.placement ?? null) : null));

  if (!now) {
    // Its place, while the first reading is on its way (or not answered).
    return <div className="h-5" aria-hidden data-usage="waiting" />;
  }
  // The narrowest form; the header keeps room for its icons by their number (`data-icons`).
  const icons = usageIcons(now);
  const crowded = props.crowded === true;
  const lead = usageLead(now);
  const model = modelShares(now, placement);
  // The room the one figure needs with its words and meter, in a wide font too ("Graphics card" is
  // the longest name).
  const long = lead === "graphics";
  return (
    <DropdownMenu.Root>
      <Tip content={usageLine(now, "wide")}>
        <DropdownMenu.Trigger asChild>
          <button
            type="button"
            aria-label="Computer usage"
            className={`block max-w-full min-w-0 rounded-md px-1.5 text-left text-xs whitespace-nowrap text-fg-muted tabular-nums hover:text-fg ${FOCUS_RING}`}
          >
            {crowded ? (
              // Beside a chat's buttons: one figure (`usageLead`), then as many of the three as
              // fit whole. Every figure is in the menu it opens.
              <>
                <span className={`hidden ${long ? "@min-[11.5rem]/usage:flex" : "@min-[9.5rem]/usage:flex"} @min-[22rem]/usage:hidden ${FORM}`} data-usage="one">
                  <Figures parts={usageParts(now, "small").filter((p) => p.kind === lead)} meters model={model} />
                </span>
                <span className={`hidden @min-[22rem]/usage:flex ${FORM}`} data-usage="small">
                  <Figures parts={usageParts(now, "small")} meters model={model} />
                </span>
              </>
            ) : (
              <>
                <span className={`hidden @min-[60rem]:flex ${FORM}`} data-usage="wide">
                  <Figures parts={usageParts(now, "wide")} meters model={model} />
                </span>
                <span className={`hidden @3xl:flex @min-[60rem]:hidden ${FORM}`} data-usage="medium">
                  <Figures parts={usageParts(now, "medium")} model={model} />
                </span>
                <span className={`hidden @2xl:flex @3xl:hidden ${FORM}`} data-usage="small">
                  <Figures parts={usageParts(now, "small")} model={model} />
                </span>
              </>
            )}
            <span className={`inline-flex items-center gap-2 ${!crowded ? "@2xl:hidden" : long ? "@min-[11.5rem]/usage:hidden" : "@min-[9.5rem]/usage:hidden"}`} data-usage="icons" data-icons={icons.length}>
              {(crowded ? icons.filter((i) => i.kind === lead) : icons).map((i) => {
                const Icon = ICON[i.kind];
                return (
                  <span
                    key={i.kind}
                    className="inline-flex items-center gap-0.5"
                    data-usage-icon={i.kind}
                  >
                    <span role="img" aria-label={i.label} className="inline-flex">
                      <Icon size={12} aria-hidden />
                    </span>
                    {i.value}
                  </span>
                );
              })}
            </span>
          </button>
        </DropdownMenu.Trigger>
      </Tip>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          sideOffset={4}
          className="z-50 max-w-sm min-w-72 rounded-xl border border-border bg-surface p-1.5 shadow-pop"
        >
          <UsageMenu now={now} localPath={localPath} />
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
