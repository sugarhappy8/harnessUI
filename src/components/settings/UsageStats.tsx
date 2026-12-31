// [1.1.0 V3] Settings -> Diagnostics: how much the models have written, and how fast. The numbers
// come from the chats on this computer (`chat_usage_stats`) and go nowhere from here.
import { useEffect, useId, useRef, useState } from "react";
import * as ipc from "../../lib/ipc";
import type { ChatModelUsage, ChatUsageStats, ErrorInfo, ModelOption } from "../../lib/types";
import { USAGE_WORDS } from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { replyModelName } from "../chat/ChatParts";
import { ErrorBanner } from "../ErrorBanner";
import { folderName, visiblePath } from "../FolderChip";
import { SkeletonLines } from "../light/Skeleton";
import { ChipGroup } from "../ui/ChipGroup";
import { FOCUS_RING } from "../ui/styles";
import { SettingsCard } from "./SettingsPage";

type Range = keyof typeof USAGE_WORDS.ranges;
const RANGES: readonly Range[] = ["week", "month", "all"];
const DAYS: Record<Range, number | null> = { week: 7, month: 30, all: null };

/** What came back, with the time it was asked for. */
type Answer = { range: Range; stats: ChatUsageStats } | { range: Range; error: ErrorInfo };

/** The app's model server calls whatever it holds by this one name (`MODEL_ALIAS` in
 *  crates/runtime), so a paired computer's replies carry it in place of a model's name. */
const SERVER_ALIAS = "harnessui-local";

/** A row's name: the model as its replies are signed in the chat, also once it is deleted. A
 *  paired computer's row is named after the computer, because its replies do not say which model
 *  was loaded there then. */
function rowName(ref: string | null, options: ModelOption[]): string {
  const listed = options.find((o) => o.ref === ref);
  if (listed?.source === "computer") return USAGE_WORDS.onComputer(listed.computerName ?? listed.label);
  const name = replyModelName(ref, options) ?? USAGE_WORDS.noModel;
  return name === SERVER_ALIAS ? USAGE_WORDS.otherComputer : name;
}

/** The names of all rows. Files of one name (the models folder moved, two copies) get their folder. */
function rowNames(rows: readonly ChatModelUsage[], options: ModelOption[]): string[] {
  const names = rows.map((r) => rowName(r.modelRef, options));
  return names.map((name, i) => {
    const ref = rows[i]!.modelRef;
    if (!ref?.startsWith("local:") || names.indexOf(name) === names.lastIndexOf(name)) return name;
    return USAGE_WORDS.inFolder(name, folderName(ref.slice("local:".length).replace(/[\\/][^\\/]*$/, "")));
  });
}

const count = (n: number) => n.toLocaleString("en-US");

function speedWords(tokensPerSecond: number | null): string {
  if (tokensPerSecond === null) return USAGE_WORDS.notRecorded;
  return tokensPerSecond < 0.1 ? USAGE_WORDS.tooSlow : tokensPerSecond.toFixed(1);
}

/** Tokens as they are shown. A model reads something for every reply, so none read and none
 *  written means that nothing was recorded (some endpoints do not say). */
function tokenWords(t: { promptTokens: number; completionTokens: number }): { read: string; written: string } {
  if (t.promptTokens === 0 && t.completionTokens === 0) {
    return { read: USAGE_WORDS.notRecorded, written: USAGE_WORDS.notRecorded };
  }
  return { read: count(t.promptTokens), written: count(t.completionTokens) };
}

// (The lines are the cells' own: a row's would scroll away from under the head.)
const HEAD = "sticky top-0 z-10 border-b border-border bg-surface px-2 py-1.5 align-bottom font-medium";
const FIGURE = "px-2 py-1.5 text-right whitespace-nowrap";

