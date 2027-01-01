// [0.7.0 C10] Side-by-side answer comparison sheet for 2–3 models with blind mode and diff summary.
import { useMemo } from "react";
import { Dialog } from "radix-ui";
import { Check, Diff, Eye, Loader2, Square, X } from "lucide-react";
import { COMPARE_ANSWERS, COMPARE_REASONING, THINKING_HEADER } from "../lib/words";
import { useApp } from "../store/app";
import { useCompareAnswers } from "../store/compareAnswers";
import { Markdown } from "./Markdown";
import { ErrorBanner } from "./ErrorBanner";
import { ThinkingFold } from "./chat/ChatParts";
import { Changing } from "./light/Changing";
import { DoneMark, FailedMark, useJustHappened } from "./light/Marks";
import { SkeletonLines } from "./light/Skeleton";
import { SwitchField } from "./ui/SwitchField";
import { FOCUS_RING } from "./ui/styles";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";

/** How a model's answer went, beside its name. */
function ColumnMark(props: { status: string }) {
  const done = useJustHappened(props.status === "done");
  const failed = useJustHappened(props.status === "error");
  if (props.status === "loading" || props.status === "streaming") {
    return <Loader2 size={13} className="shrink-0 animate-spin" aria-hidden />;
  }
  if (props.status === "done") return <DoneMark draw={done} />;
  if (props.status === "error") return <FailedMark draw={failed} />;
  return null;
}

