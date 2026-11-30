import { useEffect, useId, useState } from "react";
import { DropdownMenu } from "radix-ui";
import { AudioLines, Check, ChevronDown, CircleAlert, Loader2, Plus, RotateCcw } from "lucide-react";
import type { ErrorInfo } from "../../lib/types";
import { VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";
import { COMPOSER_CHIP } from "../studio/styles";
import { OPTION, POPUP } from "../ui/styles";
import type { Voice, VoiceChoice, VoiceModel } from "./types";

// The voice picker (0.3.0 Task W2, design 6.4 "Built-in voices"): a chip in the composer's
// toolbar, named with the voice chosen, which opens a menu as the composer's menus in Studio
// are. The person's voices come first, then the model's built-in voices under the model's
// name. With a model that does not clone, the person's voices are listed greyed, with the
// design's sentence saying why. With a model that was never loaded, its voices are not known
// yet: the list says it is getting them and has the backend load the model once
// (`voice_model_prepare`); the person's voices can be picked meanwhile, and a failure is said
// in the list with *Try again*. A model with no voice to name offers "The model's own voice".
// *Make a voice from your audio* is at the foot of the list only when `onMakeVoice` is given:
// Task W3, which builds that dialog, passes it; until then the entry is not there at all.

const NO_VOICES: string[] = [];

/** The model Voice speaks with, as listed among the installed ones; `null` when none is. */
export function chosenModel(s: { models: { installed: VoiceModel[] } | null; modelId: string | null }): VoiceModel | null {
  return s.models?.installed.find((m) => m.id === s.modelId) ?? null;
}

/** The name of the voice chosen: one of the person's, one of the model's, or the voice the
 *  model speaks with when none is named. */
export function voiceName(voice: VoiceChoice, voices: Voice[], model: VoiceModel | null): string {
  if (voice.kind === "builtIn") return voice.name;
  const own = voice.kind === "own" ? voices.find((v) => v.id === voice.voiceId) : undefined;
  return own?.name ?? model?.defaultVoice ?? VOICE.picker.modelsOwn;
}

/** A menu row's value for a voice. The model's own voice is its default voice's row when that
 *  has a name, else the row of its own. */
const OWN = "own:";
const BUILT_IN = "builtIn:";
const MODELS_OWN = "default";
function valueOf(voice: VoiceChoice, model: VoiceModel | null): string {
  if (voice.kind === "own") return `${OWN}${voice.voiceId}`;
  if (voice.kind === "builtIn") return `${BUILT_IN}${voice.name}`;
  return model?.defaultVoice != null ? `${BUILT_IN}${model.defaultVoice}` : MODELS_OWN;
}
function choiceOf(value: string): VoiceChoice {
  if (value.startsWith(OWN)) return { kind: "own", voiceId: value.slice(OWN.length) };
  if (value.startsWith(BUILT_IN)) return { kind: "builtIn", name: value.slice(BUILT_IN.length) };
  return { kind: "default" };
}

/** A group's heading in the menu. */
const HEADING = "px-2.5 pt-2 pb-1 text-xs font-medium text-fg-muted";

/** One voice in the menu, ticked when chosen. */
function VoiceRow(props: { value: string; name: string; disabled?: boolean }) {
  return (
    <DropdownMenu.RadioItem value={props.value} disabled={props.disabled} className={OPTION}>
      <span className="min-w-0 truncate">{props.name}</span>
      <DropdownMenu.ItemIndicator className="ml-auto shrink-0">
        <Check className="size-4 text-accent" aria-hidden />
      </DropdownMenu.ItemIndicator>
    </DropdownMenu.RadioItem>
  );
}

/** The voice picker. `onMakeVoice` opens the dialog that makes a voice from audio; without it
 *  the list has no such entry. */
export function VoicePicker(props: { onMakeVoice?: () => void }) {
  const voices = useVoice((s) => s.voices);
  const voice = useVoice((s) => s.voice);
  const model = useVoice(chosenModel);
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
  const value = valueOf(voice, model);
  const pick = (v: string) => setVoice(choiceOf(v));
  const clones = model?.clones ?? false;
  const builtIn = model?.voices ?? NO_VOICES;
  const error = unknown && failed?.modelId === modelId ? failed.error : null;

  return (
    <DropdownMenu.Root
      open={open}
      onOpenChange={(now) => {
        // Each opening asks afresh.
        if (now) setFailed(null);
        setOpen(now);
      }}
    >
      <DropdownMenu.Trigger aria-label={VOICE.picker.chip(name)} data-voice-picker className={COMPOSER_CHIP}>
        <AudioLines size={14} aria-hidden className="shrink-0 text-accent" />
        <span className="max-w-[11rem] min-w-0 truncate font-medium">{name}</span>
        <ChevronDown size={14} aria-hidden className="shrink-0 text-fg-muted" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="top"
          align="start"
          sideOffset={8}
          collisionPadding={8}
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
          {model && (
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
                  <div role="alert" className="mx-1 mb-1 flex gap-2 rounded-lg border border-danger/25 bg-danger/[0.06] p-2.5">
                    <CircleAlert size={15} aria-hidden className="mt-0.5 shrink-0 text-danger" />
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
              {/* A model with no voice to name, or whose own voice is none of those it names. */}
              {!unknown && model.defaultVoice === null && <VoiceRow value={MODELS_OWN} name={VOICE.picker.modelsOwn} />}
              {builtIn.map((v) => (
                <VoiceRow key={v} value={`${BUILT_IN}${v}`} name={v} />
              ))}
            </DropdownMenu.RadioGroup>
          )}
          {props.onMakeVoice && (
            <div className="sticky -bottom-1 -mx-1 mt-1 -mb-1 border-t border-border bg-surface p-1">
              <DropdownMenu.Item className={OPTION} onSelect={props.onMakeVoice}>
                <Plus size={14} aria-hidden className="text-accent" />
                {VOICE.picker.make}
              </DropdownMenu.Item>
            </div>
          )}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
