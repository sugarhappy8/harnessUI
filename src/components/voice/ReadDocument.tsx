import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { BookOpen, FolderOutput, Pause, Play, Plus, Trash2, X } from "lucide-react";
import { confirmBox } from "../../lib/confirm";
import { MOTION, move } from "../../lib/motion";
import { AUDIOBOOK_WORDS, VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useBooks } from "../../store/books";
import { useVoice, voiceProblem, voicesUnsure, voiceToUse } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { BOX, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { DropVeil, useFilesOver } from "../light/DropVeil";
import { ListMotion } from "../light/ListMotion";
import { DoneMark, SoundBars } from "../light/Marks";
import { MovingLight } from "../light/MovingLight";
import { Progress } from "../light/Progress";
import { EmptyPanel } from "../light/Scene";
import { CheckboxField } from "../ui/CheckboxField";
import { SelectField } from "../ui/SelectField";
import { FOCUS_RING } from "../ui/styles";
import type { VoiceBook, VoiceBookPronunciation, VoiceChoice, VoiceModel } from "./types";
import { useDroppedFiles } from "./useDroppedFiles";

const DEFAULT_MODEL_VALUE = "__default__";
const MODELS_OWN_VOICE = "__default__";
const DOCUMENT_KINDS = ["epub", "pdf", "txt", "md", "markdown"];

/** Has `book` read with `picked`, or for *Default* with Settings' own model and voice (the first
 *  installed model while Settings names none). A model that has no voice of its own gets one of
 *  the person's: the one chosen in Voice, else their first. */
async function chooseModel(book: VoiceBook, picked: VoiceModel | null) {
  const { models, voices, prefs, voice: chosen, prepareModel } = useVoice.getState();
  const installed = models?.installed ?? [];
  let model = picked ?? installed.find((m) => m.id === prefs?.defaultModelId) ?? installed[0];
  if (model === undefined) return;
  const wanted: VoiceChoice = picked === null && prefs ? prefs.defaultVoice : { kind: "default" };
  try {
    // A model that clones and was never loaded may have no voice of its own: that is found first.
    if (voicesUnsure(wanted, voices, model)) model = await prepareModel(model.id);
  } catch (e) {
    useBooks.setState({ error: toErrorInfo(e) });
    return;
  }
  let voice = voiceToUse(wanted, voices, model);
  if (voiceProblem(voice, voices, model) === "notCloning") voice = { kind: "default" };
  else if (voiceProblem(voice, voices, model) === "pickVoice") {
    if (voiceProblem(chosen, voices, model) === null) voice = chosen;
    else if (voices[0]) voice = { kind: "own", voiceId: voices[0].id };
  }
  await useBooks.getState().update(book.id, { modelId: model.id, voice });
}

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
  const ownVoices = useVoice((s) => s.voices);
  const gettingVoices = useVoice((s) => s.gettingVoices.length > 0);

  const [newFrom, setNewFrom] = useState("");
  const [newTo, setNewTo] = useState("");

  useEffect(() => {
    if (!loaded) void useBooks.getState().load();
  }, [loaded]);

  useDroppedFiles((paths) => {
    if (useBooks.getState().busy) return;
    const path = paths.find((p) => DOCUMENT_KINDS.includes(p.split(".").pop()!.toLowerCase())) ?? paths[0]!;
    void useBooks.getState().open(path);
  });

  const active: VoiceBook | null = books.find((b) => b.id === selectedId) ?? books[0] ?? null;
  // None until one is chosen, or when the one chosen is not installed any more.
  const activeModel = installedModels.find((m) => m.id === active?.modelId) ?? null;
  // The book says its voice by name only; the person's voices have a name each.
  const activeVoice = ownVoices.find((v) => v.name === active?.voiceLabel)?.id ?? null;
  // Finished, but a chapter ticked since is still to be read.
  const moreToRead = active?.state === "done" && active.chapters.some((c) => !c.skipped && c.state !== "done");

  async function openDocument() {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Documents", extensions: DOCUMENT_KINDS }],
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

  const view = useRef<HTMLDivElement>(null);
  const filesOver = useFilesOver(view, busy);
  const shelf = useRef<HTMLElement>(null);
  const rules = useRef<HTMLDivElement>(null);
  // Another document's page comes up in the place of the one before.
  const page = useRef<HTMLElement>(null);
  const activeId = active?.id ?? null;
  const pageWas = useRef(activeId);
  useLayoutEffect(() => {
    if (pageWas.current === activeId) return;
    if (pageWas.current !== null) move(page.current, [{ opacity: 0 }, {}], { ms: MOTION.base, name: "page" });
    pageWas.current = activeId;
  }, [activeId]);
  const readingNow = active?.state === "working" ? active.chapters.find((c) => c.state === "working")?.id : undefined;

  return (
    <div ref={view} data-read-document-view className="@container relative mx-auto flex w-full max-w-5xl flex-col gap-4 px-6 pt-5 pb-8 max-sm:px-4">
      <DropVeil over={filesOver} label={AUDIOBOOK_WORDS.openDocument} className="rounded-2xl" />
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-72 flex-1">
          <h2 className="text-view-title">{AUDIOBOOK_WORDS.title}</h2>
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

      {error && (
        <ErrorBanner
          error={error}
          onDismiss={() => useBooks.getState().dismissError()}
          // The documents could not be read: the list under it says nothing until they are.
          action={loaded ? undefined : { label: VOICE.tryAgain, onClick: () => void useBooks.getState().load() }}
        />
      )}
      {notice && (
        <p role="status" className="text-sm text-success">
          {AUDIOBOOK_WORDS.exported(Number(notice))}
        </p>
      )}

      {books.length === 0 ? (
        <EmptyPanel scene="library" className="niche rounded-2xl py-12!">
          <p>{AUDIOBOOK_WORDS.dropHint}</p>
        </EmptyPanel>
      ) : (
        <div className="grid grid-cols-1 gap-4 @2xl:grid-cols-[15rem_minmax(0,1fr)]">
          <aside ref={shelf} className="slab relative isolate flex min-w-0 flex-col gap-1 rounded-2xl p-2 @2xl:self-start">
            <MovingLight within={shelf} watch={`${active?.id}|${books.length}`} className="lit-row" />
            <ListMotion list={shelf} items={books.map((b) => b.id)} />
            {books.map((book) => {
              const selected = active?.id === book.id;
              return (
                <button
                  key={book.id}
                  type="button"
                  data-item={book.id}
                  data-state={selected ? "active" : undefined}
                  onClick={() => useBooks.getState().select(book.id)}
                  className={`flex flex-col items-start gap-0.5 rounded-lg px-3 py-2 text-left text-sm ${FOCUS_RING} ${
                    selected ? "font-medium" : "hover:bg-bg-muted"
                  }`}
                >
                  <span className="w-full truncate">{book.title}</span>
                  <span className="text-xs text-fg-muted tabular-nums">
                    {book.state} · {book.partsDone}/{book.partsTotal}
                  </span>
                  {book.state !== "done" && book.partsDone > 0 && (
                    <Progress value={book.partsDone / book.partsTotal} state={book.state === "working" ? "going" : book.state === "failed" ? "failed" : "paused"} className="mt-1" />
                  )}
                </button>
              );
            })}
          </aside>

          {active && (
            <section ref={page} className="slab flex min-w-0 flex-col gap-4 rounded-2xl p-4">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="min-w-0">
                  <h3 className="text-title break-words">{active.title}</h3>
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
                  ) : active.state === "paused" || active.state === "stopped" || active.state === "failed" || moreToRead ? (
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
                <div role="status" className="flex flex-col gap-1.5 text-xs text-fg-muted">
                  <span className="tabular-nums">
                    {active.partsDone} / {active.partsTotal} parts spoken
                  </span>
                  <Progress size="base" value={active.partsTotal > 0 ? active.partsDone / active.partsTotal : null} />
                </div>
              )}

              {active.error && <ErrorBanner error={active.error} />}

              {installedModels.length > 0 && active.state !== "working" && (
                <div className="flex max-w-xs flex-col gap-1 text-xs">
                  <SelectField
                    id="book-model-select"
                    label="Voice model"
                    value={activeModel?.id ?? null}
                    placeholder={AUDIOBOOK_WORDS.pickModel}
                    disabled={gettingVoices}
                    options={[
                      { value: DEFAULT_MODEL_VALUE, label: "Default" },
                      ...installedModels.map((m) => ({ value: m.id, label: m.name })),
                    ]}
                    onChange={(v) => void chooseModel(active, installedModels.find((m) => m.id === v) ?? null)}
                  />
                  {gettingVoices && (
                    <p role="status" className="text-fg-muted">
                      {VOICE.picker.getting}
                    </p>
                  )}
                  {activeModel?.clones && ownVoices.length > 0 && (
                    <SelectField
                      label={AUDIOBOOK_WORDS.voice}
                      value={activeVoice ?? (activeModel.voices?.length ? MODELS_OWN_VOICE : null)}
                      placeholder={VOICE.picker.pick}
                      options={[
                        ...(activeModel.voices?.length ? [{ value: MODELS_OWN_VOICE, label: VOICE.picker.defaultVoice }] : []),
                        ...ownVoices.map((v) => ({ value: v.id, label: v.name })),
                      ]}
                      onChange={(v) =>
                        void useBooks.getState().update(active.id, {
                          voice: v === MODELS_OWN_VOICE ? { kind: "default" } : { kind: "own", voiceId: v },
                        })
                      }
                    />
                  )}
                </div>
              )}

              <div className="flex flex-col gap-2">
                <h4 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">{AUDIOBOOK_WORDS.chapters}</h4>
                <div className="flex max-h-64 flex-col gap-1 overflow-y-auto pr-1">
                  {active.chapters.map((ch) => (
                    <div
                      key={ch.id}
                      className={`relative flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm ${ch.id === readingNow ? "row-lit" : ""}`}
                    >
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
                      {/* The one chapter that is read now, and those that are there. */}
                      {ch.id === readingNow ? <SoundBars className="h-3!" /> : ch.state === "done" ? <DoneMark size={14} /> : null}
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
                  <div ref={rules} className="relative flex flex-wrap gap-1.5">
                    <ListMotion list={rules} items={active.pronunciations.map((r) => r.from)} />
                    {active.pronunciations.map((rule) => (
                      <span
                        key={rule.from}
                        data-item={rule.from}
                        className="tint inline-flex items-center gap-1 rounded-full py-0.5 pr-1 pl-2.5 text-xs"
                      >
                        <span>
                          {rule.from} → {rule.to}
                        </span>
                        <button
                          type="button"
                          aria-label={`Remove ${rule.from}`}
                          onClick={() => void removePronunciation(active, rule.from)}
                          className={`rounded-full p-0.5 text-fg-muted hover:text-fg ${FOCUS_RING}`}
                        >
                          <X size={12} aria-hidden />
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
