import { useCallback, useEffect, useId, useMemo, useRef, useState, type PointerEvent } from "react";
import { DropdownMenu } from "radix-ui";
import {
  Boxes,
  Check,
  ChevronDown,
  ChevronRight,
  Cloud,
  Download,
  FolderOpen,
  HardDrive,
  Monitor,
  Network,
  PowerOff,
  Search,
  Settings2,
  X,
} from "lucide-react";
import * as ipc from "../lib/ipc";
import { refreshModelsAfterDownloads, toErrorInfo, useApp } from "../store/app";
import { useConnect } from "../store/connect";
import { holdsModel, isLoadedNow, unloadModel } from "../store/modelChange";
import type { ModelOption, Verdict } from "../lib/types";
import {
  CANT_OPEN,
  CONNECT,
  FIT_WORDS,
  MODEL_MENU,
  MODEL_PICKER,
  MODEL_SPEED,
  cantOpenReason,
  measuredSpeedLine,
} from "../lib/words";
import { formatBytes } from "../lib/format";
import { localModelName, modelRefName } from "../lib/modelName";
import { openVoiceModels } from "../lib/openVoice";
import { FitPip } from "./FitBadge";
import { visiblePath } from "./FolderChip";
import { Scene } from "./light/Scene";
import { openModelSettings } from "./ModelSettings";
import { FIT_CACHE_MS, fitCache } from "./models/fitCache";
import { CutName, useCutNames } from "./studio/CutName";
import { SplitLoadPickerBar } from "./connect/SplitLoadControl";
import { FOCUS_RING } from "./ui/styles";
import { Tip } from "./ui/Tip";

function freshFits(paths: readonly string[]): Record<string, Verdict> {
  const now = Date.now();
  const out: Record<string, Verdict> = {};
  for (const path of paths) {
    const hit = fitCache.get(path);
    if (hit && now - hit.at < FIT_CACHE_MS) out[path] = hit.verdict;
  }
  return out;
}

/** The header button's words and its tooltip (the file name, when a catalog name stands for it). */
function labelFor(ref: string | null, options: ModelOption[]): { text: string; title: string } {
  return modelRefName(ref, options) ?? { text: MODEL_PICKER.choose, title: MODEL_PICKER.choose };
}

/** [0.0.6 item 8] How a local entry reads: its file name, and the end of its folder when
 *  another file in the list has the same name, each with invisible characters as codes. */
function entryWords(o: ModelOption): string {
  return o.hint ? `${visiblePath(o.label)} · ${visiblePath(o.hint)}` : visiblePath(o.label);
}

/** Matches every whitespace-separated term in `query` against a model option's visible fields. */
function optionMatchesFilter(o: ModelOption, fullName: string, query: string): boolean {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return true;
  const hay = [fullName, o.label, o.friendlyName, o.quant, o.hint, o.computerName, o.source]
    .filter((v): v is string => Boolean(v))
    .join(" ")
    .toLowerCase();
  return terms.every((t) => hay.includes(t));
}

/** Loads a model on a paired computer; a refusal, or a computer that can't be reached, is said in
 *  the app's error notice (the menu has closed by then). */
async function loadOnComputer(deviceId: string, key: string, computer: string): Promise<void> {
  const { showError } = useApp.getState();
  try {
    const answer = await useConnect.getState().loadOn(deviceId, key);
    if (answer.ok) return;
    showError({
      code: "computer_load",
      message: CONNECT.loadOnComputerFailed(computer),
      nextStep: CONNECT.loadOnComputerWhy(computer, answer.reason),
      details: "",
    });
  } catch (err) {
    showError(toErrorInfo(err));
  }
}

/** Show the inline filter bar inside the dropdown once a user has this many models. */
const FILTER_THRESHOLD = 4;

/** How long the pointer rests on a row before its submenu opens (the menu's own time). */
const SUBMENU_REST_MS = 100;

