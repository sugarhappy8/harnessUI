import { useEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  BookOpen,
  Check,
  Download,
  Loader2,
  MessageSquare,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import * as ipc from "../../../lib/ipc";
import type { ErrorInfo } from "../../../lib/types";
import { STUDIO_REMIX } from "../../../lib/words";
import { toErrorInfo, useApp } from "../../../store/app";
import { editDraft } from "../../../store/drafts";
import { bibleChanged, buildRemixPlanPrompt, clipText, useActiveRemixProject, useRemix } from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import { ErrorBanner } from "../../ErrorBanner";
import { CheckboxField } from "../../ui/CheckboxField";
import { SelectField } from "../../ui/SelectField";
import { Reveal } from "../../light/Reveal";
import { FOCUS_RING } from "../../ui/styles";
import { Tip } from "../../ui/Tip";
import * as api from "../api";
import { ConfirmDialog } from "../ConfirmDialog";
import { ConfirmRun } from "../ConfirmRun";
import { BOX, CARD_BUTTON, SECONDARY_BUTTON } from "../styles";
import type { Output, RemixAspectRatio, Run } from "../types";
import { BibleQuestion } from "./BibleQuestion";
import { GalleryPickerDialog } from "./GalleryPickerDialog";
import { IngredientsBin } from "./IngredientsBin";
import { RemixComposer } from "./RemixComposer";
import { RenameBox } from "./RenameBox";
import { ScenePlayer } from "./ScenePlayer";
import { SceneTimeline } from "./SceneTimeline";

const RATIOS: readonly RemixAspectRatio[] = ["16:9", "9:16", "1:1", "4:3", "21:9"];

/** [1.1.0 V8] Something asked for while the visual bible has changes that are not saved. */
interface Leaving {
  projectId: string;
  projectName: string;
  /** Does it; true when the changes are left behind by it, and so let go. */
  go(): boolean | Promise<boolean>;
  /** Where the focus goes back once the question is answered. */
  back: HTMLElement | null;
}

/** Studio Remix (0.8.0): Google Flow-style multi-shot filmmaking & remix workbench. */
export function RemixView() {
  const projects = useRemix((s) => s.projects);
  const ensureActiveProject = useRemix((s) => s.ensureActiveProject);
  const selectProject = useRemix((s) => s.selectProject);
  const createProject = useRemix((s) => s.createProject);
  const updateProject = useRemix((s) => s.updateProject);
  const deleteProject = useRemix((s) => s.deleteProject);
  const addClip = useRemix((s) => s.addClip);
  const includeBible = useRemix((s) => s.includeBible);
  const setIncludeBible = useRemix((s) => s.setIncludeBible);
  const trackedRuns = useRemix((s) => s.trackedRuns);
  const syncCompletedRuns = useRemix((s) => s.syncCompletedRuns);
  const dismissRunError = useRemix((s) => s.dismissRunError);
  const confirming = useRemix((s) => s.confirming);
  const answerConfirm = useRemix((s) => s.answerConfirm);
  const active = useActiveRemixProject();
  const live = useStudio((s) => s.live);
  const saveBible = useRemix((s) => s.saveBible);
  const setBibleDraft = useRemix((s) => s.setBibleDraft);
  const dropBibleDraft = useRemix((s) => s.dropBibleDraft);
  // [1.1.0 V8] What is written in the visual bible and not saved is the store's: leaving Remix
  // loses none of it.
  const bibleDraft = useRemix((s) => (active ? s.bibleDrafts[active.project.id] : undefined));
  const unsaved = bibleChanged(active?.project, bibleDraft);

  const [error, setError] = useState<ErrorInfo | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  // Open where there is something written that is not saved yet.
  const [bibleOpen, setBibleOpen] = useState(unsaved);
  const [leaving, setLeaving] = useState<Leaving | null>(null);
  const [asking, setAsking] = useState(false);
  const [savingBible, setSavingBible] = useState(false);
  const [renaming, setRenaming] = useState(false);
  // The rename button takes the focus back when Enter or Esc closed the box.
  const backToRename = useRef(false);
  const picker = useRef<HTMLDivElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  // A project being made: a second press of Create meanwhile makes no other.
  const savingProject = useRef(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  // The delete button that asked: the focus goes back to it.
  const [deleteButton, setDeleteButton] = useState<HTMLElement | null>(null);
  const [galleryClipOpen, setGalleryClipOpen] = useState(false);
  const [exporting, setExporting] = useState(false);

  const fail = (e: unknown) => setError(toErrorInfo(e));

  // Load persisted Remix projects on first open; auto-seed a default project if none exists.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    let gone = false;
    ensureActiveProject().catch((e) => {
      if (!gone) fail(e);
    });
    return () => {
      gone = true;
    };
  }, [ensureActiveProject]);

  // Auto-attach completed Remix runs to timeline or Ingredients Bin.
  useEffect(() => {
    void syncCompletedRuns(live);
  }, [live, trackedRuns, syncCompletedRuns]);

  // Auto-clear transient success notices after 5 seconds.
  useEffect(() => {
    if (!notice) return;
    const t = window.setTimeout(() => setNotice(null), 5000);
    return () => window.clearTimeout(t);
  }, [notice]);

  const inFlightRuns = Object.entries(trackedRuns)
    .filter(([, info]) => !info.added && !info.failed)
    .map(([runId]) => live[runId])
    .filter(
      (r): r is Run =>
        r !== undefined &&
        r.status !== "done" &&
        r.status !== "failed" &&
        r.status !== "cancelled" &&
        r.status !== "blocked" &&
        r.status !== "interrupted",
    );

  // Those that will be shots of this project, each at its place at the end of the strip.
  const makingShots = inFlightRuns.flatMap((run) => {
    const info = trackedRuns[run.id];
    return info?.addAs === "clip" && info.projectId === active?.project.id
      ? [{ id: run.id, label: info.label, share: run.progress }]
      : [];
  });

  // Shots that were not made, or not added, each said until it is dismissed.
  const shotError = Object.entries(trackedRuns).find(([, info]) => info.error);

  async function handleCreateProject(): Promise<boolean> {
    const trimmed = newName.trim();
    if (!trimmed || savingProject.current) return false;
    savingProject.current = true;
    try {
      await createProject(trimmed, "", active?.project.aspectRatio ?? "16:9");
      setNewName("");
      setCreating(false);
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      savingProject.current = false;
    }
  }

  async function handleSaveBible(projectId: string): Promise<boolean> {
    try {
      await saveBible(projectId);
      setNotice("Visual bible saved.");
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  }

  // [1.1.0 V8] Another project, a new one or a closed panel would leave the changes behind:
  // asked first. With none, it goes on at once. A delete is not asked about here: its own
  // question says that they go with it, and a question before it would let the second press of a
  // double-click on an answer delete the project.
  function guardBible(go: Leaving["go"], back: HTMLElement | null = null) {
    if (!active || !unsaved) {
      void go();
      return;
    }
    setLeaving({ projectId: active.project.id, projectName: active.project.name, go, back });
    setAsking(true);
  }

  async function discardAndGo() {
    // A second press on a dialog that is closing does nothing.
    if (!leaving || !asking) return;
    setAsking(false);
    if (await leaving.go()) dropBibleDraft(leaving.projectId);
  }

  async function saveAndGo() {
    if (!leaving || !asking || savingBible) return;
    setSavingBible(true);
    const saved = await handleSaveBible(leaving.projectId);
    setSavingBible(false);
    setAsking(false);
    // A save that failed stays where it is, with what was written.
    if (saved) await leaving.go();
  }

  function handlePlanInChat() {
    if (!active) return;
    const planText = buildRemixPlanPrompt(active);
    const chatId = useApp.getState().activeChatId;
    // Under what is already written there, never in its place.
    editDraft(chatId, (d) => ({ ...d, text: d.text.trim() === "" ? planText : `${d.text}\n\n${planText}` }));
    useStudio.getState().showChat();
  }

  async function handleExportScene() {
    if (!active || active.clips.length === 0) return;
    setExporting(true);
    try {
      const folder = await openDialog({ directory: true, multiple: false, title: STUDIO_REMIX.exportScene });
      if (typeof folder !== "string") return;
      const result = await api.studioRemixExportScene(active.project.id, folder);
      setNotice(STUDIO_REMIX.exportedTo(result.clipCount, result.dir));
    } catch (e) {
      fail(e);
    } finally {
      setExporting(false);
    }
  }

  async function handleAddGalleryClip(run: Run, output: Output) {
    try {
      const full = await ensureActiveProject();
      await addClip({
        projectId: full.project.id,
        runId: run.id,
        outputId: output.id,
        label: clipText(run.prompt.trim(), 48) || `Shot ${full.clips.length + 1}`,
        notes: run.prompt.trim(),
      });
    } catch (e) {
      fail(e);
    }
  }

  return (
    <div data-remix-view className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* Top Remix Project Bar */}
      <div className="flex flex-wrap items-center gap-2 border-b border-(--seam-dark) px-4 py-2">
        {projects.length > 0 && active && (
          <>
            {/* [1.1.0 V8] The Enter that chooses in the list (its keys bubble to here) is claimed:
                unclaimed, the browser gives it to the question's Stay, which takes the focus.
                One width and one line for any name, so the buttons beside it stay where they are
                when the box opens or closes. */}
            <div
              ref={picker}
              className="w-60 [&_button>span:first-child]:min-w-0 [&_button>span:first-child]:truncate"
              onKeyDown={(e) => {
                if (e.key === "Enter") e.preventDefault();
              }}
            >
              {renaming ? (
                <RenameBox
                  key={active.project.id}
                  name={active.project.name}
                  label={STUDIO_REMIX.projectName}
                  maxLength={120}
                  className={`${BOX} w-full`}
                  onClose={(byKey) => {
                    backToRename.current = byKey;
                    setRenaming(false);
                  }}
                  onSave={(name) => void updateProject(active.project.id, { name }).catch(fail)}
                />
              ) : (
                <SelectField
                  label="Remix project"
                  hideLabel
                  value={active.project.id}
                  options={projects.map((p) => ({
                    value: p.project.id,
                    label: p.project.name,
                    hint: STUDIO_REMIX.timeline.clipCount(p.clips.length),
                  }))}
                  onChange={(id) =>
                    guardBible(() => {
                      selectProject(id);
                      return true;
                    }, picker.current?.querySelector("button") ?? null)
                  }
                />
              )}
            </div>
            {/* Unseen, not gone, while the box is open: the bar does not move, and the second press
                of a double-click lands on it instead of taking the focus out of the box. */}
            <Tip content={renaming ? null : STUDIO_REMIX.renameProject}>
              <button
                ref={(el) => {
                  if (el && !renaming && backToRename.current) {
                    backToRename.current = false;
                    el.focus();
                  }
                }}
                type="button"
                aria-label={STUDIO_REMIX.renameProject}
                aria-hidden={renaming || undefined}
                tabIndex={renaming ? -1 : undefined}
                onMouseDown={(e) => {
                  if (renaming) e.preventDefault();
                }}
                onClick={() => setRenaming(true)}
                className={`${CARD_BUTTON} p-1.5 text-fg-muted hover:text-fg ${renaming ? "opacity-0" : ""}`}
              >
                <Pencil size={13} aria-hidden />
              </button>
            </Tip>
          </>
        )}

        {creating ? (
          <form
            className="flex items-center gap-1.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (newName.trim()) guardBible(handleCreateProject, nameInput.current);
            }}
          >
            <input
              ref={nameInput}
              type="text"
              autoFocus
              aria-label={STUDIO_REMIX.newProject}
              placeholder={STUDIO_REMIX.projectNamePlaceholder}
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              className={`${BOX} w-44`}
            />
            <button type="submit" className={`btn-primary rounded-lg px-2.5 py-1 text-xs font-medium ${FOCUS_RING}`}>
              Create
            </button>
            <button
              type="button"
              onClick={() => {
                setCreating(false);
                setNewName("");
              }}
              className={`${CARD_BUTTON} text-xs`}
            >
              Cancel
            </button>
          </form>
        ) : (
          <button
            type="button"
            onClick={() => setCreating(true)}
            className={`${CARD_BUTTON} inline-flex items-center gap-1 text-xs`}
          >
            <Plus size={13} aria-hidden />
            {STUDIO_REMIX.newProject}
          </button>
        )}

        {active && (
          <>
            <div className="w-24">
              <SelectField
                label={STUDIO_REMIX.aspectRatio}
                hideLabel
                value={active.project.aspectRatio}
                options={RATIOS.map((r) => ({ value: r, label: r }))}
                onChange={(ratio) =>
                  void updateProject(active.project.id, { aspectRatio: ratio }).catch(fail)
                }
              />
            </div>

            <Tip content={STUDIO_REMIX.visualBibleHint}>
              <button
                type="button"
                aria-expanded={bibleOpen}
                onClick={(e) => {
                  if (!bibleOpen) return setBibleOpen(true);
                  guardBible(() => {
                    setBibleOpen(false);
                    return true;
                  }, e.currentTarget);
                }}
                className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs ${
                  bibleOpen || active.project.visualBible.trim() ? "border-accent/50 text-accent" : ""
                }`}
              >
                <BookOpen size={13} aria-hidden />
                {STUDIO_REMIX.visualBible}
              </button>
            </Tip>

            {inFlightRuns.length > 0 && (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-accent/10 px-2.5 py-1 text-xs font-medium text-accent">
                <Loader2 size={12} aria-hidden className="animate-spin" />
                {inFlightRuns.length === 1 ? "Generating 1 shot…" : `Generating ${inFlightRuns.length} shots…`}
              </span>
            )}

            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={handlePlanInChat}
                className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs`}
              >
                <MessageSquare size={13} aria-hidden className="text-accent" />
                {STUDIO_REMIX.planInChat}
              </button>
              <button
                type="button"
                disabled={exporting || active.clips.length === 0}
                onClick={() => void handleExportScene()}
                className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5 py-1 text-xs`}
              >
                <Download size={13} aria-hidden />
                {exporting ? STUDIO_REMIX.exporting : STUDIO_REMIX.exportScene}
              </button>
              {projects.length > 1 && (
                <Tip content={STUDIO_REMIX.deleteProject}>
                  <button
                    type="button"
                    aria-label={STUDIO_REMIX.deleteProject}
                    onClick={(e) => {
                      setDeleteButton(e.currentTarget);
                      setConfirmDelete(true);
                    }}
                    className={`${CARD_BUTTON} p-1.5 text-fg-muted hover:text-danger`}
                  >
                    <Trash2 size={13} aria-hidden />
                  </button>
                </Tip>
              )}
            </div>
          </>
        )}
      </div>

      {/* Collapsible Visual Bible panel */}
      <Reveal open={bibleOpen && active !== null}>
        <div
          data-remix-visual-bible
          className="flex flex-col gap-2 border-b border-border bg-bg-subtle px-4 py-3"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-xs font-semibold text-fg">{STUDIO_REMIX.visualBible}</h3>
              <p className="text-xs text-fg-muted">{STUDIO_REMIX.visualBibleHint}</p>
            </div>
            <div className="flex items-center gap-3">
              <CheckboxField
                label={STUDIO_REMIX.includeBible}
                checked={includeBible}
                onChange={setIncludeBible}
              />
              <button
                type="button"
                onClick={() => active && void handleSaveBible(active.project.id)}
                className={`btn-primary inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium ${FOCUS_RING}`}
              >
                <Check size={12} aria-hidden />
                Save
              </button>
            </div>
          </div>
          <textarea
            rows={2}
            aria-label={STUDIO_REMIX.visualBible}
            placeholder={STUDIO_REMIX.visualBiblePlaceholder}
            value={bibleDraft ?? active?.project.visualBible ?? ""}
            onChange={(e) => active && setBibleDraft(active.project.id, e.target.value)}
            onKeyDown={(e) => {
              // [1.1.0 V8] Claimed: nothing behind the box acts on this Esc.
              if (e.key !== "Escape") return;
              e.preventDefault();
              e.stopPropagation();
            }}
            className={`${BOX} w-full resize-none bg-surface`}
          />
        </div>
      </Reveal>

      {error && (
        <div className="px-4 pt-3">
          <ErrorBanner error={error} onDismiss={() => setError(null)} />
        </div>
      )}
      {shotError?.[1].error && (
        <div className="px-4 pt-3">
          <ErrorBanner error={shotError[1].error} onDismiss={() => dismissRunError(shotError[0])} />
        </div>
      )}
      {notice && (
        <div
          role="status"
          className="enter mx-4 mt-2.5 flex items-center justify-between rounded-xl border border-accent/30 bg-accent/10 px-3 py-2 text-xs font-medium text-accent"
        >
          <span>{notice}</span>
        </div>
      )}

      {/* Main Split Workbench: Ingredients Bin (Left) + ScenePlayer & Timeline + Composer (Right) */}
      <div className="flex min-h-0 flex-1 max-lg:flex-col">
        <IngredientsBin ingredients={active?.ingredients ?? []} onError={fail} onNotice={setNotice} />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-y-auto p-4">
          <ScenePlayer
            clips={active?.clips ?? []}
            onAddFromGallery={() => setGalleryClipOpen(true)}
            onNotice={setNotice}
            onError={fail}
          />
          {active && (
            <SceneTimeline
              projectId={active.project.id}
              clips={active.clips}
              making={makingShots}
              onAddFromGallery={() => setGalleryClipOpen(true)}
              onNotice={setNotice}
              onError={fail}
            />
          )}
          <RemixComposer
            visualBible={active?.project.visualBible ?? ""}
            ingredients={active?.ingredients ?? []}
            onError={fail}
            onNotice={setNotice}
          />
        </div>
      </div>

      <GalleryPickerDialog
        open={galleryClipOpen}
        onOpenChange={setGalleryClipOpen}
        allowedKinds={["video"]}
        onPick={(run, output) => void handleAddGalleryClip(run, output)}
      />

      <ConfirmRun
        open={confirming !== null}
        tab={confirming?.request.kind ?? "video"}
        press={confirming}
        onCancel={() => answerConfirm(null)}
        onConfirm={(dontAskVideos) => answerConfirm({ dontAskVideos })}
      />

      <BibleQuestion
        open={asking}
        project={leaving?.projectName ?? ""}
        saving={savingBible}
        back={leaving?.back ?? null}
        onStay={() => setAsking(false)}
        onDiscard={() => void discardAndGo()}
        onSave={() => void saveAndGo()}
      />

      {active && (
        <ConfirmDialog
          open={confirmDelete}
          onOpenChange={setConfirmDelete}
          title={`${STUDIO_REMIX.deleteProject} "${active.project.name}"?`}
          body={STUDIO_REMIX.deleteProjectBody}
          note={unsaved ? STUDIO_REMIX.deleteProjectUnsaved : undefined}
          back={deleteButton}
          cancelLabel="Cancel"
          actionLabel={STUDIO_REMIX.deleteProject}
          destructive
          onConfirm={() => void deleteProject(active.project.id).catch(fail)}
        />
      )}
    </div>
  );
}
