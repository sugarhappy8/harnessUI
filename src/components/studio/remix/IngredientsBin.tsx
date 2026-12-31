import { useRef, useState } from "react";
import clsx from "clsx";
import {
  AudioLines,
  Check,
  ChevronDown,
  Film,
  FolderOpen,
  MapPin,
  Package,
  Palette,
  Pencil,
  Trash2,
  Upload,
  User,
} from "lucide-react";
import { STUDIO_REMIX } from "../../../lib/words";
import { toErrorInfo } from "../../../store/app";
import { clipText, mentionLeftBehind, useRemix } from "../../../store/remix";
import { readImage } from "../../Composer";
import { ListMotion } from "../../light/ListMotion";
import { MovingLight } from "../../light/MovingLight";
import { Scene } from "../../light/Scene";
import { MenuButton, MenuRadio } from "../../ui/MenuButton";
import { FOCUS_RING } from "../../ui/styles";
import { Tip } from "../../ui/Tip";
import * as api from "../api";
import { AUDIO_TYPES, PICTURE_TYPES, RefThumb, VIDEO_TYPES } from "../RefTray";
import type {
  Output,
  RemixIngredient,
  RemixIngredientKind,
  RemixIngredientRole,
  Run,
} from "../types";
import { GalleryPickerDialog } from "./GalleryPickerDialog";
import { RenameBox } from "./RenameBox";

const ROLE_ICON: Record<RemixIngredientRole, typeof User> = {
  character: User,
  location: MapPin,
  prop: Package,
  style: Palette,
  motion: Film,
  audio: AudioLines,
};

const ALL_ROLES: readonly RemixIngredientRole[] = ["character", "location", "prop", "style", "motion", "audio"];
// [1.1.0 V8] The roles that make sense for each kind of file (a sound is no location).
const ROLES_FOR: Record<RemixIngredientKind, readonly RemixIngredientRole[]> = {
  image: ["character", "location", "prop", "style"],
  video: ["character", "location", "prop", "style", "motion"],
  audio: ["audio"],
};
const ACCEPT_ALL = `${PICTURE_TYPES},${VIDEO_TYPES},${AUDIO_TYPES}`;
const MAX_MEDIA_BYTES = 100 * 1024 * 1024;

function defaultRoleFor(kind: RemixIngredientKind): RemixIngredientRole {
  if (kind === "video") return "motion";
  if (kind === "audio") return "audio";
  return "character";
}

function stemOf(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  const stem = dot > 0 ? fileName.slice(0, dot) : fileName;
  return clipText(stem.trim(), 48) || "Asset";
}

/** A chip of the role filter; the light behind the chosen one is `MovingLight`'s. */
const roleChip = (active: boolean) =>
  clsx(
    "rounded-lg px-2 py-0.5 text-xs font-medium",
    active ? "text-accent" : "text-fg-muted hover:bg-bg-muted hover:text-fg",
    FOCUS_RING,
  );

/** [1.1.0 V8] An ingredient's role over the foot of its picture: a menu of the roles that suit
 *  its kind, or only the words where there is no other to choose. */
function RoleChip(props: { item: RemixIngredient; onChoose(role: RemixIngredientRole): void }) {
  const { item } = props;
  const words = STUDIO_REMIX.ingredients.roles;
  const roles = ROLES_FOR[item.kind];
  const Icon = ROLE_ICON[item.role];
  const face = (
    <>
      <Icon size={10} aria-hidden className="shrink-0 text-accent" />
      <span className="truncate">{words[item.role]}</span>
    </>
  );
  const chip =
    "absolute bottom-1 left-1 inline-flex max-w-[calc(100%-0.5rem)] items-center gap-1 rounded-full bg-surface/95 px-1.5 py-0.5 text-xs font-medium text-fg";
  if (roles.length === 1 && roles[0] === item.role) return <span className={chip}>{face}</span>;
  return (
    <MenuButton
      label={STUDIO_REMIX.roleOf(item.name, words[item.role])}
      className={`${chip} pr-1 pointer-events-auto hover:bg-surface ${FOCUS_RING}`}
      trigger={
        <>
          {face}
          {/* Close to the word: the longest one must fit the narrowest card with it. */}
          <ChevronDown size={10} aria-hidden className="-ml-0.5 shrink-0 text-fg-muted" />
        </>
      }
    >
      <MenuRadio
        value={item.role}
        options={roles.map((r) => ({ value: r, label: words[r] }))}
        onChange={(r) => {
          if (r !== item.role) props.onChoose(r);
        }}
      />
    </MenuButton>
  );
}

/** Left-hand Ingredients Bin for a Remix project: upload, pull from gallery, filter by role,
 *  and click any ingredient to toggle it active in the current shot & mention `@Name`. */
