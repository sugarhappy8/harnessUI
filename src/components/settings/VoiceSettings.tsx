import { useEffect, useId, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Cpu, Plus } from "lucide-react";
import * as ipc from "../../lib/ipc";
import {
  VOICE_MIC_EVENT,
  VOICE_MIC_STORAGE_KEY,
  listMicrophones,
  loadVoiceMicId,
  saveVoiceMicId,
  sortMicrophones,
  type MicrophoneDevice,
} from "../../lib/dictate/devices";
import type { DeviceDto, ErrorInfo } from "../../lib/types";
import { DISK_WORDS, VOICE_SETTINGS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useConnect } from "../../store/connect";
import { processorNote, useVoice, voiceProblem, voiceToUse } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { visiblePath } from "../FolderChip";
import { ChipGroup } from "../ui/ChipGroup";
import { RadioField } from "../ui/RadioField";
import { SelectField } from "../ui/SelectField";
import { SwitchField } from "../ui/SwitchField";
import { AdvancedFold, SettingsCard } from "./SettingsPage";
import { modelDoes } from "../voice/ModelSheet";
import type { TalkPausePref, Voice, VoiceChoice, VoiceModel, VoicePrefs, VoicePrefsPatch } from "../voice/types";
import { VoiceFolderWarning } from "../voice/VoiceFolderWarning";
import { voiceWords } from "../voice/VoicePicker";
import { VoicesList } from "../voice/VoicesList";

// Settings → Voice (0.3.0 Task W4, design 6.7), the page after Studio: the default voice model
// and voice (what reading aloud in a chat speaks with, and what Voice starts on); *Read replies
// aloud* (off) and the read-aloud speed (playback only); *Keep the voice engine loaded* and *Run
// voice on*, with the line that says why Voice runs on the processor while it does (design 6.2);
// the folder Voice keeps clips and voices in; and the person's voices, with *Manage voices* (Task
// W3's list, here) and *Make a voice from your audio* (in Voice). Opening the page reads what is
// saved (the store's `reread`) and sends nothing; each change sends one patch through
// `voice_set_prefs`, and a refusal is said beside its control, which keeps what is saved. Under
// *Talk* (0.5.0 A8.2): *How long a pause ends my turn*, Short, Normal or Long, which Talk reads
// each time it starts listening (store/talk.ts).

const BUTTON = "raised rounded-lg px-3 py-1.5 text-sm disabled:opacity-60";
const HELP = "text-xs text-fg-muted";

/** The read-aloud speeds offered (design 6.7: 0.75× to 1.5×). */
const SPEEDS = [0.75, 1, 1.25, 1.5] as const;
/** How long the engine stays loaded after it was last used, in minutes (0 to 60; 0 = until the
 *  app quits, offered last). */
const KEEP_LOADED = [1, 5, 10, 15, 30, 60, 0] as const;

/** The pauses *How long a pause ends my turn* offers (0.5.0 A8.2), in the order they are shown. */
const TALK_PAUSES: readonly { value: TalkPausePref; label: string }[] = [
  { value: "short", label: VOICE_SETTINGS.talkPauseShort },
  { value: "normal", label: VOICE_SETTINGS.talkPauseNormal },
  { value: "long", label: VOICE_SETTINGS.talkPauseLong },
];

/** The control a change came from, so its refusal is said beside it. */
type Field = "model" | "voice" | "readAloud" | "readOn" | "speed" | "keepLoaded" | "runOn" | "folder" | "talkPause";

/** A select row's value for a voice, as the voice picker has them: the model's default voice is
 *  its own row when it has a name, else the "Default voice" row. */