function Results(props: { range: Range; stats: ChatUsageStats }) {
  const { range, stats } = props;
  const options = useApp((s) => s.modelOptions);
  const captionId = useId();
  const noteId = useId();
  if (stats.replies === 0) return <p className="text-sm text-fg-muted">{USAGE_WORDS.empty[range]}</p>;
  const names = rowNames(stats.models, options);
  const tokens = tokenWords(stats);
  const totals = [
    [USAGE_WORDS.replies, count(stats.replies)],
    [USAGE_WORDS.read, tokens.read],
    [USAGE_WORDS.written, tokens.written],
    [USAGE_WORDS.thinking, stats.thinkingMs > 0 ? USAGE_WORDS.time(stats.thinkingMs) : USAGE_WORDS.noThinking],
  ] as const;
  return (
    <div className="space-y-3">
      <dl className="grid grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))] gap-x-4 gap-y-2">
        {totals.map(([name, value]) => (
          <div key={name}>
            <dt className="text-xs text-fg-muted">{name}</dt>
            <dd className="text-section tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
      {/* The keyboard can reach the box and scroll it, as a wide table's in a reply. */}
      <div
        role="region"
        aria-labelledby={captionId}
        tabIndex={0}
        className={`slab max-h-[min(20rem,45vh)] overflow-auto rounded-xl px-1.5 pb-1 ${FOCUS_RING}`}
      >
        <table aria-describedby={noteId} className="w-full border-separate border-spacing-0 text-left text-xs tabular-nums">
          <caption id={captionId} className="sr-only">
            {USAGE_WORDS.table[range]}
          </caption>
          <thead className="text-fg-muted">
            <tr>
              <th scope="col" className={HEAD}>
                {USAGE_WORDS.model}
              </th>
              {[USAGE_WORDS.replies, USAGE_WORDS.read, USAGE_WORDS.written, USAGE_WORDS.speed].map((name) => (
                <th key={name} scope="col" className={`${HEAD} text-right`}>
                  {name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {stats.models.map((m, i) => {
              const { read, written } = tokenWords(m);
              return (
                <tr key={m.modelRef ?? ""} className="align-top [&:not(:last-child)>*]:border-b [&>*]:border-border/60">
                  <th scope="row" className="min-w-36 px-2 py-1.5 font-normal wrap-anywhere">
                    <bdi dir="ltr">{visiblePath(names[i]!)}</bdi>
                  </th>
                  <td className={FIGURE}>{count(m.replies)}</td>
                  <td className={FIGURE}>{read}</td>
                  <td className={FIGURE}>{written}</td>
                  <td className={FIGURE}>{speedWords(m.tokensPerSecond)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <p id={noteId} className="text-xs text-fg-muted">
        {USAGE_WORDS.counts}
      </p>
    </div>
  );
}

export function UsageStats() {
  const [range, setRange] = useState<Range>("month");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [tries, setTries] = useState(0);
  const body = useRef<HTMLDivElement>(null);

  useEffect(() => {
    // An answer for a time that is not chosen any more is dropped, however late it comes.
    let current = true;
    ipc.chatUsageStats(DAYS[range]).then(
      (stats) => {
        if (current) setAnswer({ range, stats });
      },
      (err: unknown) => {
        if (current) setAnswer({ range, error: toErrorInfo(err) });
      },
    );
    return () => {
      current = false;
    };
  }, [range, tries]);

  function tryAgain() {
    // The button goes with its notice: the focus waits where the numbers come.
    body.current?.focus();
    setAnswer(null);
    setTries((n) => n + 1);
  }

  const counting = answer?.range !== range;
  const stats = answer && "stats" in answer ? answer.stats : null;
  const error = answer && "error" in answer && !counting ? answer.error : null;
  return (
    <SettingsCard
      title={USAGE_WORDS.title}
      description={USAGE_WORDS.intro}
      action={
        <ChipGroup
          look="tabs"
          label={USAGE_WORDS.range}
          value={range}
          options={RANGES.map((r) => ({ value: r, label: USAGE_WORDS.ranges[r] }))}
          onChange={setRange}
        />
      }
    >
      <p role="status" className="sr-only">
        {counting ? USAGE_WORDS.loading : stats ? USAGE_WORDS.counted[range](stats.replies) : ""}
      </p>
      {/* While another time is counted the last numbers keep their place, so the page does not
          jump, and they fade when that takes long enough to notice. */}
      <div
        ref={body}
        tabIndex={-1}
        aria-busy={counting}
        className={`rounded-lg ${counting && stats ? "opacity-50 transition-opacity delay-150" : ""} ${FOCUS_RING}`}
      >
        {error ? (
          <ErrorBanner error={error} action={{ label: USAGE_WORDS.tryAgain, onClick: tryAgain, secondary: true }} />
        ) : stats ? (
          <Results range={answer!.range} stats={stats} />
        ) : (
          <SkeletonLines lines={4} />
        )}
      </div>
    </SettingsCard>
  );
}
