import { useEffect, useId, useRef, useState } from "react";
import { DropdownMenu } from "radix-ui";
import { Boxes, ChevronDown, FolderOpen, HardDrive, Globe, Settings2 } from "lucide-react";
import { refreshModelsAfterDownloads, useApp } from "../store/app";
import { holdsModel } from "../store/modelChange";
import type { ModelOption } from "../lib/types";
import { CANT_OPEN, MODEL_PICKER, cantOpenReason } from "../lib/words";
import { localModelName, modelRefName } from "../lib/modelName";
import { openVoiceModels } from "../lib/openVoice";
import { visiblePath } from "./FolderChip";
import { openModelSettings } from "./ModelSettings";
import { CutName, useCutNames } from "./studio/CutName";
import { FOCUS_RING } from "./ui/styles";

/** The header button's words and its tooltip (the file name, when a catalog name stands for it). */
function labelFor(ref: string | null, options: ModelOption[]): { text: string; title: string } {
  return modelRefName(ref, options) ?? { text: MODEL_PICKER.choose, title: MODEL_PICKER.choose };
}

/** [0.0.6 item 8] How a local entry reads: its file name, and the end of its folder when
 *  another file in the list has the same name, each with invisible characters as codes. */
function entryWords(o: ModelOption): string {
  return o.hint ? `${visiblePath(o.label)} · ${visiblePath(o.hint)}` : visiblePath(o.label);
}

