import { useEffect, useId, useState } from "react";
import { DropdownMenu } from "radix-ui";
import { AudioLines, Check, ChevronDown, CircleAlert, Loader2, Plus, RotateCcw, Settings2 } from "lucide-react";
import type { ErrorInfo } from "../../lib/types";
import { kokoroVoiceName } from "../../lib/voiceNames";
import { VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice, voicesUnsure, voiceToUse } from "../../store/voice";
import { IconTile } from "../light/IconTile";
import { COMPOSER_CHIP } from "../studio/styles";
import { ignoreHeldKeys } from "../ui/heldKeys";
import { OPTION, POPUP } from "../ui/styles";
import type { Voice, VoiceChoice, VoiceModel } from "./types";

// The voice picker (0.3.0 Task W2, design 6.4 "Built-in voices"): a chip in the composer's
// toolbar, named with the voice chosen, which opens a menu as the composer's menus in Studio
// are. The person's voices come first, then the model's built-in voices under the model's
// name. With a model that does not clone, the person's voices are listed greyed, with the
// design's sentence saying why. With a model that was never loaded, its voices are not known
// yet: the list says it is getting them and has the backend load the model once
// (`voice_model_prepare`); the person's voices can be picked meanwhile, and a failure is said
// in the list with *Try again*. A model that clones and was never loaded may have no voice of
// its own, so the chip claims none for it: it says its voices are being got while they are
// (the view asks as it shows such a model), and to pick a voice otherwise.
//
// The models differ in their own voices, as the real engine has them, and the picker with them:
// - many named voices (Kokoro): each is listed, the model's default one ticked while none is picked;
// - one voice named "default" (Chatterbox, which clones too): listed as "Default voice", never
//   as the raw word;
// - none, with cloning (Qwen3-TTS): only the person's voices are listed, and there is no
//   default to pick (the model would speak in a voice that changes with every clip); while the
//   person has no voice either, one line says what the model needs;
// - one voice with no name, without cloning (Soprano): there is nothing to pick, so the picker
//   says "One voice" and is not a menu.
//
// *Make a voice from your audio* is at the foot of the list only when `onMakeVoice` is given
// (Voice gives it, Task W3: it opens that dialog); without it the entry is not there at all,
// and the one line for a model with no voices points at no button. Beside it, while the person
// has a voice, *Manage voices* opens their voices (`onManageVoices`, Task W3).

const NO_VOICES: string[] = [];

/** The model Voice speaks with, as listed among the installed ones; `null` when none is. */
export function chosenModel(s: { models: { installed: VoiceModel[] } | null; modelId: string | null }): VoiceModel | null {
  return s.models?.installed.find((m) => m.id === s.modelId) ?? null;
}

/** A built-in voice's name as shown: a model's voice called "default" is "Default voice", and
 *  Kokoro voice codes (`af_heart`) are formatted as friendly names (`Heart · US English, female`). */
export function voiceWords(name: string, family?: string | null): string {
  if (name.trim().toLowerCase() === "default") return VOICE.picker.defaultVoice;
  if (family?.toLowerCase().includes("kokoro")) {
    const pretty = kokoroVoiceName(name);
    if (pretty !== null) return pretty;
  }
  return name;
}

/** Whether `model` has one voice and nothing to pick: no voice to name, and no cloning. */
function oneVoiced(model: VoiceModel | null): boolean {
  return model !== null && !model.clones && model.voices !== null && model.voices.length === 0;
}

/** Whether `model` clones and has no voice of its own: only a voice of the person's will do. */
function needsOwnVoice(model: VoiceModel | null): boolean {
  return model !== null && model.clones && model.voices !== null && model.voices.length === 0;
}

/** The name of the voice Create would use, for the chip; `null` while nothing is chosen that
 *  the model is known to speak with: a model that clones and has no voice of its own, or was
 *  never loaded (it may have none), with none of the person's picked. */
export function voiceName(voice: VoiceChoice, voices: readonly Voice[], model: VoiceModel | null): string | null {
  if (oneVoiced(model)) return VOICE.picker.oneVoice;
  const used = voiceToUse(voice, voices, model);
  if (used.kind === "own") return voices.find((v) => v.id === used.voiceId)?.name ?? null;
  if (needsOwnVoice(model) || voicesUnsure(voice, voices, model)) return null;
  if (used.kind === "builtIn") return voiceWords(used.name, model?.family);
  return model?.defaultVoice != null ? voiceWords(model.defaultVoice, model.family) : VOICE.picker.defaultVoice;
}

/** A menu row's value for a voice. The model's default voice is its row when it has a name,
 *  else the "Default voice" row. */
