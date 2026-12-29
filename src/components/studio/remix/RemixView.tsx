import { useEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  BookOpen,
  Check,
  Download,
  Loader2,
  MessageSquare,
  Plus,
  Trash2,
} from "lucide-react";
import * as ipc from "../../../lib/ipc";
import type { ErrorInfo } from "../../../lib/types";
import { STUDIO_REMIX } from "../../../lib/words";
import { toErrorInfo, useApp } from "../../../store/app";
import { editDraft } from "../../../store/drafts";
import { buildRemixPlanPrompt, clipText, useActiveRemixProject, useRemix } from "../../../store/remix";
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
import { GalleryPickerDialog } from "./GalleryPickerDialog";
import { IngredientsBin } from "./IngredientsBin";
import { RemixComposer } from "./RemixComposer";
import { ScenePlayer } from "./ScenePlayer";
import { SceneTimeline } from "./SceneTimeline";

const RATIOS: readonly RemixAspectRatio[] = ["16:9", "9:16", "1:1", "4:3", "21:9"];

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

  const [error, setError] = useState<ErrorInfo | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [bibleOpen, setBibleOpen] = useState(false);
  const activeBibleKey = `${active?.project.id ?? ""}|${active?.project.visualBible ?? ""}`;
  const [seenBibleKey, setSeenBibleKey] = useState(activeBibleKey);
  const [bibleDraft, setBibleDraft] = useState(active?.project.visualBible ?? "");
  if (seenBibleKey !== activeBibleKey) {
    setSeenBibleKey(activeBibleKey);
    setBibleDraft(active?.project.visualBible ?? "");
  }
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  // A project being made: a second press of Create meanwhile makes no other.
  const savingProject = useRef(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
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

  async function handleCreateProject() {
    const trimmed = newName.trim();
    if (!trimmed || savingProject.current) return;
    savingProject.current = true;
    try {
      await createProject(trimmed, "", active?.project.aspectRatio ?? "16:9");
      setNewName("");
      setCreating(false);
    } catch (e) {
      fail(e);
    } finally {
      savingProject.current = false;
    }
  }

  async function handleSaveBible() {
    if (!active) return;
    try {
      await updateProject(active.project.id, { visualBible: bibleDraft });
      setNotice("Visual bible saved.");
    } catch (e) {
      fail(e);
    }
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
          <div className="min-w-44 max-w-60">
            <SelectField
              label="Remix project"
              hideLabel
              value={active.project.id}
              options={projects.map((p) => ({
                value: p.project.id,
                label: p.project.name,
                hint: STUDIO_REMIX.timeline.clipCount(p.clips.length),
              }))}
              onChange={(id) => selectProject(id)}
            />
          </div>
        )}

        {creating ? (
          <form
            className="flex items-center gap-1.5"
            onSubmit={(e) => {
              e.preventDefault();
              void handleCreateProject();
            }}
          >
            <input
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
                onClick={() => setBibleOpen((o) => !o)}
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
                    onClick={() => setConfirmDelete(true)}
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
                onClick={() => void handleSaveBible()}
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
            value={bibleDraft}
            onChange={(e) => setBibleDraft(e.target.value)}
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
        <IngredientsBin ingredients={active?.ingredients ?? []} onError={fail} />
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

      {active && (
        <ConfirmDialog
          open={confirmDelete}
          onOpenChange={setConfirmDelete}
          title={`${STUDIO_REMIX.deleteProject} "${active.project.name}"?`}
          body={STUDIO_REMIX.deleteProjectBody}
          cancelLabel="Cancel"
          actionLabel={STUDIO_REMIX.deleteProject}
          destructive
          onConfirm={() => void deleteProject(active.project.id).catch(fail)}
        />
      )}
    </div>
  );
}