const OWN = "own:";
const BUILT_IN = "builtIn:";
const DEFAULT = "default";
function valueOf(voice: VoiceChoice, model: VoiceModel): string {
  if (voice.kind === "own") return `${OWN}${voice.voiceId}`;
  if (voice.kind === "builtIn") return `${BUILT_IN}${voice.name}`;
  return model.defaultVoice != null ? `${BUILT_IN}${model.defaultVoice}` : DEFAULT;
}
function choiceOf(value: string): VoiceChoice {
  if (value.startsWith(OWN)) return { kind: "own", voiceId: value.slice(OWN.length) };
  if (value.startsWith(BUILT_IN)) return { kind: "builtIn", name: value.slice(BUILT_IN.length) };
  return { kind: "default" };
}

/** The voices `model` can be given as the default: the person's (when it clones), then its own
 *  (a "Default voice" row first when its default voice has no name among them, or while they are
 *  not known: a model never loaded). */
function voiceOptions(model: VoiceModel, voices: readonly Voice[]): { value: string; label: string }[] {
  const own = model.clones ? voices.map((v) => ({ value: `${OWN}${v.id}`, label: v.name })) : [];
  const builtIn = model.voices ?? [];
  const named = builtIn.map((v) => ({ value: `${BUILT_IN}${v}`, label: voiceWords(v, model.family) }));
  const unnamedDefault =
    model.voices === null || (builtIn.length > 0 && model.defaultVoice === null)
      ? [{ value: DEFAULT, label: VOICE_SETTINGS.voice }]
      : [];
  return [...own, ...unnamedDefault, ...named];
}

/** The default voice once `model` is the default model: a built-in voice it is not known to
 *  have, or a voice of the person's when it does not clone, gives way to its default voice. */
function voiceForModel(voice: VoiceChoice, model: VoiceModel): VoiceChoice {
  if (voice.kind === "builtIn" && !model.voices?.includes(voice.name)) return { kind: "default" };
  if (voice.kind === "own" && !model.clones) return { kind: "default" };
  return voice;
}

/** Why a change was refused, in the backend's words, beside its control. */
function Refusal(props: { error: ErrorInfo | null }) {
  if (props.error === null) return null;
  const { message, nextStep } = props.error;
  return (
    <p role="alert" className="mt-1 text-xs text-danger">
      {nextStep ? `${message} ${nextStep}` : message}
    </p>
  );
}