export function IngredientsBin(props: {
  ingredients: RemixIngredient[];
  onError(e: unknown): void;
  onNotice(message: string): void;
}) {
  const activeIds = useRemix((s) => s.activeIngredientIds);
  const toggleActive = useRemix((s) => s.toggleIngredientActive);
  const appendPromptToken = useRemix((s) => s.appendPromptToken);
  const addIngredient = useRemix((s) => s.addIngredient);
  const deleteIngredient = useRemix((s) => s.deleteIngredient);
  const updateIngredient = useRemix((s) => s.updateIngredient);
  const clearActive = useRemix((s) => s.clearActiveIngredients);
  const setMotionVideo = useRemix((s) => s.setMotionVideo);
  const setDrivingAudio = useRemix((s) => s.setDrivingAudio);
  const mode = useRemix((s) => s.mode);
  const [roleFilter, setRoleFilter] = useState<RemixIngredientRole | "all">("all");
  const [galleryOpen, setGalleryOpen] = useState(false);
  const [uploading, setUploading] = useState(false);
  // [1.1.0 V8] The ingredient being renamed, and the one whose button takes the focus back.
  const [renaming, setRenaming] = useState<string | null>(null);
  const backTo = useRef<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const chips = useRef<HTMLDivElement>(null);
  const cards = useRef<HTMLDivElement>(null);

  const visible =
    roleFilter === "all" ? props.ingredients : props.ingredients.filter((i) => i.role === roleFilter);

  async function handleFiles(files: File[]) {
    if (files.length === 0) return;
    setUploading(true);
    const failed: { name: string; error: unknown }[] = [];
    for (const file of files) {
      try {
        const lower = file.name.toLowerCase();
        const isVideo = file.type.startsWith("video/") || /\.(mp4|webm|mov)$/i.test(lower);
        const isAudio = file.type.startsWith("audio/") || /\.(wav|mp3|ogg|flac|m4a)$/i.test(lower);
        let kind: RemixIngredientKind = "image";
        let refSha256: string;
        let mime: string;

        if (isVideo || isAudio) {
          if (file.size === 0 || file.size > MAX_MEDIA_BYTES) {
            throw new Error("Media clips must be between 1 byte and 100 MB.");
          }
          kind = isVideo ? "video" : "audio";
          const stored = await api.studioAddMediaRef(await file.arrayBuffer(), kind);
          refSha256 = stored.sha256;
          mime = stored.mime;
        } else {
          const img = await readImage(file);
          const stored = await api.studioAddRef(img);
          refSha256 = stored.sha256;
          mime = stored.mime;
        }
        await addIngredient({
          kind,
          role: defaultRoleFor(kind),
          name: stemOf(file.name),
          refSha256,
          mime,
        });
      } catch (error) {
        // The files after it are still added.
        failed.push({ name: file.name, error });
      }
    }
    setUploading(false);
    if (failed.length === 0) return;
    const words = STUDIO_REMIX.ingredients;
    const info = failed.map(({ name, error }) => ({
      name,
      why: error instanceof Error && !("code" in error) ? { message: error.message, nextStep: "", details: "" } : toErrorInfo(error),
    }));
    props.onError({
      code: "remix_upload",
      message: words.notAdded(info.map(({ name, why }) => `${name}: ${why.message}`)),
      nextStep: failed.length < files.length ? words.notAddedNext : (info[0]?.why.nextStep ?? ""),
      details: info.map(({ why }) => why.details).filter(Boolean).join("\n"),
    });
  }

  async function handleGalleryPick(run: Run, output: Output) {
    try {
      const isVideo = output.mime.startsWith("video/");
      const ref = isVideo
        ? await api.studioMediaRefFromOutput(output.id)
        : await api.studioRefFromOutput(output.id);
      const kind: RemixIngredientKind = isVideo ? "video" : "image";
      await addIngredient({
        kind,
        role: defaultRoleFor(kind),
        name: clipText(run.prompt.trim(), 36) || (isVideo ? "Motion clip" : "Studio asset"),
        refSha256: ref.sha256,
        mime: ref.mime,
        outputId: output.id,
      });
    } catch (e) {
      props.onError(e);
    }
  }

  // [1.1.0 V8] A renamed ingredient: what the prompt says of its old name is not rewritten, only
  // said, when it no longer names anything.
  async function rename(item: RemixIngredient, name: string) {
    const before = item.name;
    try {
      await updateIngredient(item.id, { name });
    } catch (e) {
      props.onError(e);
      return;
    }
    const s = useRemix.getState();
    if (s.activeProjectId !== item.projectId) return;
    const now = s.projects.find((p) => p.project.id === item.projectId)?.ingredients ?? [];
    if (mentionLeftBehind(s.prompt, before, now.map((i) => i.name))) {
      props.onNotice(STUDIO_REMIX.mentionLeft(before, now.find((i) => i.id === item.id)?.name ?? name));
    }
  }

  async function changeRole(item: RemixIngredient, role: RemixIngredientRole) {
    try {
      await updateIngredient(item.id, { role });
    } catch (e) {
      props.onError(e);
      return;
    }
    if (roleFilter === "all" || role === roleFilter) return;
    // The filter takes the card away, and the focus with it: it goes to that filter. (Looked at
    // a moment later, once the menu has given the focus back and the card is gone.)
    window.setTimeout(() => {
      if (document.activeElement !== document.body) return;
      chips.current?.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
    }, 0);
  }

  function clear() {
    clearActive();
    // The button goes: the focus stays in the bin.
    (cards.current?.querySelector<HTMLElement>("button[aria-pressed]") ?? chips.current?.querySelector("button"))?.focus();
  }

  function handleActivate(item: RemixIngredient) {
    const wasActive = activeIds.includes(item.id);
    toggleActive(item.id);
    if (!wasActive) {
      appendPromptToken(`@${item.name}`);
      if (mode === "motion" && item.kind === "video") {
        setMotionVideo({ sha256: item.refSha256, mime: item.mime, sizeBytes: 0, role: "controlVideo" });
      } else if (mode === "sound" && item.kind === "audio") {
        setDrivingAudio({ sha256: item.refSha256, mime: item.mime, sizeBytes: 0, role: "drivingAudio" });
      }
    }
  }

  return (
    <aside
      aria-label={STUDIO_REMIX.ingredients.title}
      data-remix-ingredients
      className="flex min-h-0 w-64 shrink-0 flex-col side-wall overflow-hidden max-lg:max-h-[16.5rem] max-lg:w-full"
    >
      <div className="flex items-center justify-between gap-2 px-3 pt-3 pb-2">
        <div className="min-w-0">
          <h3 className="text-sm font-semibold text-fg">{STUDIO_REMIX.ingredients.title}</h3>
          <p className="flex items-center gap-1.5 text-xs text-fg-muted">
            <span>
              {activeIds.length > 0
                ? STUDIO_REMIX.ingredients.activeCount(activeIds.length)
                : STUDIO_REMIX.ingredients.subtitle}
            </span>
            {activeIds.length > 0 && (
              <Tip content={STUDIO_REMIX.clearActiveHint}>
                <button
                  type="button"
                  onClick={clear}
                  className={`rounded px-1 font-medium text-accent hover:underline ${FOCUS_RING}`}
                >
                  {STUDIO_REMIX.clearActive}
                </button>
              </Tip>
            )}
          </p>
        </div>
        <div className="flex items-center gap-1">
          <Tip content={STUDIO_REMIX.ingredients.upload}>
            <button
              type="button"
              disabled={uploading}
              aria-label={STUDIO_REMIX.ingredients.upload}
              onClick={() => fileInput.current?.click()}
              className={`raised rounded-lg p-1.5 text-fg-muted hover:text-fg disabled:opacity-50 ${FOCUS_RING}`}
            >
              <Upload size={14} aria-hidden />
            </button>
          </Tip>
          <Tip content={STUDIO_REMIX.ingredients.fromGallery}>
            <button
              type="button"
              aria-label={STUDIO_REMIX.ingredients.fromGallery}
              onClick={() => setGalleryOpen(true)}
              className={`raised rounded-lg p-1.5 text-fg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <FolderOpen size={14} aria-hidden />
            </button>
          </Tip>
        </div>
        <input
          ref={fileInput}
          type="file"
          accept={ACCEPT_ALL}
          multiple
          hidden
          onChange={(e) => {
            if (e.target.files) void handleFiles([...e.target.files]);
            e.target.value = "";
          }}
        />
      </div>

      <div ref={chips} className="relative isolate mx-2 mb-2 flex flex-wrap gap-0.5">
        <MovingLight within={chips} watch={roleFilter} className="lit-chip" />
        <button
          type="button"
          aria-pressed={roleFilter === "all"}
          onClick={() => setRoleFilter("all")}
          className={roleChip(roleFilter === "all")}
        >
          {STUDIO_REMIX.ingredients.all}
        </button>
        {ALL_ROLES.map((r) => (
          <button
            key={r}
            type="button"
            aria-pressed={roleFilter === r}
            onClick={() => setRoleFilter(r)}
            className={roleChip(roleFilter === r)}
          >
            {STUDIO_REMIX.ingredients.roles[r]}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto fade-foot p-2.5 pb-6">
        {visible.length === 0 ? (
          <div className="flex flex-col items-center gap-2.5 p-3 text-center">
            <Scene name="library" size="sm" />
            <p className="text-xs leading-relaxed text-fg-muted">{STUDIO_REMIX.ingredients.empty}</p>
            <div className="flex flex-wrap justify-center gap-1.5">
              <button
                type="button"
                onClick={() => fileInput.current?.click()}
                className={`inline-flex items-center gap-1 raised rounded-lg px-2.5 py-1 text-xs font-medium ${FOCUS_RING}`}
              >
                <Upload size={12} aria-hidden />
                {STUDIO_REMIX.ingredients.upload}
              </button>
              <button
                type="button"
                onClick={() => setGalleryOpen(true)}
                className={`inline-flex items-center gap-1 raised rounded-lg px-2.5 py-1 text-xs font-medium ${FOCUS_RING}`}
              >
                <FolderOpen size={12} aria-hidden />
                {STUDIO_REMIX.ingredients.fromGallery}
              </button>
            </div>
          </div>
        ) : (
          <div ref={cards} className="relative grid grid-cols-2 gap-2 max-lg:grid-cols-[repeat(auto-fill,6.5rem)]">
            {visible.map((item) => {
              const active = activeIds.includes(item.id);
              const renamed = renaming === item.id;
              return (
                <div
                  key={item.id}
                  data-remix-ingredient={item.id}
                  data-item={item.id}
                  className={clsx(
                    "group relative flex flex-col overflow-hidden rounded-xl",
                    active ? "choice choice-lit" : "slab",
                  )}
                >
                  <button
                    type="button"
                    aria-pressed={active}
                    onClick={() => handleActivate(item)}
                    className={`flex flex-col text-left ${FOCUS_RING}`}
                  >
                    <div className="relative aspect-square w-full overflow-hidden bg-bg-muted">
                      <RefThumb sha256={item.refSha256} mime={item.mime} alt={item.name} className="h-full w-full" />
                      {active && (
                        <span className="pop-on absolute top-1.5 left-1.5 grid size-5 place-items-center rounded-full bg-accent text-accent-fg shadow-soft">
                          <Check size={12} aria-hidden />
                        </span>
                      )}
                    </div>
                    {!renamed && <span className="truncate px-2 py-1.5 text-xs font-medium text-fg">@{item.name}</span>}
                  </button>
                  {renamed && (
                    <RenameBox
                      name={item.name}
                      label={STUDIO_REMIX.newNameFor(item.name)}
                      maxLength={80}
                      className={`niche m-0.5 min-w-0 rounded-lg px-1.5 py-0.5 text-sm ${FOCUS_RING}`}
                      onClose={(byKey) => {
                        backTo.current = byKey ? item.id : null;
                        setRenaming(null);
                      }}
                      onSave={(name) => void rename(item, name)}
                    />
                  )}
                  {/* Beside the toggle, not in it: a button cannot hold another. */}
                  <div className="pointer-events-none absolute inset-x-0 top-0 aspect-square">
                    <RoleChip item={item} onChoose={(role) => void changeRole(item, role)} />
                  </div>
                  {/* Unseen, not gone, while the box is open: the second press of a double-click
                      lands on it instead of on the picture, and the box keeps the focus. */}
                  <button
                    ref={(el) => {
                      if (el && !renamed && backTo.current === item.id) {
                        backTo.current = null;
                        el.focus();
                      }
                    }}
                    type="button"
                    aria-label={STUDIO_REMIX.renameIngredient(item.name)}
                    aria-hidden={renamed || undefined}
                    tabIndex={renamed ? -1 : undefined}
                    onMouseDown={(e) => {
                      if (renamed) e.preventDefault();
                    }}
                    onClick={() => setRenaming(item.id)}
                    className={clsx(
                      "absolute top-1.5 right-8 rounded-full bg-surface/85 p-1 text-fg-muted opacity-0 transition-opacity",
                      !renamed && "group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-surface hover:text-fg",
                      FOCUS_RING,
                    )}
                  >
                    <Pencil size={11} aria-hidden />
                  </button>
                  <button
                    type="button"
                    aria-label={`${STUDIO_REMIX.ingredients.remove} ${item.name}`}
                    onClick={() => void deleteIngredient(item.id).catch(props.onError)}
                    className={`absolute top-1.5 right-1.5 rounded-full bg-surface/85 p-1 text-fg-muted opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-danger hover:text-danger-fg ${FOCUS_RING}`}
                  >
                    <Trash2 size={11} aria-hidden />
                  </button>
                </div>
              );
            })}
          </div>
        )}
        <ListMotion key={roleFilter} list={cards} items={visible.map((i) => i.id)} />
      </div>

      <GalleryPickerDialog
        open={galleryOpen}
        onOpenChange={setGalleryOpen}
        allowedKinds={["image", "video"]}
        onPick={(run, output) => void handleGalleryPick(run, output)}
      />
    </aside>
  );
}
