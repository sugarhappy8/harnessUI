import { useId, useRef, useState } from "react";
import { AudioLines, Expand, Film, ImagePlus, Paintbrush, X } from "lucide-react";
import { INPUT_ROLE, MASK_PAINTER, STUDIO_COMPOSER, STUDIO_REFS } from "../../lib/words";
import { useStudio, type StudioTab } from "../../store/studio";
import { DropVeil, useFilesOver } from "../light/DropVeil";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";
import { ExtendPictureDialog, MaskPainter } from "./MaskPainter";
import {
  AUDIO_TYPES,
  dropTarget,
  fromDrop,
  fromFiles,
  fromMediaFiles,
  PICTURE_TYPES,
  refKey,
  UNDER_VEIL,
  RefThumb,
  RefusalWords,
  useAdding,
  useNativeDropOn,
  VIDEO_TYPES,
} from "./RefTray";
import { CARD_BUTTON, PICTURE_TILE } from "./styles";
import type { MediaModel, ParamSpec, RefRole } from "./types";

// The composer's input media zones (0.2.0 Task U3; 0.8.0 multimodal video/audio refs): one zone
// per non-reference media field of the model (inpainting source/mask, control image, video
// start/end frames, VACE motion control video, S2V driving audio, omni reference videos/audios).
// Single-slot roles replace on drop/pick; multi-slot roles (refVideo, refAudio) allow up to `max`
// chips with individual remove buttons. Reference pictures stay in the strip (RefTray.tsx).

/** The roles that have a zone of their own. */
const ZONE_ROLES: ReadonlySet<RefRole> = new Set<RefRole>([
  "source",
  "mask",
  "control",
  "startFrame",
  "endFrame",
  "controlVideo",
  "drivingAudio",
  "refVideo",
  "refAudio",
]);

function mediaKindOf(role: RefRole): "image" | "video" | "audio" {
  if (role === "controlVideo" || role === "refVideo") return "video";
  if (role === "drivingAudio" || role === "refAudio") return "audio";
  return "image";
}

function acceptFor(media: "image" | "video" | "audio"): string {
  if (media === "video") return VIDEO_TYPES;
  if (media === "audio") return AUDIO_TYPES;
  return PICTURE_TYPES;
}

/** What a zone's tooltip says: Studio's own hint for specialized roles, else the field's help. */
function hintOf(spec: ParamSpec, role: RefRole): string | null {
  if (role in INPUT_ROLE.hint) return INPUT_ROLE.hint[role as keyof typeof INPUT_ROLE.hint];
  return spec.help;
}

/** One zone per input media field of `model`, in its order; nothing when it has none. */
export function InputZones(props: { tab: StudioTab; model: MediaModel }) {
  const zones = props.model.params.filter((p) => p.kind.type === "images" && ZONE_ROLES.has(p.kind.role));
  if (zones.length === 0) return null;
  const hasMaskField = zones.some((p) => p.kind.type === "images" && p.kind.role === "mask");
  const sizeSpec = props.model.params.find((p) => p.kind.type === "size");
  const sizeMultiple = sizeSpec?.kind.type === "size" ? sizeSpec.kind.rules.multipleOf : 64;
  const maxSide = sizeSpec?.kind.type === "size" ? sizeSpec.kind.rules.maxSide : 2048;
  return (
    // `contents`: each zone is an item of the composer's row, beside the strip.
    <div data-input-zones className="contents">
      {zones.map((spec) =>
        spec.kind.type === "images" && spec.kind.max > 1 ? (
          <MultiMediaZone key={spec.key} tab={props.tab} spec={spec} />
        ) : (
          <InputZone
            key={spec.key}
            tab={props.tab}
            spec={spec}
            hasMaskField={hasMaskField}
            sizeMultiple={sizeMultiple}
            maxSide={maxSide}
          />
        ),
      )}
    </div>
  );
}