export function ModelPicker() {
  const { detail, modelOptions, refreshModelOptions, pickModel, openModelFile, runtime } = useApp();
  const current = detail?.chat.modelRef ?? null;
  // [0.3.0 F7] A file the app refused is on the list afterwards, dimmed: the list is read again
  // once the pick is over, so the header and this menu say so without the menu being reopened.
  const openFile = () => openModelFile().then(() => refreshModelOptions().catch(() => undefined));
  const choose = pickModel;

  // [0.3.0 F7] The header's "Choose another model" (after a load that cannot work) opens this menu.
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const filterRef = useRef<HTMLInputElement>(null);
  const [fits, setFits] = useState<Record<string, Verdict>>({});

  // [0.3.0 F7] A dimmed row's reason is its description for a screen reader: the ids hang on this.
  const reasonId = useId();
  const connectStatus = useConnect((s) => s.status);
  const connectDevices = connectStatus?.devices ?? [];
  const local = useMemo(() => modelOptions.filter((o) => o.source === "local"), [modelOptions]);
  // [0.6.0 CN1.12] Paired computers sit in their own second group ("My computers"), never under
  // "On your network" or "Online models".
  const computers = useMemo(() => modelOptions.filter((o) => o.source === "computer"), [modelOptions]);
  const friendly = (o: ModelOption) => {
    const n = localModelName(o.ref.slice("local:".length), null, modelOptions);
    return n && n.text !== n.title ? n.text : null;
  };
  const remote = useMemo(() => modelOptions.filter((o) => o.source === "provider"), [modelOptions]);
  // [0.6.0 B11.1] Split endpoints by place: this computer / local network under "On your network",
  // internet or unknown under "Online models (need the internet)" (the safe side).
  const network = useMemo(
    () => remote.filter((o) => o.place === "thisComputer" || o.place === "localNetwork"),
    [remote],
  );
  const online = useMemo(
    () => remote.filter((o) => o.place !== "thisComputer" && o.place !== "localNetwork"),
    [remote],
  );

  const seedCachedFits = useCallback((list: readonly ModelOption[]) => {
    const paths = list
      .filter((o) => o.source === "local" && !o.cantOpen)
      .map((o) => o.ref.slice("local:".length));
    const cached = freshFits(paths);
    if (Object.keys(cached).length > 0) setFits((prev) => ({ ...prev, ...cached }));
  }, []);

  useEffect(() => {
    const onChoose = () => {
      seedCachedFits(useApp.getState().modelOptions);
      setFilter("");
      setOpen(true);
      refreshModelOptions().catch(() => undefined);
    };
    window.addEventListener("app:choose-model", onChoose);
    return () => window.removeEventListener("app:choose-model", onChoose);
  }, [refreshModelOptions, seedCachedFits]);

  // [0.6.0 B11.2] When the menu opens, read fits in parallel for every local file this version can
  // open whose fit is not already fresh in the 60 s cache. Failures are ignored individually.
  useEffect(() => {
    if (!open) return;
    let readInfo: typeof ipc.modelLoadInfo | undefined;
    try {
      readInfo = ipc.modelLoadInfo;
    } catch {
      return;
    }
    if (typeof readInfo !== "function") return;
    const now = Date.now();
    const missing = local
      .filter((o) => !o.cantOpen)
      .map((o) => o.ref.slice("local:".length))
      .filter((path) => {
        const hit = fitCache.get(path);
        return !hit || now - hit.at >= FIT_CACHE_MS;
      });
    if (missing.length === 0) return;
    let alive = true;
    const fetchInfo = readInfo;
    void Promise.all(
      missing.map(async (path) => {
        try {
          const info = await fetchInfo(path);
          if (!info) return null;
          const verdict: Verdict | null = info.tooLarge ? "red" : info.fit;
          if (!verdict) return null;
          fitCache.set(path, { verdict, at: Date.now() });
          return [path, verdict] as const;
        } catch {
          return null;
        }
      }),
    ).then((results) => {
      if (!alive) return;
      const updates: Record<string, Verdict> = {};
      for (const r of results) {
        if (r) updates[r[0]] = r[1];
      }
      if (Object.keys(updates).length > 0) {
        setFits((prev) => ({ ...prev, ...updates }));
      }
    });
    return () => {
      alive = false;
    };
  }, [open, local]);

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
  const contentRef = useRef<HTMLDivElement | null>(null);
  /** The rows the arrow keys reach, in order. */
  const menuRows = () =>
    Array.from(contentRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([data-disabled])') ?? []);
  // [1.1.0 V5] Enter in the filter presses the first model drawn that can be opened (a row that
  // cannot is not among `menuRows`), or, when nothing matches, the offer to search Hugging Face.
  const pressFirstMatch = () => menuRows().find((el) => el.hasAttribute("data-enter-target"))?.click();
  // [1.1.0 V5] The header's "Unload to free memory", from the loaded model's row: it asks first
  // while the model is in use, and says why when the model did not unload.
  const unload = () =>
    void unloadModel(useApp.getState().runtime).catch((err: unknown) =>
      useApp.getState().showError(toErrorInfo(err)),
    );
  // The menu moves the focus to the row under the pointer, and to itself as the pointer leaves
  // one. While the filter is being typed in, the focus stays there.
  // A row that opens a submenu is told of no pointer then, so it would not open either: resting on
  // it opens it here, as the menu does, and the focus goes there with it.
  const resting = useRef<{ on: HTMLElement; timer: number } | null>(null);
  const stopResting = () => {
    if (resting.current) window.clearTimeout(resting.current.timer);
    resting.current = null;
  };
  useEffect(() => stopResting, []);
  const keepTyping = (e: PointerEvent) => {
    const typing = filterRef.current !== null && document.activeElement === filterRef.current;
    if (typing) e.preventDefault();
    const at = e.type === "pointermove" ? e.target : e.relatedTarget;
    const opens = at instanceof Element ? at.closest<HTMLElement>('[role="menuitem"][aria-haspopup="menu"]') : null;
    if (!typing || opens !== resting.current?.on) stopResting();
    if (!typing || !opens || resting.current || e.type !== "pointermove" || e.pointerType !== "mouse") return;
    const timer = window.setTimeout(() => {
      resting.current = null;
      if (opens.isConnected) opens.click();
    }, SUBMENU_REST_MS);
    resting.current = { on: opens, timer };
  };
  const [contentEl, setContentEl] = useState<HTMLDivElement | null>(null);
  const setMenuRef = useCallback((el: HTMLDivElement | null) => {
    contentRef.current = el;
    setContentEl(el);
  }, []);
  const [chipCut = shownName] = useCutNames(buttonRef, "chip", [shownName], 40);

  // [0.6.0 B11.3] Middle-cut names for every model row inside the fixed-width menu.
  const localNames = local.map((o) => visiblePath(friendly(o) ?? o.label));
  const computerNames = computers.map((o) => visiblePath(o.label));
  const networkNames = network.map((o) => visiblePath(o.label));
  const onlineNames = online.map((o) => visiblePath(o.label));
  const allMenuNames = [...localNames, ...computerNames, ...networkNames, ...onlineNames];
  const cutMenuNames = useCutNames(contentRef, "picker", open && contentEl ? allMenuNames : [], 34);
  const localCuts = cutMenuNames.slice(0, localNames.length);
  const computerStart = localNames.length;
  const computerCuts = cutMenuNames.slice(computerStart, computerStart + computerNames.length);
  const networkStart = computerStart + computerNames.length;
  const networkCuts = cutMenuNames.slice(networkStart, networkStart + networkNames.length);
  const onlineCuts = cutMenuNames.slice(networkStart + networkNames.length);

  // [0.6.6] Inline search narrows all four groups when the user has multiple models.
  const query = filter.trim();
  const showFilter = modelOptions.length >= FILTER_THRESHOLD;
  const localRows = local
    .map((o, i) => ({ o, i, fullName: localNames[i]!, cutName: localCuts[i] ?? localNames[i]! }))
    .filter((r) => optionMatchesFilter(r.o, r.fullName, query));
  const computerRows = computers
    .map((o, i) => ({ o, i, fullName: computerNames[i]!, cutName: computerCuts[i] ?? computerNames[i]! }))
    .filter((r) => optionMatchesFilter(r.o, r.fullName, query));
  const networkRows = network
    .map((o, i) => ({ o, i, fullName: networkNames[i]!, cutName: networkCuts[i] ?? networkNames[i]! }))
    .filter((r) => optionMatchesFilter(r.o, r.fullName, query));
  const onlineRows = online
    .map((o, i) => ({ o, i, fullName: onlineNames[i]!, cutName: onlineCuts[i] ?? onlineNames[i]! }))
    .filter((r) => optionMatchesFilter(r.o, r.fullName, query));
  const totalVisible = localRows.length + computerRows.length + networkRows.length + onlineRows.length;

  // Which model ref is active right now (the chat's model, or the loaded model when no chat is open).
  const activeRef = current ?? (loaded && runtime?.modelPath ? `local:${runtime.modelPath}` : null);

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
          : holdsModel(runtime, localPath) && runtime?.state === "failed"
            ? "bg-danger"
            : "bg-fg-muted/75";

  return (
    <DropdownMenu.Root
      open={open}
      onOpenChange={(o) => {
        if (o) seedCachedFits(modelOptions);
        setFilter("");
        setOpen(o);
        if (o) void refreshModelOptions();
      }}
    >
      <Tip content={shownTitle}>
        <DropdownMenu.Trigger asChild>
          <button
            ref={buttonRef}
            type="button"
            // [1.1.0 V5] The focus comes back here as the menu closes. An Enter or Space still held
            // from a row or the filter repeats on it, and would open the menu again and pick.
            onKeyDown={(e) => {
              if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
            }}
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
              "chip group flex h-8 max-w-[18rem] min-w-[7rem] items-center gap-1.5 rounded-full border border-border pr-2 text-left text-sm font-medium " +
              (dot ? "pl-2 " : "pl-3 ") +
              FOCUS_RING
            }
            aria-label="Model for this chat"
          >
            {dot && <span data-model-dot aria-hidden className={`size-2 shrink-0 rounded-full ${dot}`} />}
            <CutName mark="chip" full={shownName} shown={chipCut} title={shownTitle} data-model-name />
            <ChevronDown
              size={12}
              className="shrink-0 text-fg-muted transition-transform duration-150 group-data-[state=open]:rotate-180"
              aria-hidden
            />
          </button>
        </DropdownMenu.Trigger>
      </Tip>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          ref={setMenuRef}
          align="start"
          sideOffset={4}
          collisionPadding={8}
          // [0.0.6 item 8; 0.6.0 B11.3] Fixed 360 px width (capped to viewport less 16 px) so long
          // names cut cleanly in the middle instead of widening the menu; scrolls at window edge.
          className="z-50 max-h-[var(--radix-dropdown-menu-content-available-height)] w-[22.5rem] max-w-[calc(100vw-1rem)] overflow-y-auto rounded-xl border border-border bg-surface p-1.5 shadow-pop [&:has([data-model-picker-filter]:focus)_[role=menuitem]:not([data-disabled]):hover]:bg-bg-muted"
          onPointerMoveCapture={keepTyping}
          onPointerOutCapture={keepTyping}
          // [1.1.0 V5] A held Enter or Space presses no row: the one that opened the menu from its
          // button repeats on the first row, which may not be this chat's model.
          onKeyDownCapture={(e) => {
            const onRow = (e.target as Element).getAttribute("role") === "menuitem";
            if (onRow && e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
          }}
          onKeyDown={(e) => {
            // Up from the first row goes to the filter: the menu takes Tab, so this is its way in.
            if (e.key === "ArrowUp" && filterRef.current && e.target === menuRows()[0]) {
              e.preventDefault();
              filterRef.current.focus();
            }
          }}
          // Escape in a filter with words in it clears them; a second Escape closes the menu.
          onEscapeKeyDown={(e) => {
            if (filter && filterRef.current && document.activeElement === filterRef.current) {
              e.preventDefault();
              setFilter("");
            }
          }}
          onCloseAutoFocus={(e) => {
            if (openingSettings.current) {
              openingSettings.current = false;
              e.preventDefault();
            }
          }}
        >
          {showFilter && (
            <div className="sticky top-0 z-10 -mx-1.5 -mt-1.5 mb-1 border-b border-border bg-surface/95 px-2 py-2 backdrop-blur-sm">
              <div className="relative flex items-center">
                <Search size={13} className="pointer-events-none absolute left-2.5 text-fg-muted" aria-hidden />
                <input
                  ref={filterRef}
                  type="text"
                  data-model-picker-filter
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Escape" || e.key === "Tab") return;
                    // The other keys are the text's, not the menu's (its rows by first letter).
                    e.stopPropagation();
                    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                      e.preventDefault();
                      menuRows().at(e.key === "ArrowDown" ? 0 : -1)?.focus();
                    } else if (e.key === "Enter") {
                      // [1.1.0 V5] An Enter that ends an input method's word is that method's
                      // (229: WebKit ends the composition first). With nothing typed it picks
                      // nothing, so a stray Enter loads no model.
                      if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229 || !query) return;
                      // The key is used here. Held down, it repeats on the button the focus goes
                      // back to as the menu closes, which lets the repeats pass.
                      e.preventDefault();
                      pressFirstMatch();
                    }
                  }}
                  placeholder={MODEL_MENU.filterPlaceholder}
                  aria-label={MODEL_MENU.filterLabel}
                  className={`niche w-full rounded-lg py-1.5 pr-7 pl-8 text-xs placeholder:text-fg-muted ${FOCUS_RING}`}
                />
                {filter && (
                  <button
                    type="button"
                    aria-label={MODEL_MENU.clearFilter}
                    onClick={() => {
                      setFilter("");
                      filterRef.current?.focus();
                    }}
                    onMouseDown={(e) => e.preventDefault()}
                    className="absolute right-1.5 grid size-5 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg"
                  >
                    <X size={12} aria-hidden />
                  </button>
                )}
              </div>
              {query && totalVisible > 0 && (
                <p className="mt-1 px-0.5 text-xs text-fg-muted tabular-nums">
                  {totalVisible === 1 ? "1 matching model" : `${totalVisible} matching models`}
                </p>
              )}
            </div>
          )}
          {modelOptions.length === 0 && (
            <div className="px-2.5 py-2 text-xs text-fg-muted">
              <Scene name="downloads" size="sm" className="mx-auto mb-1" />
              <p>{MODEL_MENU.emptyHint}</p>
              <DropdownMenu.Item
                onSelect={() => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }))}
                className="mt-2 flex cursor-default items-center gap-2 rounded-lg bg-accent/10 px-2.5 py-1.5 text-sm font-medium text-accent outline-none data-[highlighted]:bg-accent/15"
              >
                <Download size={14} aria-hidden />
                <span>{MODEL_MENU.browseModels}</span>
              </DropdownMenu.Item>
            </div>
          )}
          {query && totalVisible === 0 && (
            <div className="space-y-1 px-2 py-2">
              <p role="status" className="px-0.5 text-xs text-fg-muted">
                {MODEL_MENU.noMatches(query)}
              </p>
              <DropdownMenu.Item
                data-enter-target
                onSelect={() =>
                  window.dispatchEvent(
                    new CustomEvent("app:open-models", { detail: { tab: "browse", query } }),
                  )
                }
                className="flex cursor-default items-center gap-2 rounded-lg bg-accent/10 px-2.5 py-1.5 text-sm font-medium text-accent outline-none data-[highlighted]:bg-accent/15"
              >
                <Search size={14} className="shrink-0" aria-hidden />
                <span className="min-w-0 truncate">{MODEL_MENU.searchHub(query)}</span>
              </DropdownMenu.Item>
            </div>
          )}
          <SplitLoadPickerBar filterQuery={query} onBeforeNavigate={() => setOpen(false)} />
          {localRows.length > 0 && (
            <DropdownMenu.Label className="px-2 py-1 text-xs font-medium text-fg-muted">
              {MODEL_MENU.local}
            </DropdownMenu.Label>
          )}
          {localRows.map(({ o, i, fullName, cutName }) => {
            const path = o.ref.slice("local:".length);
            const selected = o.ref === activeRef;
            const verdict = !o.cantOpen ? (fits[path] ?? null) : null;
            const headFacts = [o.quant, o.sizeBytes != null ? formatBytes(o.sizeBytes) : null].filter(
              (p): p is string => Boolean(p),
            );
            const hintPart = o.hint ? visiblePath(o.hint) : null;
            const hasSecondLine = headFacts.length > 0 || verdict !== null || hintPart !== null;
            const itemTip = o.cantOpen
              ? cantOpenReason(o.cantOpenWhy)
              : (friendly(o) ? `${visiblePath(o.label)} · ` : "") + visiblePath(path);
            return (
              <div key={o.ref}>
                <div className="flex items-center gap-1 pr-1">
                  <DropdownMenu.Item
                    data-enter-target
                    onSelect={() => void choose(o.ref)}
                    // A model this version cannot open is not picked: a pick would stop the model
                    // that works and fail. The reason is the sentence its page, the chat header and
                    // its Installed row say, as a tooltip and as the row's description.
                    disabled={o.cantOpen}
                    aria-describedby={o.cantOpen ? `${reasonId}-${i}` : undefined}
                    data-selected={selected ? "true" : undefined}
                    title={itemTip} // title: shows the whole cut-off name
                    className={
                      "flex min-w-0 flex-1 cursor-default items-start gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[disabled]:opacity-60 data-[highlighted]:bg-bg-muted" +
                      (selected ? " bg-accent/8" : "")
                    }
                  >
                    <HardDrive
                      size={14}
                      className={`mt-0.5 shrink-0 ${selected ? "text-accent" : "text-fg-muted"}`}
                      aria-hidden
                    />
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className="flex min-w-0 items-baseline gap-1">
                        <CutName
                          mark="picker"
                          full={fullName}
                          shown={cutName}
                          className={`min-w-0 flex-1 pr-2 ${selected ? "font-medium" : ""}`}
                        />
                        {o.cantOpen && (
                          <span className="shrink-0 text-xs text-fg-muted">· {CANT_OPEN.picker.short}</span>
                        )}
                      </span>
                      {hasSecondLine && (
                        <span
                          data-model-facts
                          className="mt-0.5 flex min-w-0 items-center gap-1 truncate text-xs text-fg-muted"
                        >
                          {headFacts.length > 0 && <span className="shrink-0">{MODEL_MENU.facts(headFacts)}</span>}
                          {verdict !== null && (
                            <>
                              {headFacts.length > 0 && <span aria-hidden>·</span>}
                              <span className="inline-flex shrink-0 items-center gap-1">
                                <FitPip verdict={verdict} silent />
                                <span>{FIT_WORDS[verdict]}</span>
                              </span>
                            </>
                          )}
                          {hintPart !== null && (
                            <>
                              {(headFacts.length > 0 || verdict !== null) && <span aria-hidden>·</span>}
                              <span className="min-w-0 truncate">{hintPart}</span>
                            </>
                          )}
                        </span>
                      )}
                      {!o.cantOpen &&
                        (() => {
                          const measured = measuredSpeedLine(o.measuredSpeed);
                          if (!measured) return null;
                          return (
                            <span
                              data-measured-speed
                              className="mt-0.5 truncate text-xs text-fg-muted"
                              title={measured.stale ? `${measured.text} · ${MODEL_SPEED.stale}` : measured.text} // title: shows the whole cut-off name
                            >
                              {measured.text}
                              {measured.stale && <> · {MODEL_SPEED.stale}</>}
                            </span>
                          );
                        })()}
                    </span>
                    {selected && <Check size={14} className="mt-0.5 shrink-0 text-accent" aria-hidden />}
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
                  <Tip content="Settings for this model">
                    <DropdownMenu.Item
                      onSelect={() => {
                        openingSettings.current = true;
                        openModelSettings(path);
                      }}
                      aria-label={`Settings for this model: ${entryWords(o)}`}
                      className="shrink-0 cursor-default rounded-lg p-1.5 text-fg-muted outline-none data-[highlighted]:bg-bg-muted data-[highlighted]:text-fg"
                    >
                      <Settings2 size={14} aria-hidden />
                    </DropdownMenu.Item>
                  </Tip>
                </div>
                {/* [1.1.0 V5] The loaded model's row unloads it: a menu item of its own under the row,
                    as Load a model on a paired computer is. A button inside the model's item could not
                    be reached with the keyboard (a menu item holds no button), and beside the gear it
                    would cut the row's lines short. */}
                {isLoadedNow(runtime, path) && (
                  <DropdownMenu.Item
                    onSelect={unload}
                    // Typing in the menu does not land here: after "un" the next Enter would unload.
                    textValue=""
                    aria-label={MODEL_MENU.unloadName(entryWords(o))}
                    className="flex cursor-default items-center gap-2 rounded-lg py-1 pr-2 pl-8 text-sm text-fg-muted outline-none data-[highlighted]:bg-bg-muted data-[highlighted]:text-fg"
                  >
                    <PowerOff size={14} className="shrink-0" aria-hidden />
                    {MODEL_MENU.unload}
                  </DropdownMenu.Item>
                )}
              </div>
            );
          })}
          {computerRows.length > 0 && (
            <DropdownMenu.Label data-model-group="computer" className="px-2 pt-2 pb-1 text-xs font-medium text-fg-muted">
              {MODEL_MENU.myComputers}
            </DropdownMenu.Label>
          )}
          {computerRows.map(({ o, i, fullName, cutName }) => {
            const selected = o.ref === activeRef;
            const disabled = Boolean(o.disabledReason);
            const device = o.deviceId ? connectDevices.find((d) => d.id === o.deviceId) : undefined;
            const canLoad = device?.link.state === "connected" ? device.link.canLoad : undefined;
            const hostName = o.computerName ?? device?.name ?? fullName;
            return (
              <div key={o.ref}>
                <Tip content={o.disabledReason ?? fullName}>
                  <DropdownMenu.Item
                    data-enter-target
                    onSelect={() => void choose(o.ref)}
                    disabled={disabled}
                    aria-describedby={disabled ? `${reasonId}-computer-${i}` : undefined}
                    data-selected={selected ? "true" : undefined}
                    className={
                      "flex cursor-default items-start gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[disabled]:opacity-60 data-[highlighted]:bg-bg-muted" +
                      (selected ? " bg-accent/8" : "")
                    }
                  >
                    <Monitor
                      size={14}
                      data-group-icon="computer"
                      className={`mt-0.5 shrink-0 ${selected ? "text-accent" : "text-fg-muted"}`}
                      aria-hidden
                    />
                    <span className="flex min-w-0 flex-1 flex-col">
                      <CutName
                        mark="picker"
                        full={fullName}
                        shown={cutName}
                        className={`min-w-0 ${selected ? "font-medium" : ""}`}
                      />
                      {o.disabledReason && (
                        <span className="mt-0.5 truncate text-xs text-fg-muted">{o.disabledReason}</span>
                      )}
                    </span>
                    {selected && <Check size={14} className="mt-0.5 shrink-0 text-accent" aria-hidden />}
                  </DropdownMenu.Item>
                </Tip>
                {o.disabledReason && (
                  <span id={`${reasonId}-computer-${i}`} className="sr-only">
                    {o.disabledReason}
                  </span>
                )}
                {device && canLoad != null && (
                  <DropdownMenu.Sub>
                    <DropdownMenu.SubTrigger
                      data-remote-load-trigger={device.id}
                      className="flex cursor-default items-center justify-between gap-2 rounded-lg py-1 pr-2 pl-7 text-xs text-fg-muted outline-none data-[highlighted]:bg-bg-muted data-[highlighted]:text-fg data-[state=open]:bg-bg-muted"
                    >
                      <span className="truncate">{CONNECT.loadOnComputer(hostName)}</span>
                      <ChevronRight size={12} className="shrink-0" aria-hidden />
                    </DropdownMenu.SubTrigger>
                    <DropdownMenu.Portal>
                      <DropdownMenu.SubContent
                        sideOffset={4}
                        className="z-50 max-h-72 w-64 overflow-y-auto rounded-xl border border-border bg-surface p-1.5 shadow-pop"
                      >
                        <DropdownMenu.Label className="px-2 py-1 text-xs text-fg-muted">
                          {CONNECT.loadOnComputerTitle(hostName)}
                        </DropdownMenu.Label>
                        {canLoad.length === 0 ? (
                          <DropdownMenu.Item
                            disabled
                            className="rounded-lg px-2.5 py-1.5 text-xs text-fg-muted opacity-70 outline-none"
                          >
                            {CONNECT.loadOnComputerEmpty}
                          </DropdownMenu.Item>
                        ) : (
                          canLoad.map((m) => (
                            <DropdownMenu.Item
                              key={m.key}
                              onSelect={() => {
                                void loadOnComputer(device.id, m.key, hostName);
                              }}
                              className="flex cursor-default items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-xs outline-none data-[highlighted]:bg-bg-muted"
                            >
                              <span className="min-w-0 truncate">{m.name}</span>
                              <span className="shrink-0 tabular-nums text-fg-muted">{m.sizeGb.toFixed(1)} GB</span>
                            </DropdownMenu.Item>
                          ))
                        )}
                      </DropdownMenu.SubContent>
                    </DropdownMenu.Portal>
                  </DropdownMenu.Sub>
                )}
              </div>
            );
          })}
          {networkRows.length > 0 && (
            <DropdownMenu.Label data-model-group="network" className="px-2 pt-2 pb-1 text-xs font-medium text-fg-muted">
              {MODEL_MENU.network}
            </DropdownMenu.Label>
          )}
          {networkRows.map(({ o, fullName, cutName }) => {
            const selected = o.ref === activeRef;
            return (
              <DropdownMenu.Item
                key={o.ref}
                data-enter-target
                onSelect={() => void choose(o.ref)}
                data-selected={selected ? "true" : undefined}
                className={
                  "flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted" +
                  (selected ? " bg-accent/8" : "")
                }
              >
                <Network
                  size={14}
                  data-group-icon="network"
                  className={`shrink-0 ${selected ? "text-accent" : "text-fg-muted"}`}
                  aria-hidden
                />
                <CutName
                  mark="picker"
                  full={fullName}
                  shown={cutName}
                  className={`min-w-0 flex-1 ${selected ? "font-medium" : ""}`}
                />
                {selected && <Check size={14} className="shrink-0 text-accent" aria-hidden />}
              </DropdownMenu.Item>
            );
          })}
          {onlineRows.length > 0 && (
            <DropdownMenu.Label data-model-group="online" className="px-2 pt-2 pb-1 text-xs font-medium text-fg-muted">
              {MODEL_MENU.online}
            </DropdownMenu.Label>
          )}
          {onlineRows.map(({ o, fullName, cutName }) => {
            const selected = o.ref === activeRef;
            return (
              <DropdownMenu.Item
                key={o.ref}
                data-enter-target
                onSelect={() => void choose(o.ref)}
                data-selected={selected ? "true" : undefined}
                className={
                  "flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted" +
                  (selected ? " bg-accent/8" : "")
                }
              >
                <Cloud
                  size={14}
                  data-group-icon="online"
                  className={`shrink-0 ${selected ? "text-accent" : "text-fg-muted"}`}
                  aria-hidden
                />
                <CutName
                  mark="picker"
                  full={fullName}
                  shown={cutName}
                  className={`min-w-0 flex-1 ${selected ? "font-medium" : ""}`}
                />
                {selected && <Check size={14} className="shrink-0 text-accent" aria-hidden />}
              </DropdownMenu.Item>
            );
          })}
          <DropdownMenu.Separator className="my-1 h-px bg-border" />
          <DropdownMenu.Item
            onSelect={() => void openFile()}
            className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
          >
            <FolderOpen size={14} className="shrink-0 text-fg-muted" aria-hidden /> Open a GGUF file…
          </DropdownMenu.Item>
          <DropdownMenu.Item
            onSelect={() => window.dispatchEvent(new Event("app:open-models"))}
            className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
          >
            <Boxes size={14} className="shrink-0 text-fg-muted" aria-hidden /> Find and manage models…
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