const OWN = "own:";
const BUILT_IN = "builtIn:";
const DEFAULT = "default";
function valueOf(voice: VoiceChoice, model: VoiceModel | null): string {
  if (voice.kind === "own") return `${OWN}${voice.voiceId}`;
  if (voice.kind === "builtIn") return `${BUILT_IN}${voice.name}`;
  return model?.defaultVoice != null ? `${BUILT_IN}${model.defaultVoice}` : DEFAULT;
}
function choiceOf(value: string): VoiceChoice {
  if (value.startsWith(OWN)) return { kind: "own", voiceId: value.slice(OWN.length) };
  if (value.startsWith(BUILT_IN)) return { kind: "builtIn", name: value.slice(BUILT_IN.length) };
  return { kind: "default" };
}

/** A group's heading in the menu. */
const HEADING = "px-2.5 pt-2 pb-1 text-xs font-medium text-fg-muted";

/** One voice in the menu, ticked when chosen; greyed when the model cannot use it. */
function VoiceRow(props: { value: string; name: string; disabled?: boolean }) {
  return (
    <DropdownMenu.RadioItem value={props.value} disabled={props.disabled} className={`${OPTION} data-[disabled]:opacity-60`}>
      <span className="min-w-0 truncate">{props.name}</span>
      <DropdownMenu.ItemIndicator className="ml-auto shrink-0">
        <Check className="size-4 text-accent" aria-hidden />
      </DropdownMenu.ItemIndicator>
    </DropdownMenu.RadioItem>
  );
}

/** The voice picker. `onMakeVoice` opens the dialog that makes a voice from audio, and
 *  `onManageVoices` the person's voices; without one, the list has no such entry. */