export function CompareAnswers() {
  const open = useCompareAnswers((s) => s.open);
  const userText = useCompareAnswers((s) => s.userText);
  const selectedRefs = useCompareAnswers((s) => s.selectedRefs);
  const blind = useCompareAnswers((s) => s.blind);
  const revealed = useCompareAnswers((s) => s.revealed);
  const running = useCompareAnswers((s) => s.running);
  const columns = useCompareAnswers((s) => s.columns);
  const diffText = useCompareAnswers((s) => s.diffText);
  const diffRunning = useCompareAnswers((s) => s.diffRunning);
  const diffError = useCompareAnswers((s) => s.diffError);
  const chosenMessageId = useCompareAnswers((s) => s.chosenMessageId);

  const close = useCompareAnswers((s) => s.close);
  const toggleModel = useCompareAnswers((s) => s.toggleModel);
  const setBlind = useCompareAnswers((s) => s.setBlind);
  const reveal = useCompareAnswers((s) => s.reveal);
  const run = useCompareAnswers((s) => s.run);
  const stop = useCompareAnswers((s) => s.stop);
  const askDifferences = useCompareAnswers((s) => s.askDifferences);
  const selectAnswer = useCompareAnswers((s) => s.useAnswer);

  const allOptions = useApp((s) => s.modelOptions);
  // Not the models this version cannot open: they could only fail to load.
  const modelOptions = useMemo(() => allOptions.filter((o) => !o.cantOpen), [allOptions]);
  const finishedCount = columns.filter((c) => c.messageId !== null && c.text.trim() !== "").length;
  const canAskDiff = !running && !diffRunning && finishedCount >= 2;

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (!next) close();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content className="fixed top-1/2 left-1/2 flex h-[44rem] max-h-[calc(100vh-3rem)] w-[66rem] max-w-[96vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop">
          <div className="dialog-bar flex items-center justify-between rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">{COMPARE_ANSWERS.title}</Dialog.Title>
            <Dialog.Close
              className={`rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              aria-label="Close compare answers"
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">{COMPARE_ANSWERS.lead}</Dialog.Description>

          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto fade-foot p-5 pb-7">
            <div className="said rounded-xl px-3.5 py-2.5 text-sm">
              <p className="line-clamp-3 whitespace-pre-wrap text-fg">{userText}</p>
            </div>

            {modelOptions.length < 2 ? (
              <p className="text-sm text-fg-muted">{COMPARE_ANSWERS.noModels}</p>
            ) : (
              <div className="slab space-y-3 rounded-xl p-3.5">
                <p className="text-xs font-medium text-fg-muted">{COMPARE_ANSWERS.pickModels}</p>
                <div className="flex flex-wrap gap-2">
                  {modelOptions.map((opt) => {
                    const checked = selectedRefs.includes(opt.ref);
                    const disabled = running || (!checked && selectedRefs.length >= 3);
                    return (
                      <button
                        key={opt.ref}
                        type="button"
                        disabled={disabled}
                        aria-pressed={checked}
                        onClick={() => toggleModel(opt.ref)}
                        className={`raised inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs ${FOCUS_RING} ${
                          checked ? "font-medium" : "disabled:opacity-40"
                        }`}
                      >
                        {checked && <Check size={12} className="pop-on text-accent" aria-hidden />}
                        <span className="max-w-52 truncate">{opt.label}</span>
                      </button>
                    );
                  })}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
                  <SwitchField
                    checked={blind}
                    disabled={running}
                    onChange={setBlind}
                    label={COMPARE_ANSWERS.blindLabel}
                    description={COMPARE_ANSWERS.blindHint}
                  />
                  <div className="flex items-center gap-2">
                    {blind && !revealed && columns.length > 0 && (
                      <button type="button" onClick={reveal} className={`${SECONDARY_BUTTON} flex items-center gap-1.5`}>
                        <Eye size={14} aria-hidden />
                        {COMPARE_ANSWERS.reveal}
                      </button>
                    )}
                    {running || diffRunning ? (
                      <button type="button" onClick={() => void stop()} className={`${SECONDARY_BUTTON} flex items-center gap-1.5`}>
                        <Square size={13} aria-hidden />
                        {COMPARE_ANSWERS.stop}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={selectedRefs.length < 2}
                        onClick={() => void run()}
                        className={`${PRIMARY_BUTTON} disabled:opacity-40`}
                      >
                        {COMPARE_ANSWERS.run}
                      </button>
                    )}
                  </div>
                </div>
              </div>
            )}

            {columns.length > 0 && (
              <div
                className={`grid gap-3 ${columns.length === 3 ? "grid-cols-1 lg:grid-cols-3" : "grid-cols-1 md:grid-cols-2"}`}
              >
                {columns.map((col, idx) => {
                  const title = blind && !revealed ? COMPARE_ANSWERS.blindName(idx) : col.label;
                  const isChosen = col.messageId !== null && chosenMessageId === col.messageId;
                  return (
                    <section
                      key={col.modelRef}
                      aria-label={title}
                      className={`${isChosen ? "slab-lit" : "slab"} enter flex min-h-64 flex-col rounded-xl p-3.5`}
                    >
                      <div className="mb-2 flex items-center justify-between gap-2 border-b border-border/70 pb-2">
                        <h3 className="min-w-0 truncate text-sm font-semibold">
                          <Changing value={title} className="max-w-full truncate align-bottom" />
                        </h3>
                        <span className="flex shrink-0 items-center gap-1.5 text-xs text-fg-muted">
                          {col.status === "queued"
                            ? COMPARE_ANSWERS.alreadyQueued
                            : col.status === "loading"
                              ? "Loading…"
                              : col.status === "streaming"
                                ? COMPARE_ANSWERS.running
                                : null}
                          {/* No tick for one that was stopped before it wrote anything. */}
                          <ColumnMark status={col.status === "done" && col.messageId === null ? "idle" : col.status} />
                        </span>
                      </div>
                      <div className="min-h-0 flex-1 overflow-y-auto text-sm">
                        {col.error && <ErrorBanner error={col.error} />}
                        {/* [1.1.0 V7] The reasoning, folded, above the answer. While only it has come, its line
                            says so, and the placeholder lines below stay until the words do. */}
                        {col.reasoning && (
                          <ThinkingFold
                            label={col.status === "streaming" && !col.text ? COMPARE_REASONING.thinkingNow : THINKING_HEADER.thinking}
                            text={col.reasoning}
                          />
                        )}
                        {col.text ? (
                          <div className={col.status === "streaming" ? "chat-live" : undefined}>
                            <Markdown text={col.text} />
                          </div>
                        ) : col.status === "streaming" || col.status === "loading" ? (
                          <>
                            <p className="sr-only">{COMPARE_ANSWERS.running}</p>
                            <SkeletonLines lines={4} className="pt-1" />
                          </>
                        ) : col.status === "queued" ? (
                          <p className="text-xs text-fg-muted">{COMPARE_ANSWERS.alreadyQueued}</p>
                        ) : null}
                      </div>
                      <div className="mt-3 flex justify-end border-t border-border/70 pt-2.5">
                        <button
                          type="button"
                          disabled={running || col.messageId === null}
                          onClick={() => void selectAnswer(col)}
                          className={`${isChosen ? PRIMARY_BUTTON : SECONDARY_BUTTON} text-xs disabled:opacity-40`}
                        >
                          {isChosen ? COMPARE_ANSWERS.using : COMPARE_ANSWERS.useThis}
                        </button>
                      </div>
                    </section>
                  );
                })}
              </div>
            )}

            {(canAskDiff || diffRunning || diffText || diffError) && (
              <section className="slab space-y-2 rounded-xl p-3.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="flex items-center gap-1.5 text-sm font-medium">
                    <Diff size={14} className="text-accent" aria-hidden />
                    {COMPARE_ANSWERS.whatsDifferentTitle}
                  </h3>
                  <button
                    type="button"
                    disabled={!canAskDiff}
                    onClick={() => void askDifferences()}
                    className={`${SECONDARY_BUTTON} text-xs disabled:opacity-40`}
                  >
                    {diffRunning ? COMPARE_ANSWERS.whatsDifferentLoading : COMPARE_ANSWERS.whatsDifferent}
                  </button>
                </div>
                {diffError && <ErrorBanner error={diffError} />}
                {diffRunning && !diffText && <SkeletonLines lines={3} className="py-1" />}
                {diffText && (
                  <div className="text-sm">
                    <Markdown text={diffText} />
                  </div>
                )}
              </section>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