export function VoiceSettings() {
  const prefs = useVoice((s) => s.prefs);
  const models = useVoice((s) => s.models);
  const voices = useVoice((s) => s.voices);
  const engine = useVoice((s) => s.engine);
  const pairedDevices = useConnect((s) => s.status?.devices);
  const readOnComputers = (pairedDevices ?? []).filter((d) => d.iUseTheirs);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [refused, setRefused] = useState<{ field: Field; error: ErrorInfo } | null>(null);
  const [folderChanged, setFolderChanged] = useState(false);
  // Where the keyboard goes once Use the default folder, which then goes, has worked (Task WW3, R3-18).
  const changeButton = useRef<HTMLButtonElement>(null);

  // What is saved: the voices, preferences, engine and models. Outside the app there is nothing
  // to read.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    let alive = true;
    useVoice
      .getState()
      .reread()
      .catch((e: unknown) => alive && setError(toErrorInfo(e)));
    return () => {
      alive = false;
    };
  }, []);

  /** Sends `patch`, the one change of `field`; a refusal is said beside it. */
  async function change(field: Field, patch: VoicePrefsPatch): Promise<boolean> {
    setRefused(null);
    try {
      await useVoice.getState().setPrefs(patch);
      return true;
    } catch (e) {
      setRefused({ field, error: toErrorInfo(e) });
      return false;
    }
  }
  const refusal = (field: Field) => (refused?.field === field ? refused.error : null);

  async function changeFolder(folder: string | null): Promise<boolean> {
    setFolderChanged(false);
    const changed = await change("folder", { folder });
    if (changed) setFolderChanged(true);
    return changed;
  }

  async function backToDefaultFolder() {
    if (await changeFolder(null)) changeButton.current?.focus();
  }

  async function pickFolder() {
    setRefused(null);
    try {
      const folder = await openDialog({ directory: true, multiple: false });
      if (typeof folder === "string") await changeFolder(folder);
    } catch (e) {
      setRefused({ field: "folder", error: toErrorInfo(e) });
    }
  }

  const note = processorNote(engine);

  return (
    <div className="space-y-6 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {prefs && (
        <>
          {models && (
            <ModelAndVoice
              prefs={prefs}
              installed={models.installed}
              voices={voices}
              refusal={refusal}
              onChange={(field, patch) => void change(field, patch)}
            />
          )}
          <SettingsCard headingId="voice-reading" title={VOICE_SETTINGS.reading}>
            <div>
              <SwitchField
                label={VOICE_SETTINGS.readAloud}
                description={VOICE_SETTINGS.readAloudHelp}
                checked={prefs.readAloud}
                onChange={(on) => void change("readAloud", { readAloud: on })}
              />
              <Refusal error={refusal("readAloud")} />
            </div>
            {(readOnComputers.length > 0 || prefs.readOn !== null) && (
              <ReadOnField
                value={prefs.readOn}
                computers={readOnComputers}
                error={refusal("readOn")}
                onChange={(readOn) => void change("readOn", { readOn })}
              />
            )}
            <Speed value={prefs.readSpeed} error={refusal("speed")} onChange={(v) => void change("speed", { readSpeed: v })} />
          </SettingsCard>
          <SettingsCard headingId="voice-talk" title={VOICE_SETTINGS.talk}>
            <TalkPauseField
              value={prefs.talkPause}
              error={refusal("talkPause")}
              onChange={(talkPause) => void change("talkPause", { talkPause })}
            />
            <MicrophoneField />
          </SettingsCard>
          <SettingsCard headingId="voice-engine" title={VOICE_SETTINGS.engine}>
            <div>
              <RadioField<"auto" | "processor">
                label={VOICE_SETTINGS.runOn}
                value={prefs.runOn}
                onChange={(runOn) => void change("runOn", { runOn })}
                options={(["auto", "processor"] as const).map((runOn) => ({
                  value: runOn,
                  label: VOICE_SETTINGS.runOnChoice[runOn],
                  description: VOICE_SETTINGS.runOnHelp[runOn],
                }))}
              />
              <Refusal error={refusal("runOn")} />
            </div>
            {note !== null && (
              <p role="status" data-processor-note className="flex items-start gap-1.5 text-meta">
                <Cpu size={13} aria-hidden className="mt-0.5 shrink-0" />
                <span className="min-w-0">{note}</span>
              </p>
            )}
            <AdvancedFold>
              <KeepLoaded
                value={prefs.keepLoadedMinutes}
                error={refusal("keepLoaded")}
                onChange={(v) => void change("keepLoaded", { keepLoadedMinutes: v })}
              />
            </AdvancedFold>
          </SettingsCard>
          <SettingsCard headingId="voice-folder" title={VOICE_SETTINGS.folder}>
            <VoiceFolderWarning />
            <p className="break-words">
              {VOICE_SETTINGS.folderIntro}{" "}
              <span className="font-medium">{prefs.folder !== null ? visiblePath(prefs.folder) : VOICE_SETTINGS.defaultFolder}</span>
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <button ref={changeButton} type="button" className={BUTTON} onClick={() => void pickFolder()}>
                {VOICE_SETTINGS.changeFolder}
              </button>
              {prefs.folder !== null && (
                <button type="button" className={BUTTON} onClick={() => void backToDefaultFolder()}>
                  {VOICE_SETTINGS.useDefault}
                </button>
              )}
              <button
                type="button"
                className="text-xs text-fg-muted underline hover:text-fg"
                onClick={() => window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "disk" }))}
              >
                {DISK_WORDS.seeAll}
              </button>
            </div>
            {/* Said as the folder changes; always here, so it is a live region before the words come. */}
            <div aria-live="polite">{folderChanged && <p className={HELP}>{VOICE_SETTINGS.folderChanged}</p>}</div>
            <Refusal error={refusal("folder")} />
          </SettingsCard>
        </>
      )}
      <YourVoices voices={voices} />
    </div>
  );
}

