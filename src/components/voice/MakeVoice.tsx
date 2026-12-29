import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Checkbox, Dialog } from "radix-ui";
import clsx from "clsx";
import {
  ArrowRight,
  Check,
  ChevronRight,
  FileAudio,
  FileX,
  FolderOpen,
  Lightbulb,
  Loader2,
  TriangleAlert,
  Upload,
  X,
} from "lucide-react";
import * as ipc from "../../lib/ipc";
import { listenInEffect } from "../../lib/listen";
import { MOTION, move } from "../../lib/motion";
import type { ErrorInfo } from "../../lib/types";
import { UI, VOICE } from "../../lib/words";
import { confirmBox } from "../../lib/confirm";
import { toErrorInfo } from "../../store/app";
import {
  REFERENCE_LEAST_SECONDS,
  REFERENCE_MOST_PARTS,
  REFERENCE_MOST_SECONDS,
  cloningModel,
  nameProblem,
  useVoice,
} from "../../store/voice";
import { GHOST_BUTTON, PANEL_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { DropVeil, useFilesOver } from "../light/DropVeil";
import { IconTile } from "../light/IconTile";
import { ListMotion } from "../light/ListMotion";
import { DoneMark } from "../light/Marks";
import { Progress } from "../light/Progress";
import { SelectField } from "../ui/SelectField";
import { FOCUS_RING } from "../ui/styles";
import { lengthWords } from "./Player";
import { ProblemNote, SoundButton } from "./Sound";
import { SuggestedModels } from "./SuggestedModels";
import type { Consent, ReferenceAnalysis, ReferencePart, Voice } from "./types";
import { languageName } from "./VoicesList";
import { Waveform } from "./Waveform";

// *Make a voice* (0.3.0 Task W3, design 6.4 with the controller's rulings, measured on the real
// engine): one dialog, three steps named in one line, Back and Next.
// 1. Add audio: files chosen in the app's file dialog (MP3, WAV, FLAC and OGG Vorbis only: M4A
//    and Opus are off in this version) or dropped on the window. Each is listed with its length, or why it can't be
//    read (a dropped file of another kind is never sent), with Remove. All the files are read
//    again whenever the audio on the list changes (a file whose parts the person changed keeps
//    them); a late answer for an earlier list is dropped. Next
//    waits until they hold at least 5 seconds of speech; under 10 a quiet hint asks for more.
// 2. Choose the clip: a waveform for each file read (Waveform.tsx), the clearest speech picked
//    by the backend, and under them, out of the part that scrolls, the total against the
//    15-second limit and *Play the reference* (what would be made, from the parts as they are).
//    The total is what the reference keeps, as the backend measures it (Task RW3): the quiet at
//    its two ends is cut. Next and Play are off above 15 seconds and below 5, with why, and
//    while the parts as they are now are measured.
// 3. Name and confirm: the name's rules as it is typed, the language (those of the model the
//    voice is tried with, or "Not set"), and the consent statement and its warning as the
//    backend words them, with the tick. Save is off until the name is right and the box ticked.
//    Why Next or Save is off is said beside it, in the foot that never scrolls away.
//    There is no box for what the clip says: the voice is made without a transcript.
// After Save the voice is made, and a sample is spoken with a model that clones (the store's
// `cloningModel`); with none installed, the two suggested ones are offered with Download, and
// the sample is spoken once one is. A sample that fails never undoes the voice, and says so.
// Only the files that could be read are sent, with the parts renumbered to match. Closed with X
// (or Escape) once there are picks or a name, it asks first (`confirmBox`).

/** The kinds of file the app reads (the backend's decoders). */
export const KINDS = ["mp3", "wav", "flac", "ogg", "oga"];
/** The reference's limits, in seconds (the backend's, in the Voice contract): at most 15, at
 *  least 5. */
const MOST = REFERENCE_MOST_SECONDS;
const LEAST = REFERENCE_LEAST_SECONDS;
/** Under this much speech in all the files, a quiet hint asks for more. */
const GOOD_SPEECH = 10;
/** The most parts the backend uses. */
const MAX_PARTS = REFERENCE_MOST_PARTS;
/** A hair, so a total that adds up to 15.0 in tenths is not "above 15". */
const HAIR = 1e-6;

/** The total picked, to a tenth, never shown as meeting a limit it does not meet (Task WW3):
 *  under the least it is cut down ("4.9", never "5.0" for 4.97), over the most rounded up
 *  ("15.1", never "15.0" for 15.02), and within them the nearest tenth. */
function totalWords(total: number, short: boolean, long: boolean): string {
  const tenths = total * 10;
  const shown = short ? Math.floor(tenths + HAIR) : long ? Math.ceil(tenths - HAIR) : Math.round(tenths);
  return (shown / 10).toFixed(1);
}

/** A file on the list: a recording the app reads, or a dropped file of another kind. */
interface Entry {
  path: string;
  name: string;
  audio: boolean;
}

/** A file's name from its path, on any system. */
function nameOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** A file name's ending, in lower case ("" with none). */
function kindOf(path: string): string {
  const dot = path.lastIndexOf(".");
  return dot >= 0 ? path.slice(dot + 1).toLowerCase() : "";
}

/** Whether the app reads a file of this name. */
export function isAudio(path: string): boolean {
  return KINDS.includes(kindOf(path));
}

/** Why a dropped file of another kind is not read: Opus has words of its own (Task RW2). */
export function notReadWhy(path: string): string {
  return kindOf(path) === "opus" ? VOICE.make.notOpus : VOICE.make.notAudio;
}

/** The language list's "Not set" (a list's option needs a value; no language code is this). */
const NOT_SET = "not-set";

/** Counts the samples asked for, so each has a request id of its own. */
let samples = 0;

/** The dialog; mounted while the store's `makeVoiceOpen` is on, so each opening starts afresh. */
export function MakeVoice() {
  const voices = useVoice((s) => s.voices);
  const cloner = useVoice((s) => cloningModel(s));
  const [step, setStep] = useState<1 | 2 | 3 | "done">(1);
  // Whether Choose the clip was shown: from then on there are picks a close would drop.
  const [picking, setPicking] = useState(false);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [readAttempt, setReadAttempt] = useState(0);
  const [read, setRead] = useState<{ key: string; analysis: ReferenceAnalysis | null; error: ErrorInfo | null } | null>(null);
  const [parts, setParts] = useState<ReferencePart[]>([]);
  const [name, setName] = useState("");
  const [language, setLanguage] = useState<string | null>(null);
  const [ticked, setTicked] = useState(false);
  const [consentAttempt, setConsentAttempt] = useState(0);
  const [consent, setConsent] = useState<{ attempt: number; consent: Consent | null; error: ErrorInfo | null } | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<ErrorInfo | null>(null);
  const [made, setMade] = useState<Voice | null>(null);
  const [sampleAttempt, setSampleAttempt] = useState(0);
  const [spoken, setSpoken] = useState<{ key: string; bytes: ArrayBuffer | null; error: ErrorInfo | null } | null>(null);
  const speaking = useRef<string | null>(null);
  const chooseButton = useRef<HTMLButtonElement>(null);
  const nameBox = useRef<HTMLInputElement>(null);
  const fileList = useRef<HTMLUListElement>(null);
  const dropBox = useRef<HTMLDivElement>(null);
  const filesOver = useFilesOver(dropBox, step !== 1);
  // Another step comes in from its side: from the right going on, from the left going back.
  const body = useRef<HTMLDivElement>(null);
  const stepWas = useRef(step);
  useLayoutEffect(() => {
    const from = stepWas.current;
    if (from === step) return;
    stepWas.current = step;
    const back = typeof step === "number" && typeof from === "number" && step < from;
    move(body.current, [{ opacity: 0, transform: `translateX(${back ? -12 : 12}px)` }, {}], { ms: MOTION.base, name: "step" });
  }, [step]);
  // Where the focus goes once the dialog closes: the text box after *Use this voice*.
  const toText = useRef(false);
  const reasonId = useId();
  const nameId = useId();
  const rulesId = useId();
  // The parts the person changed, by the file's path: kept as the files are read again (a file
  // added or removed, *Try again*) while that file stays on the list.
  const edited = useRef(new Map<string, { start: number; end: number }[]>());
  // A close being asked about, so a second X or Escape meanwhile asks nothing more.
  const asking = useRef(false);

  const close = useCallback(() => useVoice.getState().showMakeVoice(false), []);
  // Whether the voice was saved, which lets go of the sound read from the recordings itself.
  const saved = useRef(false);
  // Task RW4 (S-1): once the dialog goes without a voice saved (Cancel, X, Escape, or Voice
  // left), the backend lets go of the sound it read from the recordings, up to 30 minutes of
  // it, instead of keeping it until the app quits.
  useEffect(
    () => () => {
      if (saved.current) return;
      useVoice
        .getState()
        .forgetReference()
        .catch((e: unknown) => console.warn("Voice: the recordings' sound could not be let go", e));
    },
    [],
  );

  // ---- 1. Add audio ----
  // Task WW1 (R2-08): the audio files to read, as one string, so the list keeps its identity
  // while they stay the same: a file of another kind added or removed reads nothing again.
  const audioList = JSON.stringify(entries.filter((e) => e.audio).map((e) => e.path));
  const audioPaths = useMemo(() => JSON.parse(audioList) as string[], [audioList]);
  const readKey = audioPaths.length > 0 ? `${audioList}|${readAttempt}` : null;
  const current = read !== null && read.key === readKey ? read : null;
  const reading = readKey !== null && current === null;
  const analysis = current?.analysis ?? null;

  // The files are read again whenever the audio on the list changes (and on *Try again*); only
  // the answer for the list as it is now is kept: a late answer for an earlier list is dropped.
  // The backend picks the clearest speech across all the files, and caps their total length,
  // so the whole list is sent. Its picks replace the parts, but for the files whose parts the
  // person changed: those keep theirs.
  useEffect(() => {
    if (readKey === null) return;
    let alive = true;
    useVoice
      .getState()
      .analyzeReference(audioPaths)
      .then((found) => {
        if (!alive) return;
        const changed = edited.current;
        for (const path of [...changed.keys()]) if (!audioPaths.includes(path)) changed.delete(path);
        const kept = found.files.filter((f) => f.error === null && changed.has(audioPaths[f.index]!));
        const keptFiles = new Set(kept.map((f) => f.index));
        setRead({ key: readKey, analysis: found, error: null });
        setParts(
          [
            ...found.picked.filter((p) => !keptFiles.has(p.file)),
            ...kept.flatMap((f) => changed.get(audioPaths[f.index]!)!.map((p) => ({ file: f.index, ...p }))),
          ].sort((a, b) => a.file - b.file || a.start - b.start),
        );
      })
      .catch((e: unknown) => {
        if (alive) setRead({ key: readKey, analysis: null, error: toErrorInfo(e) });
      });
    return () => {
      alive = false;
    };
  }, [readKey, audioPaths]);

  /** Files chosen or dropped join the list, each once. */
  const addPaths = useCallback((paths: string[]) => {
    setEntries((list) => {
      const known = new Set(list.map((e) => e.path));
      const more = paths.filter((p) => !known.has(p) && (known.add(p), true));
      return more.length === 0 ? list : [...list, ...more.map((path) => ({ path, name: nameOf(path), audio: isAudio(path) }))];
    });
  }, []);

  const chooseFiles = async () => {
    try {
      const chosen = await open({ multiple: true, filters: [{ name: VOICE.make.fileType, extensions: KINDS }] });
      if (chosen === null) return;
      addPaths(Array.isArray(chosen) ? chosen : [chosen]);
    } catch (e: unknown) {
      useVoice.getState().fail(e);
    }
  };

  // Files dropped on the window while Add audio is shown join the list.
  useEffect(() => {
    if (step !== 1) return;
    return listenInEffect(() => Promise.resolve().then(() => ipc.onDroppedPaths(addPaths)));
  }, [step, addPaths]);

  const fileOf = (path: string) => {
    const index = audioPaths.indexOf(path);
    return analysis?.files.find((f) => f.index === index) ?? null;
  };

  const speech = analysis?.speechSeconds ?? 0;
  const addReason =
    audioPaths.length === 0
      ? VOICE.make.noFiles
      : reading
        ? VOICE.make.readingAll
        : current?.error
          ? ""
          : speech < LEAST
            ? VOICE.make.tooLittleSpeech
            : null;

  // ---- 2. Choose the clip ----
  const usable = useMemo(() => analysis?.files.filter((f) => f.error === null) ?? [], [analysis]);
  // What is sent: only the files read, with the parts renumbered to match.
  const sent = useMemo(() => {
    const at = new Map(usable.map((f, i) => [f.index, i]));
    return {
      paths: usable.map((f) => audioPaths[f.index]!),
      parts: parts.filter((p) => at.has(p.file)).map((p) => ({ ...p, file: at.get(p.file)! })),
    };
  }, [usable, audioPaths, parts]);
  const referenceKey = JSON.stringify(sent);
  const readReference = useCallback(() => useVoice.getState().previewReference(sent.paths, sent.parts), [sent]);

  // Task RW3 (R3-03): the count is what the reference keeps, as the backend measures it: the
  // quiet at its two ends is cut, so parts picked from the room before the first word count
  // for less. The parts as they are now are measured on Choose the clip, one ask at a time:
  // while one is answered only the newest parts wait, and an answer for parts since changed
  // is never counted. Until the answer comes, the parts' own length is shown and Next waits.
  const [measureAttempt, setMeasureAttempt] = useState(0);
  const [measured, setMeasured] = useState<{ key: string; seconds: number | null; error: ErrorInfo | null } | null>(null);
  const measuring = useRef(false);
  const toMeasure = useRef<{ key: string; paths: string[]; parts: ReferencePart[] } | null>(null);
  const measureNext = useCallback(() => {
    if (measuring.current) return;
    measuring.current = true;
    void (async () => {
      for (let ask = toMeasure.current; ask !== null; ask = toMeasure.current) {
        toMeasure.current = null;
        try {
          const seconds = await useVoice.getState().measureReference(ask.paths, ask.parts);
          setMeasured({ key: ask.key, seconds, error: null });
        } catch (e: unknown) {
          setMeasured({ key: ask.key, seconds: null, error: toErrorInfo(e) });
        }
      }
      measuring.current = false;
    })();
  }, []);
  const measureKey = `${referenceKey}|${measureAttempt}`;
  useEffect(() => {
    if (step !== 2 || sent.parts.length === 0) return;
    toMeasure.current = { key: measureKey, paths: sent.paths, parts: sent.parts };
    measureNext();
  }, [step, measureKey, sent, measureNext]);
  const total = parts.reduce((sum, p) => sum + (p.end - p.start), 0);
  const measuredNow = measured !== null && measured.key === measureKey ? measured : null;
  const kept = sent.parts.length === 0 ? 0 : (measuredNow?.seconds ?? null);
  // Trimming only takes away: parts that hold under 5 seconds keep under 5, at once.
  const chooseReason =
    total < LEAST - HAIR
      ? VOICE.make.tooShort
      : measuredNow?.error
        ? ""
        : kept === null
          ? VOICE.make.measuring
          : kept > MOST + HAIR
            ? VOICE.make.tooLong
            : kept < LEAST - HAIR
              ? VOICE.make.tooShort
              : null;
  const counted = kept ?? total;
  // Task WW3 (R3-01) on the count RW3 measures: never shown as meeting a limit it misses.
  const shownTotal = totalWords(counted, chooseReason === VOICE.make.tooShort, chooseReason === VOICE.make.tooLong);

  // ---- 3. Name and confirm ----
  useEffect(() => {
    let alive = true;
    Promise.resolve()
      .then(() => useVoice.getState().consent())
      .then((c) => {
        if (alive) setConsent({ attempt: consentAttempt, consent: c, error: null });
      })
      .catch((e: unknown) => {
        if (alive) setConsent({ attempt: consentAttempt, consent: null, error: toErrorInfo(e) });
      });
    return () => {
      alive = false;
    };
  }, [consentAttempt]);
  const statement = consent?.attempt === consentAttempt ? consent : null;

  const problem = nameProblem(name, voices);
  const problemWords =
    problem === null || problem.kind === "empty"
      ? null
      : problem.kind === "colon"
        ? VOICE.make.nameColon
        : problem.kind === "long"
          ? VOICE.make.nameLong(problem.length)
          : VOICE.make.nameTaken(problem.name);
  const languages = cloner?.languages ?? [];
  // A language chosen for one model is let go once the model the voice is tried with does not
  // list it (the store chose another meanwhile): it stays "Not set" from then on.
  if (language !== null && !languages.includes(language)) setLanguage(null);
  const saveReason =
    problem?.kind === "empty"
      ? VOICE.make.needName
      : problemWords !== null
        ? problemWords
        : statement === null
          ? VOICE.make.consentLoading
          : statement.consent === null
            ? VOICE.make.needConsent
            : !ticked
              ? VOICE.make.needTick
              : saving
                ? VOICE.make.saving
                : null;

  const save = () => {
    const c = statement?.consent;
    if (saveReason !== null || !c) return;
    setSaving(true);
    setSaveError(null);
    useVoice
      .getState()
      .createVoice({ name: name.trim(), language, transcript: null, paths: sent.paths, parts: sent.parts, consentVersion: c.version })
      .then((voice) => {
        saved.current = true;
        setMade(voice);
        setStep("done");
      })
      .catch((e: unknown) => setSaveError(toErrorInfo(e)))
      .finally(() => setSaving(false));
  };

  // ---- After Save: the sample ----
  const madeId = made?.id ?? null;
  const clonerId = cloner?.id ?? null;
  const sampleKey = madeId !== null && clonerId !== null ? `${madeId}|${clonerId}|${sampleAttempt}` : null;
  useEffect(() => {
    if (sampleKey === null || madeId === null || clonerId === null) return;
    const requestId = `make-voice-sample-${++samples}`;
    speaking.current = requestId;
    let alive = true;
    useVoice
      .getState()
      .speak(requestId, VOICE.make.sampleText, clonerId, { kind: "own", voiceId: madeId })
      .then((bytes) => {
        if (alive) setSpoken({ key: sampleKey, bytes, error: null });
      })
      .catch((e: unknown) => {
        if (alive) setSpoken({ key: sampleKey, bytes: null, error: toErrorInfo(e) });
      })
      .finally(() => {
        if (speaking.current === requestId) speaking.current = null;
      });
    return () => {
      alive = false;
      // Closed (or asked again) while it was spoken: the backend stops it.
      if (speaking.current === requestId) {
        speaking.current = null;
        useVoice
          .getState()
          .cancelSpeak(requestId)
          .catch((e: unknown) => console.warn("Voice: the sample could not be stopped", e));
      }
    };
  }, [sampleKey, madeId, clonerId]);
  const sample = spoken !== null && spoken.key === sampleKey ? spoken : null;
  const sampleBytes = sample?.bytes ?? null;
  const readSample = useCallback(async () => sampleBytes ?? new ArrayBuffer(0), [sampleBytes]);

  const useIt = () => {
    if (madeId === null) return;
    useVoice.getState().chooseOwnVoice(madeId);
    toText.current = true;
    close();
  };

  // ---- the dialog ----
  const busy = saving;
  // Why Next or Save is off, said beside it in the dialog's foot, which never scrolls away.
  const reason = step === 1 ? addReason : step === 2 ? chooseReason : step === 3 ? saveReason : null;
  /** X, Escape or a click outside: at once while there is nothing to drop (Add audio before
   *  any picks, or the voice made); else only once the person says so. */
  const requestClose = () => {
    if (busy || asking.current) return;
    const dropping = step === 2 || step === 3 || (step === 1 && picking);
    if (!dropping) {
      close();
      return;
    }
    asking.current = true;
    void confirmBox(VOICE.make.confirmClose).then((yes) => {
      asking.current = false;
      if (yes) close();
    });
  };
  const forward = () => {
    if (reason !== null) return;
    if (step === 1) {
      setStep(2);
      setPicking(true);
    } else if (step === 2) {
      setStep(3);
      requestAnimationFrame(() => nameBox.current?.focus());
    } else if (step === 3) save();
  };
  const back = () => {
    if (step === 2) setStep(1);
    else if (step === 3) setStep(2);
  };

  const STEPS = [VOICE.make.steps.add, VOICE.make.steps.choose, VOICE.make.steps.confirm];
  // Each file's first part is numbered on from the parts of the files before it.
  const firstNumbers = useMemo(() => {
    const numbers: number[] = [];
    let next = 1;
    for (const file of usable) {
      numbers.push(next);
      next += parts.filter((p) => p.file === file.index).length;
    }
    return numbers;
  }, [usable, parts]);

  return (
    <Dialog.Root open onOpenChange={(o) => !o && requestClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          aria-describedby={undefined}
          data-make-voice
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            chooseButton.current?.focus();
          }}
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            if (toText.current) window.dispatchEvent(new Event("app:focus-voice-text"));
            else document.querySelector<HTMLElement>("[data-voice-picker]")?.focus();
          }}
          className="fixed top-1/2 left-1/2 flex max-h-[min(46rem,92vh)] w-[42rem] max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface text-fg shadow-pop"
        >
          <div className="dialog-bar mb-3.5 flex items-start justify-between gap-3 rounded-t-2xl px-5 py-3">
            <div className="flex min-w-0 flex-col gap-0.5">
              <Dialog.Title className="text-title">{VOICE.make.title}</Dialog.Title>
              <p className="text-sm text-fg-muted">{VOICE.make.subtitle}</p>
            </div>
            <button
              type="button"
              aria-label={UI.close}
              disabled={busy}
              onClick={requestClose}
              className={`rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-60 ${FOCUS_RING}`}
            >
              <X size={16} aria-hidden />
            </button>
          </div>

          {step !== "done" && (
            <ol aria-label={VOICE.make.stepsLabel} className="flex flex-wrap items-center gap-x-2 gap-y-1 px-5 pb-3 text-sm">
              {STEPS.map((label, i) => {
                const n = i + 1;
                const now = step === n;
                const past = typeof step === "number" && n < step;
                return (
                  <li key={label} aria-current={now ? "step" : undefined} className="flex items-center gap-2">
                    {i > 0 && <ChevronRight size={14} aria-hidden className="text-fg-subtle" />}
                    <span
                      className={clsx(
                        "grid size-5 shrink-0 place-items-center rounded-full text-xs font-semibold tabular-nums",
                        now ? "bg-accent text-accent-fg" : past ? "bg-accent/15 text-accent" : "bg-bg-muted text-fg-muted",
                      )}
                    >
                      {past ? <Check size={12} strokeWidth={3} aria-hidden className="pop-on" /> : n}
                    </span>
                    <span className={clsx(now ? "font-medium text-fg" : "text-fg-muted")}>{label}</span>
                  </li>
                );
              })}
            </ol>
          )}

          <div ref={body} data-make-voice-body className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto border-t border-border px-5 py-4">
            {step === 1 && (
              <>
                {/* Task FW2: once files are listed, the place to drop more is one row, so the
                    list shows below it in a short window (720x480) too. */}
                <div
                  ref={dropBox}
                  data-make-voice-drop
                  className={clsx(
                    "niche relative rounded-xl",
                    entries.length === 0
                      ? "flex flex-col items-center gap-2.5 px-4 py-5 text-center"
                      : "flex flex-wrap items-center gap-x-3 gap-y-2 px-3.5 py-2.5",
                  )}
                >
                  <DropVeil over={filesOver} label={VOICE.make.drop} />
                  <IconTile icon={Upload} size={entries.length === 0 ? "lg" : "sm"} />
                  {entries.length === 0 ? (
                    <>
                      <p className="text-sm font-medium">{VOICE.make.drop}</p>
                      <button ref={chooseButton} type="button" className={PANEL_BUTTON} onClick={() => void chooseFiles()}>
                        <FolderOpen size={14} aria-hidden />
                        {VOICE.make.choose}
                      </button>
                      <p className="text-xs text-fg-muted">{VOICE.make.kinds}</p>
                    </>
                  ) : (
                    <>
                      <div className="flex min-w-48 flex-1 flex-col gap-0.5">
                        <p className="text-sm font-medium">{VOICE.make.drop}</p>
                        <p className="text-xs text-fg-muted">{VOICE.make.kinds}</p>
                      </div>
                      <button ref={chooseButton} type="button" className={PANEL_BUTTON} onClick={() => void chooseFiles()}>
                        <FolderOpen size={14} aria-hidden />
                        {VOICE.make.choose}
                      </button>
                    </>
                  )}
                </div>
                <p className="flex items-start gap-2 text-sm text-fg-muted">
                  <Lightbulb size={15} aria-hidden className="mt-0.5 shrink-0 text-accent" />
                  {VOICE.make.advice}
                </p>
                {entries.length > 0 && (
                  <section className="flex flex-col gap-2">
                    <h3 className="text-xs font-medium text-fg-muted">{VOICE.make.files}</h3>
                    <ListMotion list={fileList} items={entries.map((e) => e.path)} />
                    <ul ref={fileList} aria-label={VOICE.make.files} className="relative flex flex-col gap-1.5">
                      {entries.map((entry) => {
                        const file = entry.audio ? fileOf(entry.path) : null;
                        const why = !entry.audio ? notReadWhy(entry.path) : (file?.error ?? null);
                        return (
                          <FileRow
                            key={entry.path}
                            path={entry.path}
                            name={entry.name}
                            why={why}
                            length={file && file.error === null ? lengthWords(file.seconds) : null}
                            reading={entry.audio && reading}
                            onRemove={() => setEntries((list) => list.filter((e) => e.path !== entry.path))}
                          />
                        );
                      })}
                    </ul>
                  </section>
                )}
                {current?.error && (
                  <ProblemNote error={current.error} onRetry={() => setReadAttempt((n) => n + 1)} />
                )}
                {analysis && audioPaths.length > 0 && (
                  <div className="flex flex-col gap-1">
                    <p className="text-sm font-medium">{VOICE.make.speechFound(speech)}</p>
                    {analysis.problem && <p className="text-sm text-fg-muted">{analysis.problem}</p>}
                    {speech >= LEAST && speech < GOOD_SPEECH && <p className="text-sm text-fg-muted">{VOICE.make.moreSpeech}</p>}
                  </div>
                )}
              </>
            )}

            {step === 2 && (
              <>
                <p className="text-sm text-fg-muted">{VOICE.make.chooseIntro}</p>
                {usable.map((file, i) => {
                  const mine = parts.filter((p) => p.file === file.index);
                  return (
                    <Waveform
                      key={file.index}
                      file={file}
                      parts={mine}
                      firstNumber={firstNumbers[i] ?? 1}
                      canAdd={parts.length < MAX_PARTS}
                      onChange={(next) => {
                        edited.current.set(audioPaths[file.index]!, next.map((p) => ({ start: p.start, end: p.end })));
                        setParts((all) =>
                          [...all.filter((p) => p.file !== file.index), ...next].sort((a, b) => a.file - b.file || a.start - b.start),
                        );
                      }}
                    />
                  );
                })}
                {measuredNow?.error && (
                  <ProblemNote error={measuredNow.error} onRetry={() => setMeasureAttempt((n) => n + 1)} />
                )}
              </>
            )}

            {step === 3 && (
              <>
                <div className="flex flex-col gap-1">
                  <label htmlFor={nameId} className="text-xs text-fg-muted">
                    {VOICE.make.name}
                  </label>
                  <input
                    ref={nameBox}
                    id={nameId}
                    type="text"
                    value={name}
                    autoComplete="off"
                    spellCheck={false}
                    aria-invalid={problemWords !== null || undefined}
                    aria-describedby={problemWords !== null ? `${rulesId} ${reasonId}` : rulesId}
                    onChange={(e) => setName(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        forward();
                      }
                    }}
                    className={clsx(
                      "h-9 rounded-lg border bg-surface px-3 text-sm hover:border-border-strong",
                      problemWords !== null ? "border-danger/60" : "border-border",
                      FOCUS_RING,
                    )}
                  />
                  <p id={rulesId} className="text-xs text-fg-muted">
                    {VOICE.make.nameRules}
                  </p>
                </div>
                {languages.length > 0 && (
                  <div className="max-w-64">
                    <SelectField
                      label={VOICE.make.language}
                      value={language ?? NOT_SET}
                      options={[
                        { value: NOT_SET, label: VOICE.make.notSet },
                        ...languages.map((code) => ({ value: code, label: languageName(code) })),
                      ]}
                      onChange={(v) => setLanguage(v === NOT_SET ? null : v)}
                    />
                  </div>
                )}
                <div className="flex niche flex-col gap-2.5 rounded-xl p-3.5">
                  {statement === null ? (
                    <p className="flex items-center gap-2 text-sm text-fg-muted">
                      <Loader2 size={14} aria-hidden className="animate-spin" />
                      {VOICE.make.consentLoading}
                    </p>
                  ) : statement.consent === null ? (
                    <ProblemNote error={statement.error!} onRetry={() => setConsentAttempt((n) => n + 1)} />
                  ) : (
                    <>
                      <Tick label={statement.consent.text} checked={ticked} onChange={setTicked} />
                      <p className="flex items-start gap-2 pl-7 text-sm text-fg-muted">
                        <TriangleAlert size={14} aria-hidden className="mt-0.5 shrink-0 text-warning" />
                        {statement.consent.warning}
                      </p>
                    </>
                  )}
                </div>
                {saveError && <ProblemNote error={saveError} />}
              </>
            )}

            {step === "done" && made && (
              <>
                <div className="flex items-start gap-3.5">
                  <DoneMark size={36} draw />
                  <div className="flex min-w-0 flex-col gap-0.5">
                    <p className="text-title break-words">{VOICE.make.made(made.name)}</p>
                    <p className="text-sm text-fg-muted">{VOICE.make.madeNote}</p>
                  </div>
                </div>
                {cloner ? (
                  sample === null ? (
                    <p className="flex items-center gap-2 text-sm text-fg-muted">
                      <Loader2 size={14} aria-hidden className="animate-spin" />
                      {VOICE.make.speaking(cloner.name)}
                    </p>
                  ) : sample.error ? (
                    <ProblemNote
                      title={VOICE.make.sampleFailed}
                      error={sample.error}
                      onRetry={() => setSampleAttempt((n) => n + 1)}
                    />
                  ) : (
                    <SoundButton read={readSample} source={sampleKey ?? ""} label={VOICE.make.playSample} autoPlay />
                  )
                ) : (
                  <div className="flex flex-col gap-3">
                    <p className="text-sm font-medium">{VOICE.make.needCloner}</p>
                    <SuggestedModels clonesOnly />
                  </div>
                )}
              </>
            )}
          </div>

          {step === 2 && (
            // The total and *Play the reference* stay in sight under the waveforms, however
            // short the window: never cut at the edge of the part that scrolls.
            <div data-make-voice-total className="flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-border px-5 py-3">
              <div className="flex min-w-48 flex-1 flex-col gap-1.5">
                <p className="text-sm font-medium tabular-nums">{VOICE.make.picked(shownTotal)}</p>
                {/* Green once the length is right, red over the most; the words say it too. */}
                <Progress value={counted / MOST} state={chooseReason === null ? "done" : counted > MOST ? "failed" : "paused"} />
              </div>
              <SoundButton
                read={readReference}
                source={referenceKey}
                label={VOICE.make.play}
                disabled={chooseReason !== null}
                describedBy={chooseReason !== null ? reasonId : undefined}
              />
            </div>
          )}

          <div className="flex flex-wrap items-center justify-end gap-2 border-t border-border px-5 py-3">
            {reason && (
              <p
                id={reasonId}
                className={clsx("mr-auto min-w-0 text-sm", step === 3 && problemWords !== null ? "font-medium text-danger" : "text-fg-muted")}
              >
                {reason}
              </p>
            )}
            {step === "done" ? (
              <>
                <button type="button" className={SECONDARY_BUTTON} onClick={close}>
                  {VOICE.make.done}
                </button>
                {cloner && (
                  <button type="button" className={`btn-primary inline-flex h-9 items-center gap-1.5 rounded-lg px-4 text-sm font-medium ${FOCUS_RING}`} onClick={useIt}>
                    {VOICE.make.useIt}
                    <ArrowRight size={14} aria-hidden />
                  </button>
                )}
              </>
            ) : (
              <>
                {step === 1 ? (
                  <button type="button" className={SECONDARY_BUTTON} onClick={close}>
                    {VOICE.make.cancel}
                  </button>
                ) : (
                  <button type="button" className={SECONDARY_BUTTON} disabled={busy} onClick={back}>
                    {VOICE.make.back}
                  </button>
                )}
                <button
                  key="forward"
                  type="button"
                  disabled={reason !== null}
                  aria-describedby={reason ? reasonId : undefined}
                  onClick={forward}
                  className={`btn-primary inline-flex h-9 items-center gap-1.5 rounded-lg px-4 text-sm font-medium disabled:opacity-60 ${FOCUS_RING}`}
                >
                  {saving && <Loader2 size={14} aria-hidden className="animate-spin" />}
                  {step === 3 ? VOICE.make.save : VOICE.make.next}
                </button>
              </>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** A file on Add audio's list: its name, then its length, why it can't be read, or that it is
 *  being read; and Remove. */
function FileRow(props: { path: string; name: string; why: string | null; length: string | null; reading: boolean; onRemove(): void }) {
  const nameId = useId();
  const Icon = props.why ? FileX : FileAudio;
  return (
    <li data-item={props.path} className="flex min-w-0 items-center gap-3 rounded-lg border border-border bg-surface px-3 py-2">
      <Icon size={16} aria-hidden className={clsx("shrink-0", props.why ? "text-danger" : "text-fg-muted")} />
      <div className="flex min-w-0 flex-1 flex-col">
        <span id={nameId} data-file-name className="truncate text-sm font-medium">
          {props.name}
        </span>
        {props.why && <span className="text-xs break-words text-danger">{props.why}</span>}
      </div>
      {props.reading && !props.why ? (
        <span className="inline-flex shrink-0 items-center gap-1.5 text-xs text-fg-muted">
          <Loader2 size={12} aria-hidden className="animate-spin" />
          {VOICE.make.reading}
        </span>
      ) : (
        props.length && <span className="shrink-0 text-xs text-fg-muted tabular-nums">{props.length}</span>
      )}
      <button type="button" aria-describedby={nameId} onClick={props.onRemove} className={`${GHOST_BUTTON} shrink-0 py-0.5 text-xs`}>
        {VOICE.make.remove}
      </button>
    </li>
  );
}

/** The consent tick: the box beside the statement, which may run to a few lines. */
function Tick(props: { label: string; checked: boolean; onChange(v: boolean): void }) {
  const id = useId();
  return (
    <div className="flex items-start gap-3">
      <Checkbox.Root
        id={id}
        checked={props.checked}
        onCheckedChange={(v) => props.onChange(v === true)}
        className={`mt-0.5 flex size-4 shrink-0 items-center justify-center rounded border border-border-strong bg-surface data-[state=checked]:border-accent data-[state=checked]:bg-accent ${FOCUS_RING}`}
      >
        <Checkbox.Indicator>
          <Check className="size-3 text-accent-fg" strokeWidth={3} aria-hidden />
        </Checkbox.Indicator>
      </Checkbox.Root>
      <label htmlFor={id} className="text-sm leading-snug">
        {props.label}
      </label>
    </div>
  );
}
