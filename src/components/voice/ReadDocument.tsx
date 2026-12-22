import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { BookOpen, FolderOutput, Loader2, Pause, Play, Plus, Trash2 } from "lucide-react";
import { confirmBox } from "../../lib/confirm";
import { AUDIOBOOK_WORDS } from "../../lib/words";
import { useBooks } from "../../store/books";
import { useVoice } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { BOX, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { CheckboxField } from "../ui/CheckboxField";
import { SelectField } from "../ui/SelectField";
import type { VoiceBook, VoiceBookPronunciation } from "./types";

const DEFAULT_MODEL_VALUE = "__default__";

/** [0.7.0 C21] Full-page *Read a document* / Audiobooks view inside Voice. */
export function ReadDocumentView() {
  const loaded = useBooks((s) => s.loaded);
  const books = useBooks((s) => s.books);
  const selectedId = useBooks((s) => s.selectedId);
  const busy = useBooks((s) => s.busy);
  const error = useBooks((s) => s.error);
  const notice = useBooks((s) => s.notice);
  const voiceModels = useVoice((s) => s.models);
  const installedModels = voiceModels?.installed ?? [];

  const [newFrom, setNewFrom] = useState("");
  const [newTo, setNewTo] = useState("");

  useEffect(() => {
    if (!loaded) void useBooks.getState().load();
  }, [loaded]);

  const active: VoiceBook | null = books.find((b) => b.id === selectedId) ?? books[0] ?? null;

  async function openDocument() {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Documents", extensions: ["epub", "pdf", "txt", "md", "markdown"] }],
    });
    if (typeof selected === "string") {
      await useBooks.getState().open(selected);
    }
  }

  async function exportBook(book: VoiceBook) {
    const folder = await openDialog({ directory: true, multiple: false });
    if (typeof folder === "string") {
      await useBooks.getState().exportTo(book.id, folder);
    }
  }

  async function deleteBook(book: VoiceBook) {
    if (!(await confirmBox(AUDIOBOOK_WORDS.confirmDelete))) return;
    await useBooks.getState().remove(book.id);
  }

  async function addPronunciation(book: VoiceBook) {
    const from = newFrom.trim();
    const to = newTo.trim();
    if (!from || !to) return;
    const next: VoiceBookPronunciation[] = [
      ...book.pronunciations.filter((p) => p.from.toLowerCase() !== from.toLowerCase()),
      { from, to },
    ];
    setNewFrom("");
    setNewTo("");
    await useBooks.getState().update(book.id, { pronunciations: next });
  }

  async function removePronunciation(book: VoiceBook, from: string) {
    const next = book.pronunciations.filter((p) => p.from !== from);
    await useBooks.getState().update(book.id, { pronunciations: next });
  }

  async function copyRulesFrom(target: VoiceBook, sourceId: string) {
    const src = books.find((b) => b.id === sourceId);
    if (!src || src.pronunciations.length === 0) return;
    const merged = [...target.pronunciations];
    for (const rule of src.pronunciations) {
      if (!merged.some((p) => p.from.toLowerCase() === rule.from.toLowerCase())) {
        merged.push(rule);
      }
    }
    await useBooks.getState().update(target.id, { pronunciations: merged });
  }

  const otherBooksWithRules = active
    ? books.filter((b) => b.id !== active.id && b.pronunciations.length > 0)
    : [];

  return (
    <div data-read-document-view className="mx-auto flex w-full max-w-5xl flex-col gap-4 px-4 pt-4 pb-8">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="text-lg font-semibold">{AUDIOBOOK_WORDS.title}</h2>
          <p className="mt-0.5 text-sm text-fg-muted">{AUDIOBOOK_WORDS.subtitle}</p>
        </div>
        <button
          type="button"
          disabled={busy}
          onClick={() => void openDocument()}
          className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}
        >
          <BookOpen size={15} aria-hidden />
          {AUDIOBOOK_WORDS.openDocument}
        </button>
      </div>

      {error && <ErrorBanner error={error} onDismiss={() => useBooks.getState().dismissError()} />}
      {notice && (
        <p role="status" className="text-sm text-success">
          {AUDIOBOOK_WORDS.exported(Number(notice))}
        </p>
      )}

      {books.length === 0 ? (
        <div className="flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed border-border bg-surface/50 px-6 py-12 text-center">
          <BookOpen size={28} aria-hidden className="text-fg-muted" />
          <p className="text-sm text-fg-muted">{AUDIOBOOK_WORDS.dropHint}</p>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-[15rem_1fr]">
          <aside className="flex flex-col gap-1.5 rounded-2xl border border-border bg-surface p-2">
            {books.map((book) => {
              const selected = active?.id === book.id;
              return (
                <button
                  key={book.id}
                  type="button"
                  onClick={() => useBooks.getState().select(book.id)}
                  className={`flex flex-col items-start gap-0.5 rounded-xl px-3 py-2 text-left text-sm transition ${
                    selected ? "bg-accent/12 font-medium text-accent" : "hover:bg-bg-muted"
                  }`}
                >
                  <span className="w-full truncate">{book.title}</span>
                  <span className="text-xs text-fg-muted tabular-nums">
                    {book.state} · {book.partsDone}/{book.partsTotal}
                  </span>
                </button>
              );
            })}
          </aside>

          {active && (
            <section className="flex min-w-0 flex-col gap-4 rounded-2xl border border-border bg-surface p-4">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="min-w-0">
                  <h3 className="text-base font-semibold break-words">{active.title}</h3>
                  <p className="text-xs text-fg-muted">
                    {active.sourceName} · {active.modelName || "Default voice model"}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {active.state === "working" ? (
                    <button
                      type="button"
                      onClick={() => void useBooks.getState().pause(active.id)}
                      className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
                    >
                      <Pause size={14} aria-hidden />
                      {AUDIOBOOK_WORDS.pause}
                    </button>
                  ) : active.state === "paused" || active.state === "stopped" || active.state === "failed" ? (
                    <button
                      type="button"
                      onClick={() => void useBooks.getState().resume(active.id)}
                      className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}
                    >
                      <Play size={14} aria-hidden />
                      {AUDIOBOOK_WORDS.resume}
                    </button>
                  ) : active.state === "draft" ? (
                    <button
                      type="button"
                      onClick={() => void useBooks.getState().start(active.id)}
                      className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}
                    >
                      <Play size={14} aria-hidden />
                      {AUDIOBOOK_WORDS.start}
                    </button>
                  ) : null}

                  {active.chapters.some((c) => c.state === "done") && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void exportBook(active)}
                      className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
                    >
                      <FolderOutput size={14} aria-hidden />
                      {AUDIOBOOK_WORDS.exportChapters}
                    </button>
                  )}

                  <button
                    type="button"
                    disabled={active.state === "working"}
                    onClick={() => void deleteBook(active)}
                    className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
                  >
                    <Trash2 size={14} aria-hidden />
                    {AUDIOBOOK_WORDS.deleteBook}
                  </button>
                </div>
              </div>

              {active.state === "working" && (
                <div role="status" className="flex items-center gap-2 text-xs text-fg-muted">
                  <Loader2 size={14} aria-hidden className="animate-spin text-accent" />
                  <span className="tabular-nums">
                    {active.partsDone} / {active.partsTotal} parts spoken
                  </span>
                </div>
              )}

              {active.error && <ErrorBanner error={active.error} />}

              {installedModels.length > 0 && active.state !== "working" && (
                <div className="flex max-w-xs flex-col gap-1 text-xs">
                  <SelectField
                    id="book-model-select"
                    label="Voice model"
                    value={active.modelId ?? DEFAULT_MODEL_VALUE}
                    options={[
                      { value: DEFAULT_MODEL_VALUE, label: "Default" },
                      ...installedModels.map((m) => ({ value: m.id, label: m.name })),
                    ]}
                    onChange={(v) => {
                      if (v !== DEFAULT_MODEL_VALUE) void useBooks.getState().update(active.id, { modelId: v });
                    }}
                  />
                </div>
              )}

              <div className="flex flex-col gap-2">
                <h4 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">{AUDIOBOOK_WORDS.chapters}</h4>
                <div className="flex max-h-64 flex-col gap-1 overflow-y-auto pr-1">
                  {active.chapters.map((ch) => (
                    <div key={ch.id} className="flex items-center gap-2 rounded-lg border border-border/60 px-2.5 py-1.5 text-sm">
                      <div className="min-w-0 flex-1">
                        <CheckboxField
                          label={<span className="block truncate">{ch.title}</span>}
                          checked={!ch.skipped}
                          disabled={active.state === "working"}
                          onChange={(checked) =>
                            void useBooks.getState().update(active.id, {
                              chapters: [{ id: ch.id, skipped: !checked }],
                            })
                          }
                        />
                      </div>
                      <span className="shrink-0 text-xs text-fg-muted tabular-nums">
                        {ch.state === "done"
                          ? `${Math.round(ch.seconds)}s`
                          : ch.state === "working"
                            ? `${ch.partsDone}/${ch.partsTotal}`
                            : `${ch.chars.toLocaleString()} chars`}
                      </span>
                    </div>
                  ))}
                </div>
              </div>

              <div className="flex flex-col gap-2 border-t border-border pt-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h4 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">{AUDIOBOOK_WORDS.pronunciations}</h4>
                  {otherBooksWithRules.length > 0 && (
                    <SelectField
                      label={AUDIOBOOK_WORDS.copyRulesFrom}
                      hideLabel
                      value={null}
                      placeholder={AUDIOBOOK_WORDS.copyRulesFrom}
                      options={otherBooksWithRules.map((b) => ({ value: b.id, label: b.title }))}
                      onChange={(id) => {
                        if (id) void copyRulesFrom(active, id);
                      }}
                    />
                  )}
                </div>

                {active.pronunciations.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {active.pronunciations.map((rule) => (
                      <span
                        key={rule.from}
                        className="inline-flex items-center gap-1.5 rounded-full border border-border bg-bg-muted px-2.5 py-0.5 text-xs"
                      >
                        <span>
                          {rule.from} → {rule.to}
                        </span>
                        <button
                          type="button"
                          aria-label={`Remove ${rule.from}`}
                          onClick={() => void removePronunciation(active, rule.from)}
                          className="text-fg-muted hover:text-fg"
                        >
                          ×
                        </button>
                      </span>
                    ))}
                  </div>
                )}

                <form
                  className="flex flex-wrap items-center gap-2"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void addPronunciation(active);
                  }}
                >
                  <input
                    type="text"
                    value={newFrom}
                    onChange={(e) => setNewFrom(e.target.value)}
                    placeholder={AUDIOBOOK_WORDS.pronunciationFrom}
                    className={`${BOX} w-36 py-1 text-xs`}
                  />
                  <input
                    type="text"
                    value={newTo}
                    onChange={(e) => setNewTo(e.target.value)}
                    placeholder={AUDIOBOOK_WORDS.pronunciationTo}
                    className={`${BOX} w-44 py-1 text-xs`}
                  />
                  <button type="submit" className={`${SECONDARY_BUTTON} inline-flex items-center gap-1 text-xs`}>
                    <Plus size={13} aria-hidden />
                    {AUDIOBOOK_WORDS.addRule}
                  </button>
                </form>
              </div>
            </section>
          )}
        </div>
      )}
    </div>
  );
}