/** The default voice model and the default voice. With no model installed: says so, with *Get
 *  models* (Voice opens there; Settings closes as it does). */
function ModelAndVoice(props: {
  prefs: VoicePrefs;
  installed: VoiceModel[];
  voices: Voice[];
  refusal: (field: Field) => ErrorInfo | null;
  onChange: (field: Field, patch: VoicePrefsPatch) => void;
}) {
  const { prefs, installed, voices } = props;
  const model = installed.find((m) => m.id === prefs.defaultModelId) ?? null;
  return (
    <SettingsCard
      headingId="voice-defaults"
      title={VOICE_SETTINGS.defaults}
      description={VOICE_SETTINGS.defaultsHelp}
    >
      {installed.length === 0 ? (
        <div className="flex flex-wrap items-center gap-2">
          <span>{VOICE_SETTINGS.noModel}</span>
          <button
            type="button"
            className={BUTTON}
            onClick={() => window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }))}
          >
            {VOICE_SETTINGS.getModels}
          </button>
        </div>
      ) : (
        <>
          <div className="max-w-sm">
            <SelectField
              label={VOICE_SETTINGS.model}
              value={model?.id ?? null}
              placeholder={VOICE_SETTINGS.pickModel}
              options={installed.map((m) => ({ value: m.id, label: m.name }))}
              onChange={(id) => {
                const next = installed.find((m) => m.id === id);
                if (!next) return;
                const voice = voiceForModel(prefs.defaultVoice, next);
                // One change: the model, and the voice with it when the new model cannot use it.
                props.onChange("model", voice === prefs.defaultVoice ? { defaultModelId: id } : { defaultModelId: id, defaultVoice: voice });
              }}
            />
            {model && <p className={`mt-1 ${HELP}`}>{modelDoes(model)}</p>}
            <Refusal error={props.refusal("model")} />
          </div>
          {model && (
            <DefaultVoice
              voice={prefs.defaultVoice}
              model={model}
              voices={voices}
              error={props.refusal("voice")}
              onChange={(defaultVoice) => props.onChange("voice", { defaultVoice })}
            />
          )}
        </>
      )}
    </SettingsCard>
  );
}

/** The default voice for `model`: a list of the voices it can use; "One voice" for a model with
 *  nothing to pick; what it needs, for a model that clones and has no voice of its own while the
 *  person has made none. */
function DefaultVoice(props: {
  voice: VoiceChoice;
  model: VoiceModel;
  voices: Voice[];
  error: ErrorInfo | null;
  onChange: (voice: VoiceChoice) => void;
}) {
  const { voice, model, voices } = props;
  const labelId = useId();
  const options = voiceOptions(model, voices);
  const oneVoice = !model.clones && model.voices !== null && model.voices.length === 0;
  const value = valueOf(voiceToUse(voice, voices, model), model);
  const problem = voiceProblem(voice, voices, model);
  if (oneVoice || options.length === 0) {
    return (
      <div className="flex flex-col gap-1">
        <span id={labelId} className="text-xs text-fg-muted">
          {VOICE_SETTINGS.voice}
        </span>
        <p aria-labelledby={labelId} className={oneVoice ? undefined : "text-fg-muted"}>
          {oneVoice ? VOICE_SETTINGS.oneVoice : VOICE_SETTINGS.noVoicesYet}
        </p>
      </div>
    );
  }
  return (
    <div className="max-w-sm">
      <SelectField
        label={VOICE_SETTINGS.voice}
        value={options.some((o) => o.value === value) ? value : null}
        placeholder={VOICE_SETTINGS.pickVoice}
        options={options}
        onChange={(v) => props.onChange(choiceOf(v))}
      />
      {problem !== null && (
        <p className="mt-1 text-xs text-fg-muted">
          {problem === "notCloning" ? VOICE_SETTINGS.notCloning : VOICE_SETTINGS.pickVoiceFirst}
        </p>
      )}
      <Refusal error={props.error} />
    </div>
  );
}