/** Multi-clip zone for omni-reference videos (`refVideo`) or audios (`refAudio`). */
function MultiMediaZone(props: { tab: StudioTab; spec: ParamSpec }) {
  const { tab, spec } = props;
  const role: RefRole = spec.kind.type === "images" ? spec.kind.role : "refVideo";
  const max = spec.kind.type === "images" ? spec.kind.max : 3;
  const media = mediaKindOf(role);
  const refs = useStudio((s) => s.drafts[tab].refs);
  const removeRef = useStudio((s) => s.removeRef);
  const { add, error } = useAdding(tab);
  const fileInput = useRef<HTMLInputElement>(null);
  const zone = useRef<HTMLButtonElement>(null);
  const items = refs.flatMap((item, index) => ((item.role ?? "reference") === role ? [{ item, index }] : []));
  const hint = hintOf(spec, role);
  const Icon = media === "video" ? Film : media === "audio" ? AudioLines : ImagePlus;
  const take = (files: File[]) => {
    const sources = media === "image" ? fromFiles(files) : fromMediaFiles(files, media);
    add(sources, role, false);
  };
  const over = useFilesOver(zone);
  useNativeDropOn(zone, (count) => add(fromDrop(count, role, media), role, false));
  const addButton = (
    <button
      ref={zone}
      type="button"
      data-input-zone
      aria-label={STUDIO_COMPOSER.addInput(spec.label)}
      onClick={() => fileInput.current?.click()}
      className={`relative ${PICTURE_TILE} border-dashed border-border-strong px-3 text-fg-muted hover:border-accent hover:text-fg ${FOCUS_RING} ${over === "none" ? "" : UNDER_VEIL}`}
      {...dropTarget(take)}
    >
      <Icon size={16} aria-hidden className="shrink-0" />
      <span>{spec.label}</span>
      <DropVeil over={over} label={spec.label} />
    </button>
  );
  return (
    <div data-param={spec.key} className="contents">
      {items.map(({ item, index }, n) => {
        const name = media === "video" ? STUDIO_REFS.video(n + 1) : media === "audio" ? STUDIO_REFS.audio(n + 1) : STUDIO_REFS.picture(n + 1);
        return (
          <div key={`${item.sha256}-${index}`} data-item={refKey(refs, index)} className={`${PICTURE_TILE} border-border bg-surface p-1 pr-1.5`}>
            <RefThumb sha256={item.sha256} mime={item.mime} alt={name} className="size-10 rounded-lg" />
            <span className="text-xs text-fg-muted">{name}</span>
            <button
              type="button"
              aria-label={STUDIO_COMPOSER.remove(name)}
              onClick={() => removeRef(tab, index)}
              className={`rounded-full p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={14} aria-hidden />
            </button>
          </div>
        );
      })}
      {items.length < max && (hint ? <Tip content={hint}>{addButton}</Tip> : addButton)}
      <input
        ref={fileInput}
        type="file"
        accept={acceptFor(media)}
        multiple
        hidden
        aria-label={STUDIO_REFS.chooseFor(spec.label, media)}
        onChange={(e) => {
          if (e.target.files) take([...e.target.files]);
          e.target.value = "";
        }}
      />
      {error && (
        <p role="alert" className="basis-full text-xs text-danger">
          <RefusalWords error={error} />
        </p>
      )}
    </div>
  );
}

/** The zone of single-file input field `spec` (picture, motion video, or driving audio) in `tab`'s draft. */
export function InputZone(props: {
  tab: StudioTab;
  spec: ParamSpec;
  hasMaskField?: boolean;
  sizeMultiple?: number;
  maxSide?: number;
}) {
  const { tab, spec } = props;
  const role: RefRole = spec.kind.type === "images" ? spec.kind.role : "source";
  const media = mediaKindOf(role);
  const required = spec.kind.type === "images" && spec.kind.min >= 1;
  const refs = useStudio((s) => s.drafts[tab].refs);
  const maskStrokes = useStudio((s) => s.drafts[tab].maskStrokes ?? null);
  const setMaskStrokes = useStudio((s) => s.setMaskStrokes);
  const removeRef = useStudio((s) => s.removeRef);
  const { add, addAsync, error } = useAdding(tab);
  const fileInput = useRef<HTMLInputElement>(null);
  const zone = useRef<HTMLButtonElement>(null);
  const labelId = useId();
  const index = refs.findIndex((r) => (r.role ?? "reference") === role);
  const item = index >= 0 ? refs[index] : undefined;
  const sourceItem = refs.find((r) => (r.role ?? "reference") === "source") ?? null;
  const [painterOpen, setPainterOpen] = useState(false);
  const [extendOpen, setExtendOpen] = useState(false);
  const PlaceholderIcon = media === "video" ? Film : media === "audio" ? AudioLines : ImagePlus;

  const take = (files: File[]) => {
    const first = files.slice(0, 1);
    const sources = media === "image" ? fromFiles(first) : fromMediaFiles(first, media);
    add(sources, role, true);
  };
  const over = useFilesOver(zone);
  useNativeDropOn(zone, () => add(fromDrop(1, role, media), role, true));
  const hint = hintOf(spec, role);

  // The button covers the whole tile, so the tile is one target to press or drop on; the
  // label and "required" are drawn under it, and Remove sits above it.
  const button = (
    <button
      ref={zone}
      type="button"
      data-input-zone
      aria-label={item ? STUDIO_REFS.change(spec.label, media) : STUDIO_COMPOSER.addInput(spec.label)}
      onClick={() => fileInput.current?.click()}
      className={`absolute inset-0 rounded-xl ${FOCUS_RING}`}
      {...dropTarget(take)}
    />
  );

  return (
    <>
      <div className="flex flex-col items-start gap-1">
        <div
          role="group"
          aria-labelledby={labelId}
          data-param={spec.key}
          className={`relative ${PICTURE_TILE} pr-3 ${item ? "border-border bg-surface pl-1" : "border-dashed border-border-strong pl-2.5 text-fg-muted hover:border-accent hover:text-fg"} ${over === "none" ? "" : UNDER_VEIL}`}
        >
          {item ? (
            <RefThumb sha256={item.sha256} mime={item.mime} alt={spec.label} className="size-10 rounded-lg" />
          ) : (
            <PlaceholderIcon size={16} aria-hidden className="shrink-0" />
          )}
          <span className="flex flex-col leading-tight whitespace-nowrap">
            {/* Names the group; the button says what pressing it does. */}
            <span id={labelId} aria-hidden className={item ? "text-fg" : undefined}>
              {spec.label}
            </span>
            {required && <span className="text-xs text-fg-muted">{STUDIO_COMPOSER.required}</span>}
          </span>
          {hint ? <Tip content={hint}>{button}</Tip> : button}
          <DropVeil over={over} label={spec.label} />
          {item && (
            <button
              type="button"
              aria-label={STUDIO_COMPOSER.remove(spec.label)}
              onClick={() => removeRef(tab, index)}
              className={`relative -mr-1.5 rounded-full p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={14} aria-hidden />
            </button>
          )}
          <input
            ref={fileInput}
            type="file"
            accept={acceptFor(media)}
            hidden
            aria-label={STUDIO_REFS.chooseFor(spec.label, media)}
            onChange={(e) => {
              if (e.target.files) take([...e.target.files]);
              e.target.value = "";
            }}
          />
        </div>

        {role === "mask" && (
          <Tip content={sourceItem ? MASK_PAINTER.openHint : MASK_PAINTER.needsSource}>
            <span className="inline-flex">
              <button
                type="button"
                disabled={!sourceItem}
                onClick={() => setPainterOpen(true)}
                className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs disabled:opacity-45 ${FOCUS_RING}`}
              >
                <Paintbrush size={12} aria-hidden />
                {MASK_PAINTER.open}
              </button>
            </span>
          </Tip>
        )}

        {role === "source" && props.hasMaskField && item && (
          <Tip content={MASK_PAINTER.extendHint}>
            <button
              type="button"
              onClick={() => setExtendOpen(true)}
              className={`${CARD_BUTTON} inline-flex items-center gap-1.5 text-xs ${FOCUS_RING}`}
            >
              <Expand size={12} aria-hidden />
              {MASK_PAINTER.extend}
            </button>
          </Tip>
        )}
      </div>

      {role === "mask" && (
        <MaskPainter
          open={painterOpen}
          onOpenChange={setPainterOpen}
          source={sourceItem}
          initial={maskStrokes}
          onDone={(file, nextState) => {
            setMaskStrokes(tab, nextState);
            // The mask it replaces takes the strokes kept with it away (`removeRef`): they are kept
            // again once the new one is in its place.
            void addAsync(fromFiles([file]), "mask", true).then(() => setMaskStrokes(tab, nextState));
          }}
        />
      )}

      {role === "source" && props.hasMaskField && item && (
        <ExtendPictureDialog
          open={extendOpen}
          onOpenChange={setExtendOpen}
          source={item}
          multiple={props.sizeMultiple ?? 64}
          maxSide={props.maxSide ?? 2048}
          onApply={async (extendedSource, maskFile, maskBase, width, height) => {
            const srcErr = await addAsync(fromFiles([extendedSource]), "source", true);
            if (srcErr) throw new Error(srcErr.message);
            const maskErr = await addAsync(fromFiles([maskFile]), "mask", true);
            if (maskErr) throw new Error(maskErr.message);
            // Save the border mask as base strokes against the newly uploaded extended source.
            const latestSource = useStudio.getState().drafts[tab].refs.find((r) => r.role === "source");
            if (latestSource) {
              setMaskStrokes(tab, {
                sourceSha256: latestSource.sha256,
                strokes: [],
                inverted: false,
                base: maskBase,
                baseWidth: width,
                baseHeight: height,
              });
            }
          }}
        />
      )}

      {error && (
        <p role="alert" className="basis-full text-xs text-danger">
          <RefusalWords error={error} />
        </p>
      )}
    </>
  );
}