export function VoicePicker(props: { onMakeVoice?: () => void; onManageVoices?: () => void }) {
  const voices = useVoice((s) => s.voices);
  const voice = useVoice((s) => s.voice);
  const model = useVoice(chosenModel);
  const gettingVoices = useVoice((s) => s.gettingVoices);
  const setVoice = useVoice((s) => s.setVoice);
  const yoursId = useId();
  const modelsId = useId();
  const [open, setOpen] = useState(false);
  // Why the model's voices could not be got, for the model it was asked of; and each ask.
  const [failed, setFailed] = useState<{ modelId: string; error: ErrorInfo } | null>(null);
  const [asks, setAsks] = useState(0);

  const modelId = model?.id ?? null;
  const unknown = model !== null && model.voices === null;
  // A model whose voices are not known yet is loaded once, while the list is open.
  useEffect(() => {
    if (!open || modelId === null || !unknown) return;
    let alive = true;
    useVoice
      .getState()
      .prepareModel(modelId)
      .catch((e: unknown) => {
        if (alive) setFailed({ modelId, error: toErrorInfo(e) });
      });
    return () => {
      alive = false;
    };
  }, [open, modelId, unknown, asks]);

  const name = voiceName(voice, voices, model);

  // One voice, and nothing to pick: not a menu.
  if (oneVoiced(model)) {
    return (
      <span
        data-voice-picker
        className="inline-flex h-8 min-w-0 shrink-0 items-center gap-1.5 rounded-full border border-border px-2.5 text-sm text-fg-muted"
      >
        <AudioLines size={14} aria-hidden className="shrink-0" />
        <span className="sr-only">{VOICE.picker.chip("")}</span>
        {VOICE.picker.oneVoice}
      </span>
    );
  }

  // The row ticked is the voice Create would use (a built-in voice the model does not have is
  // not it).
  const value = valueOf(voiceToUse(voice, voices, model), model);
  const pick = (v: string) => setVoice(choiceOf(v));
  const clones = model?.clones ?? false;
  const builtIn = model?.voices ?? NO_VOICES;
  const error = unknown && failed?.modelId === modelId ? failed.error : null;
  // The model's own group: while its voices are got, and when it has any.
  const modelsGroup = model !== null && (unknown || builtIn.length > 0);
  // A model that clones and has no voice of its own, and a person with none either.
  const nothingToPick = needsOwnVoice(model) && voices.length === 0;
  // The voices of a cloning model never loaded, on their way: the chip says so.
  const getting = modelId !== null && gettingVoices.includes(modelId) && voicesUnsure(voice, voices, model);
  // What the chip says with no voice chosen: that the model's are being got; else to pick one,
  // unless there is none to pick.
  const unchosen = getting ? VOICE.picker.gettingShort : nothingToPick ? VOICE.picker.none : VOICE.picker.pick;

  return (
    <DropdownMenu.Root
      open={open}
      onOpenChange={(now) => {
        // Each opening asks afresh.
        if (now) setFailed(null);
        setOpen(now);
      }}
    >
      <DropdownMenu.Trigger
        aria-label={name !== null ? VOICE.picker.chip(name) : unchosen}
        data-voice-picker
        className={COMPOSER_CHIP}
      >
        {getting ? (
          <Loader2 size={14} aria-hidden className="shrink-0 animate-spin text-fg-muted" />
        ) : (
          <AudioLines size={14} aria-hidden className={name !== null ? "shrink-0 text-accent" : "shrink-0 text-fg-muted"} />
        )}
        <span className={name !== null ? "max-w-[11rem] min-w-0 truncate font-medium" : "min-w-0 truncate text-fg-muted"}>
          {name ?? unchosen}
        </span>
        <ChevronDown size={14} aria-hidden className="shrink-0 text-fg-muted" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="top"
          align="start"
          sideOffset={8}
          collisionPadding={8}
          // The Enter that chose a row can still be held as its dialog opens on a button.
          onCloseAutoFocus={ignoreHeldKeys}
          className={`${POPUP} max-h-[min(24rem,var(--radix-dropdown-menu-content-available-height))] w-64 max-w-[calc(100vw-1rem)] overflow-y-auto`}
        >
          {voices.length > 0 && (
            <DropdownMenu.RadioGroup aria-labelledby={yoursId} value={value} onValueChange={pick}>
              <DropdownMenu.Label id={yoursId} className={HEADING}>
                {VOICE.picker.yours}
              </DropdownMenu.Label>
              {!clones && <p className="px-2.5 pb-1.5 text-xs text-fg-muted">{VOICE.picker.cantUseYours}</p>}
              {voices.map((v) => (
                <VoiceRow key={v.id} value={`${OWN}${v.id}`} name={v.name} disabled={!clones} />
              ))}
            </DropdownMenu.RadioGroup>
          )}
          {model && modelsGroup && (
            <DropdownMenu.RadioGroup
              aria-labelledby={modelsId}
              value={value}
              onValueChange={pick}
              // Under the person's voices, a hairline apart.
              className={voices.length > 0 ? "mt-1 border-t border-border pt-1" : undefined}
            >
              <DropdownMenu.Label id={modelsId} className={`${HEADING} truncate`}>
                {model.name}
              </DropdownMenu.Label>
              {unknown && !error && (
                <p role="status" className="flex items-center gap-2 px-2.5 py-1.5 text-sm text-fg-muted">
                  <Loader2 size={14} aria-hidden className="shrink-0 animate-spin" />
                  {VOICE.picker.getting}
                </p>
              )}
              {error && (
                <>
                  <div role="alert" className="mx-1 mb-1 flex items-start gap-2.5 p-1.5">
                    <IconTile icon={CircleAlert} size="sm" tone="danger" />
                    <div className="flex min-w-0 flex-col gap-0.5">
                      <p className="text-sm font-medium break-words">{error.message}</p>
                      {error.nextStep && <p className="text-xs break-words text-fg-muted">{error.nextStep}</p>}
                    </div>
                  </div>
                  <DropdownMenu.Item
                    className={OPTION}
                    onSelect={(e) => {
                      // The list stays open: the voices come into it.
                      e.preventDefault();
                      setFailed(null);
                      setAsks((n) => n + 1);
                    }}
                  >
                    <RotateCcw size={14} aria-hidden className="text-fg-muted" />
                    {VOICE.picker.tryAgain}
                  </DropdownMenu.Item>
                </>
              )}
              {/* The model's default voice, when it is none of those it names. */}
              {builtIn.length > 0 && model.defaultVoice === null && <VoiceRow value={DEFAULT} name={VOICE.picker.defaultVoice} />}
              {builtIn.map((v) => (
                <VoiceRow key={v} value={`${BUILT_IN}${v}`} name={voiceWords(v, model.family)} />
              ))}
            </DropdownMenu.RadioGroup>
          )}
          {nothingToPick && (
            <p className="px-2.5 py-2 text-sm text-fg-muted">
              {props.onMakeVoice ? VOICE.picker.noVoices : VOICE.picker.noVoicesYet}
            </p>
          )}
          {(props.onMakeVoice || (props.onManageVoices && voices.length > 0)) && (
            <div className="sticky -bottom-1 -mx-1 mt-1 -mb-1 border-t border-border bg-surface p-1">
              {props.onMakeVoice && (
                <DropdownMenu.Item className={OPTION} onSelect={props.onMakeVoice}>
                  <Plus size={14} aria-hidden className="text-accent" />
                  {VOICE.picker.make}
                </DropdownMenu.Item>
              )}
              {props.onManageVoices && voices.length > 0 && (
                <DropdownMenu.Item className={OPTION} onSelect={props.onManageVoices}>
                  <Settings2 size={14} aria-hidden className="text-fg-muted" />
                  {VOICE.picker.manage}
                </DropdownMenu.Item>
              )}
            </div>
          )}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