const THIS_COMPUTER = "this";

/** *Read aloud on* (0.7.0 CN3): this computer, or a paired computer this one uses. */
function ReadOnField(props: {
  value: string | null;
  computers: readonly DeviceDto[];
  error: ErrorInfo | null;
  onChange: (computerId: string | null) => void;
}) {
  const options = [
    { value: THIS_COMPUTER, label: VOICE_SETTINGS.thisComputer },
    ...props.computers.map((c) => ({ value: c.id, label: c.name })),
  ];
  if (props.value !== null && !options.some((o) => o.value === props.value)) {
    options.push({ value: props.value, label: `${props.value.slice(0, 8)}…` });
  }
  return (
    <div className="max-w-sm">
      <SelectField
        label={VOICE_SETTINGS.readOn}
        value={props.value ?? THIS_COMPUTER}
        options={options}
        onChange={(v) => props.onChange(v === THIS_COMPUTER ? null : v)}
      />
      <p className={`mt-1 ${HELP}`}>{VOICE_SETTINGS.readOnHelp}</p>
      <Refusal error={props.error} />
    </div>
  );
}

/** The read-aloud speed, as chips; a saved speed that is none of them is offered too. */
function Speed(props: { value: number; error: ErrorInfo | null; onChange: (v: number) => void }) {
  const labelId = useId();
  const speeds = SPEEDS.includes(props.value as (typeof SPEEDS)[number])
    ? [...SPEEDS]
    : [...SPEEDS, props.value].sort((a, b) => a - b);
  return (
    <div>
      <p id={labelId} className="mb-1.5">
        {VOICE_SETTINGS.speed}
      </p>
      <ChipGroup
        label={VOICE_SETTINGS.speed}
        look="tabs"
        labelledBy={labelId}
        value={String(props.value)}
        options={speeds.map((s) => ({ value: String(s), label: VOICE_SETTINGS.times(s) }))}
        onChange={(v) => props.onChange(Number(v))}
      />
      <p className={`mt-1 ${HELP}`}>{VOICE_SETTINGS.speedHelp}</p>
      <Refusal error={props.error} />
    </div>
  );
}

/** *How long a pause ends my turn* in Talk (0.5.0 A8.2): Short, Normal or Long, as radios, the
 *  way *Run voice on* is. Talk reads it each time it starts listening, so a change is used the next
 *  time, not by a Talk already listening. */
function TalkPauseField(props: { value: TalkPausePref; error: ErrorInfo | null; onChange: (v: TalkPausePref) => void }) {
  const labelId = useId();
  const hintId = useId();
  return (
    <div aria-describedby={hintId} className="space-y-1.5">
      <p id={labelId} className="font-medium">
        {VOICE_SETTINGS.talkPause}
      </p>
      <ChipGroup
        label={VOICE_SETTINGS.talkPause}
        look="tabs"
        labelledBy={labelId}
        size="md"
        value={props.value}
        options={TALK_PAUSES}
        onChange={props.onChange}
      />
      <p id={hintId} className={HELP}>
        {VOICE_SETTINGS.talkPauseHint}
      </p>
      <Refusal error={props.error} />
    </div>
  );
}

const AUTO_MIC_VALUE = "__auto__";