export function ModelPicker() {
  const { detail, modelOptions, refreshModelOptions, pickModel, openModelFile, runtime } = useApp();
  const current = detail?.chat.modelRef ?? null;
  // [0.3.0 F7] A file the app refused is on the list afterwards, dimmed: the list is read again
  // once the pick is over, so the header and this menu say so without the menu being reopened.
  const openFile = () => openModelFile().then(() => refreshModelOptions().catch(() => undefined));
  const choose = pickModel;

  // [0.3.0 F7] The header's "Choose another model" (after a load that cannot work) opens this menu.
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const onChoose = () => {
      setOpen(true);
      refreshModelOptions().catch(() => undefined);
    };
    window.addEventListener("app:choose-model", onChoose);
    return () => window.removeEventListener("app:choose-model", onChoose);
  }, [refreshModelOptions]);

  // The settings panel opens as the menu closes; the menu must not take the focus back.
  const openingSettings = useRef(false);

  // [0.0.6 item 8] The list names this chat's own model file the way the chat does (a link, a
  // mapped drive), so it is read again when the chat's model changes (another chat, a pick).
  const listedFor = useRef<string | null>(null);
  useEffect(() => {
    if (listedFor.current === current) return;
    listedFor.current = current;
    refreshModelOptions().catch(() => undefined);
  }, [current, refreshModelOptions]);

  // [0.0.6 item 8] A finished download shows up in the list without the menu being reopened.
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    void refreshModelsAfterDownloads().then((u) => {
      if (alive) stop = u;
      else u();
    });
    return () => {
      alive = false;
      stop?.();
    };
  }, []);

  // [0.3.0 F7] A dimmed row's reason is its description for a screen reader: the ids hang on this.
  const reasonId = useId();
  const local = modelOptions.filter((o) => o.source === "local");
  const friendly = (o: ModelOption) => {
    const n = localModelName(o.ref.slice("local:".length), null, modelOptions);
    return n && n.text !== n.title ? n.text : null;
  };
  const remote = modelOptions.filter((o) => o.source === "provider");
  // [0.4.0] With no chat open the button names the model loaded now (or loading), as the line
  // beside it does; "Choose a model" only when nothing is loaded. An open chat with no model
  // keeps "Choose a model": sending there fails until one is chosen.
  const loaded =
    detail === null && current === null && (runtime?.state === "ready" || runtime?.state === "starting") && runtime.modelPath
      ? localModelName(runtime.modelPath, runtime.modelName ?? null, modelOptions)
      : null;
  const named = loaded ?? labelFor(current, modelOptions);
  const shownName = visiblePath(named.text);
  const shownTitle = visiblePath(named.title);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [chipCut = shownName] = useCutNames(buttonRef, "chip", [shownName], 40);
  // [0.3.0 C4] The chip's dot, as on Studio's model chip: green while this chat's model is
  // loaded and ready on this computer, grey while it is not (also while it loads: the line
  // beside the chip says so), and the accent for an endpoint's model, which nothing here loads.
  // The grey is the muted colour at three quarters, which stands 3 to 1 against the chip in
  // both themes; any paler and the dot is hard to find in the dark theme.
  const localPath = current?.startsWith("local:") ? current.slice(6) : null;
  const dot =
    current === null
      ? loaded
        ? runtime?.state === "ready"
          ? "bg-success"
          : "bg-fg-muted/75"
        : null
      : localPath === null
        ? "bg-accent"
        : holdsModel(runtime, localPath) && runtime?.state === "ready"
          ? "bg-success"
          : "bg-fg-muted/75";

  return (
    <DropdownMenu.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) void refreshModelOptions();
      }}
    >
      <DropdownMenu.Trigger asChild>
        <button
          ref={buttonRef}
          type="button"
          className={
            // [0.0.6 header-layout] Gives way to the ready line beside it only down to 12
            // characters of the name and the ellipsis (9.75rem with the padding, the dot, the gaps
            // and the arrow: about 7rem for the name); the header moves its buttons to a second
            // row before that. The name ends in an ellipsis on its one line; it breaks anywhere, so
            // the header can count the name at that width and no more.
            // [0.3.0 C4] Studio's model chip: a soft pill as high as the header's buttons. The dot
            // took its room from the padding and the arrow (2.75rem around the name, as before),
            // so the name keeps its 7rem. A name cut short starts beside the dot (`text-left`: a
            // button centres its words, which left a gap of up to half a letter before the name).
            // [0.3.0 C4 fix 1] A hairline in the border colour for its edge: its ground alone stood
            // about 1.06 to 1 on Studio's grey; the surface with the soft shadow would have added
            // nothing in the dark theme.
            "flex h-8 max-w-xs min-w-[9.75rem] items-center gap-1.5 rounded-full border border-border bg-bg-muted/70 pr-1 text-left text-sm font-medium " +
            "hover:bg-bg-muted aria-expanded:bg-bg-muted data-[state=open]:bg-bg-muted " +
            (dot ? "pl-2 " : "pl-3 ") +
            FOCUS_RING
          }
          aria-label="Model for this chat"
          title={shownTitle}
        >
          {dot && <span data-model-dot aria-hidden className={`size-2 shrink-0 rounded-full ${dot}`} />}
          <CutName mark="chip" full={shownName} shown={chipCut} title={shownTitle} data-model-name />
          <ChevronDown size={12} className="shrink-0 text-fg-muted" aria-hidden />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          sideOffset={4}
          collisionPadding={8}
          // [0.0.6 item 8] Every installed model is listed, so the menu can be taller than the
          // window: it stops at the window's edge and scrolls.
          className="z-50 max-h-[var(--radix-dropdown-menu-content-available-height)] min-w-64 overflow-y-auto rounded-xl border border-border bg-surface p-1.5 shadow-pop"
          onCloseAutoFocus={(e) => {
            if (openingSettings.current) {
              openingSettings.current = false;
              e.preventDefault();
            }
          }}
        >
          {local.length > 0 && (
            <DropdownMenu.Label className="px-2 py-1 text-xs text-fg-muted">On this computer</DropdownMenu.Label>
          )}
          {local.map((o, i) => (
            <div key={o.ref} className="flex items-center gap-0.5">
              <DropdownMenu.Item
                onSelect={() => void choose(o.ref)}
                // A model this version cannot open is not picked: a pick would stop the model
                // that works and fail. The reason is the sentence its page, the chat header and
                // its Installed row say, as a tooltip and as the row's description.
                disabled={o.cantOpen}
                title={
                  o.cantOpen
                    ? cantOpenReason(o.cantOpenWhy)
                    : (friendly(o) ? `${visiblePath(o.label)} · ` : "") + visiblePath(o.ref.slice("local:".length))
                }
                aria-describedby={o.cantOpen ? `${reasonId}-${i}` : undefined}
                className="flex min-w-0 flex-1 cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[disabled]:opacity-60 data-[highlighted]:bg-bg-muted"
              >
                <HardDrive size={14} aria-hidden /> <span className="truncate">{visiblePath(friendly(o) ?? o.label)}</span>
                {o.cantOpen && (
                  <>
                    {" "}
                    <span className="shrink-0 text-xs text-fg-muted">· {CANT_OPEN.picker.short}</span>
                  </>
                )}
                {o.hint && (
                  <>
                    {" "}
                    <span className="max-w-[50%] shrink-0 truncate text-xs text-fg-muted">· {visiblePath(o.hint)}</span>
                  </>
                )}
              </DropdownMenu.Item>
              {o.cantOpen && (
                <span id={`${reasonId}-${i}`} className="sr-only">
                  {cantOpenReason(o.cantOpenWhy)}
                </span>
              )}
              {/* 0.3.0 Voice: a voice model is not picked here; Voice gets it. */}
              {o.cantOpen && o.cantOpenWhy === "voice" && (
                <DropdownMenu.Item
                  onSelect={openVoiceModels}
                  aria-label={`${CANT_OPEN.openVoice}: ${entryWords(o)}`}
                  className="shrink-0 cursor-default rounded-lg px-2 py-1.5 text-xs text-fg-muted underline outline-none data-[highlighted]:bg-bg-muted data-[highlighted]:text-fg"
                >
                  {CANT_OPEN.openVoice}
                </DropdownMenu.Item>
              )}
              <DropdownMenu.Item
                onSelect={() => {
                  openingSettings.current = true;
                  openModelSettings(o.ref.slice("local:".length));
                }}
                aria-label={`Settings for this model: ${entryWords(o)}`}
                title="Settings for this model"
                className="shrink-0 cursor-default rounded-lg p-1.5 text-fg-muted outline-none data-[highlighted]:bg-bg-muted data-[highlighted]:text-fg"
              >
                <Settings2 size={14} aria-hidden />
              </DropdownMenu.Item>
            </div>
          ))}
          {remote.length > 0 && (
            <DropdownMenu.Label className="px-2 py-1 text-xs text-fg-muted">Endpoints</DropdownMenu.Label>
          )}
          {remote.map((o) => (
            <DropdownMenu.Item
              key={o.ref}
              onSelect={() => void choose(o.ref)}
              className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
            >
              <Globe size={14} aria-hidden /> <span className="truncate">{visiblePath(o.label)}</span>
            </DropdownMenu.Item>
          ))}
          <DropdownMenu.Separator className="my-1 h-px bg-border" />
          <DropdownMenu.Item
            onSelect={() => void openFile()}
            className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
          >
            <FolderOpen size={14} aria-hidden /> Open a GGUF file…
          </DropdownMenu.Item>
          <DropdownMenu.Item
            onSelect={() => window.dispatchEvent(new Event("app:open-models"))}
            className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
          >
            <Boxes size={14} aria-hidden /> Find and manage models…
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