/** Microphone selector shared by Talk and Dictate, persisted locally without calling voice_set_prefs. */
function MicrophoneField() {
  const [microphones, setMicrophones] = useState<MicrophoneDevice[]>([]);
  const [selectedMicId, setSelectedMicId] = useState<string | null>(() => loadVoiceMicId());

  useEffect(() => {
    let alive = true;
    const refreshMics = () => {
      void listMicrophones().then((list) => {
        if (alive) setMicrophones(list);
      });
    };
    refreshMics();
    const onMicChanged = (e: Event) => {
      const detail = (e as CustomEvent<string | null>).detail;
      setSelectedMicId(detail ?? loadVoiceMicId());
    };
    const onStorage = (e: StorageEvent) => {
      if (e.key === VOICE_MIC_STORAGE_KEY || e.key === null) {
        setSelectedMicId(loadVoiceMicId());
      }
    };
    window.addEventListener(VOICE_MIC_EVENT, onMicChanged);
    window.addEventListener("storage", onStorage);
    const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
    media?.addEventListener?.("devicechange", refreshMics);
    return () => {
      alive = false;
      window.removeEventListener(VOICE_MIC_EVENT, onMicChanged);
      window.removeEventListener("storage", onStorage);
      media?.removeEventListener?.("devicechange", refreshMics);
    };
  }, []);

  const sorted = sortMicrophones(microphones);
  const options = [
    { value: AUTO_MIC_VALUE, label: VOICE_SETTINGS.microphoneAuto },
    ...sorted.map((mic) => ({
      value: mic.deviceId,
      label: mic.isLoopback ? `${mic.label} (${VOICE_SETTINGS.microphoneSystemAudio})` : mic.label,
    })),
  ];
  if (selectedMicId && !options.some((o) => o.value === selectedMicId)) {
    options.push({
      value: selectedMicId,
      label: `${selectedMicId.slice(0, 12)}… (${VOICE_SETTINGS.microphoneDisconnected})`,
    });
  }

  return (
    <div className="max-w-sm">
      <SelectField
        label={VOICE_SETTINGS.microphone}
        value={selectedMicId ?? AUTO_MIC_VALUE}
        options={options}
        onChange={(value) => {
          const next = value === AUTO_MIC_VALUE ? null : value;
          setSelectedMicId(next);
          saveVoiceMicId(next);
        }}
      />
      <p className={`mt-1 ${HELP}`}>{VOICE_SETTINGS.microphoneHelp}</p>
    </div>
  );
}

/** How long the engine stays loaded after it was last used; a saved time that is none of those
 *  offered is offered too. */
function KeepLoaded(props: { value: number; error: ErrorInfo | null; onChange: (v: number) => void }) {
  const offered: number[] = KEEP_LOADED.includes(props.value as (typeof KEEP_LOADED)[number])
    ? [...KEEP_LOADED]
    : [...KEEP_LOADED.filter((m) => m !== 0), props.value].sort((a, b) => a - b).concat(0);
  return (
    <div className="max-w-sm">
      <SelectField
        label={VOICE_SETTINGS.keepLoaded}
        value={String(props.value)}
        options={offered.map((m) => ({ value: String(m), label: VOICE_SETTINGS.minutes(m) }))}
        onChange={(v) => props.onChange(Number(v))}
      />
      <p className={`mt-1 ${HELP}`}>{VOICE_SETTINGS.keepLoadedHelp}</p>
      <Refusal error={props.error} />
    </div>
  );
}

/** The person's voices: how many, *Manage voices* (their list, here) and *Make a voice from your
 *  audio* (Voice opens on it; Settings closes as it does). */
function YourVoices(props: { voices: Voice[] }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const count = props.voices.length;
  return (
    <SettingsCard headingId="voice-yours" title={VOICE_SETTINGS.yours}>
      <div className="flex flex-wrap items-center gap-2">
        <span>{VOICE_SETTINGS.count(count)}</span>
        {count > 0 && (
          <button type="button" className={BUTTON} aria-expanded={open} aria-controls={listId} onClick={() => setOpen((o) => !o)}>
            {VOICE_SETTINGS.manage}
          </button>
        )}
        <button
          type="button"
          className={`${BUTTON} inline-flex items-center gap-1.5`}
          onClick={() => {
            useVoice.getState().showMakeVoice(true);
            window.dispatchEvent(new CustomEvent("app:open-voice"));
          }}
        >
          <Plus size={14} aria-hidden className="text-accent" />
          {VOICE_SETTINGS.make}
        </button>
      </div>
      {open && count > 0 && (
        <div id={listId}>
          <VoicesList />
        </div>
      )}
    </SettingsCard>
  );
}
