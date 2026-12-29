// Plain words for Voice generation, Read Aloud, dictation, and Talk mode.
import type { CantRunReason, ProcessorNote, VoicePair } from "../../components/voice/types";
import { goodAtWords, joinWords, licenseWords } from "../abilities";
import { APP_NAME } from "../app";
import { formatBytes } from "../format";
import {
  GET_MODELS,
  IMPORT,
  LOCAL_MODELS,
  MODEL_PICKER,
  STUDIO_DOWNLOADS,
} from "./models";
import {
  LOCAL_FIT_WORDS,
  MODEL_SHEET,
  STUDIO_CARD,
  STUDIO_DOCK,
  STUDIO_PICKER,
  STUDIO_SETTINGS,
  STUDIO_TOPBAR,
  STUDIO_VIEWER,
} from "./studio";

/** Every sentence the Voice section shows (design 6; each task of Voice adds its own here).
 *  Task W1: the section's shell and its first run. A download's own words (how far it got,
 *  Pause, Resume, Cancel, "Ready", *Use it*) are `STUDIO_DOWNLOADS`', as Voice shows a download
 *  the way Studio does. Task W2: the composer, the voice picker, the model chip and its sheet,
 *  a clip's card and its player. Task W5: Get models' search, the verdict's words, a model's
 *  page and *Add a model file*. */
export const VOICE = {
  /** Why Voice runs on the processor although this computer has a graphics card (design 6.2):
   *  one line under Voice's top bar, while the voice engine runs. */
  processorNote: {
    chatFillsCard: "Voice runs on the processor because the chat model fills the graphics memory, so it is slower.",
    studioWorking: "Voice runs on the processor while Studio is working.",
    cardFailed: "Voice could not start on the graphics card, so it runs on the processor.",
  } satisfies Record<ProcessorNote, string>,
  /** While no model is chosen (design 6.1): the title over the suggested models, and one line. */
  firstRun: {
    title: "Get a voice model",
    intro: "A voice model speaks your text on this computer: free, and nothing is sent.",
    /** Task WW1: with clips made and no model left, a strip over the clips in the composer's
     *  place: one line, and the button that opens Get models. */
    clipsStay: "Your clips stay here. To make new ones, get a voice model.",
    choose: "Choose a model",
  },
  /** Get models: the top bar's button, and the view it opens. */
  getModels: {
    title: STUDIO_TOPBAR.getModels,
    subtitle: "Voice models that run on this computer: free, and private.",
    back: GET_MODELS.back,
    /** The heading over the catalog's suggested models. */
    suggested: "Suggested",
    /** Under the heading, while the speech model is offered above. */
    suggestedHint: "Voices let the app speak. To speak to it, get the speech model above.",
  },
  /** A suggested model's card: where its files come from, its one button, and the mark once it
   *  is on this computer. What it is for, its voices and its languages are the catalog's words. */
  card: {
    /** "ggml-org/Kokoro-82M-GGUF on Hugging Face". */
    from: (repo: string) => `${repo} on Hugging Face`,
    download: LOCAL_MODELS.download,
    installed: GET_MODELS.installed,
    /** The model Voice speaks with now: nothing to download, nothing to *Use*. */
    inUse: "In use",
    /** The mark on the first suggested model (0.4.0), as Studio's cards have it. */
    topPick: GET_MODELS.topPick,
  },
  /** The clips: the list's name, what it says before any clip is made, and the button that
   *  reads the page of older ones. */
  clips: {
    title: "Clips",
    none: "Nothing made yet.",
    showOlder: "Show older",
  },
  /** The composer (Task W2, design 6.1 and 6.5): the text box, its toolbar with the voice picker
   *  and the model chip, the character count, Create and why it is off, the hints about lines
   *  that start with a voice's name, and the line under it that says where the text goes. */
  composer: {
    region: "Make a clip",
    text: "Text to speak",
    placeholder: "Type what the voice should say…",
    toolbar: "Voice and model",
    create: STUDIO_DOCK.create,
    /** Beside Create: "1 character", "12,345 characters". */
    count: (n: number) => (n === 1 ? "1 character" : `${n.toLocaleString("en-US")} characters`),
    /** Why Create is off once the text (`n` characters) is longer than the backend makes one
     *  clip of (`most`: `CLIP_MAX_CHARS`, the backend's voice_text_too_long). */
    tooLong: (n: number, most: number) =>
      `At most ${most.toLocaleString("en-US")} characters. This has ${n.toLocaleString("en-US")}.`,
    /** Why Create is off: nothing typed; no model; a voice of the person's with a model that
     *  does not clone (design 6.4's sentence); a model that clones and has no voice of its own,
     *  with none of the person's chosen (it would speak in a voice that changes with every clip). */
    noText: "Type some text first.",
    noModel: "Pick a voice model first.",
    notCloning: "This model can't use your voices. Pick a model that clones.",
    pickVoice: "Pick a voice first.",
    /** With two or more voices of the person's and a model that clones, named after two of them. */
    namesHint: (first: string, second: string) =>
      `Start a line with a voice's name, like "${first}:" or "${second}:", and that voice speaks the line.`,
    /** With a model that does not clone, once the text has such a line. */
    namesPlain: (name: string) =>
      `Lines that start with a voice's name, like "${name}:", need a model that clones. This model reads them as plain text.`,
    /** Under the composer, as Studio says it for a model on this computer. */
    privacy: "On this computer: your text and voices stay here",
  },
  /** The voice picker (design 6.4, "Built-in voices"): its chip, the person's voices, the
   *  model's own, and *Make a voice from your audio*. */
  picker: {
    /** The chip, named with the voice chosen: "Voice: Mira". */
    chip: (voice: string) => `Voice: ${voice}`,
    yours: "Your voices",
    /** Under "Your voices", greyed, with a model that does not clone (design 6.4's sentence). */
    cantUseYours: "This model can't use your voices. Pick a model that clones.",
    /** While the model is loaded once so its voices are known: in the list (and where Create
     *  says why it waits), and on the chip. */
    getting: "Getting this model's voices…",
    gettingShort: "Getting voices…",
    /** On the chip while nothing is chosen that the model can speak with; and while there is
     *  no voice to pick at all (the list then says what the model needs). */
    pick: "Pick a voice",
    none: "No voices yet",
    /** The voice a model speaks with when none is named, and its one voice called "default". */
    defaultVoice: "Default voice",
    /** In place of the picker for a model that has one voice and does not clone: nothing to pick. */
    oneVoice: "One voice",
    /** A model that clones and has no voice of its own, while the person has made none: with
     *  *Make a voice from your audio* in the list, and while that is not there yet. */
    noVoices: "This model has no voices of its own. Make a voice from your audio to use it.",
    noVoicesYet: "This model has no voices of its own. It needs a voice made from your audio.",
    make: "Make a voice from your audio",
    /** At the list's foot while the person has a voice (Task W3): opens their voices. */
    manage: "Manage voices",
    tryAgain: GET_MODELS.retry,
  },
  /** The model chip and the sheet it opens: the installed voice models, what each does (in the
   *  verdict's words, design 6.3), its size and its Delete, and *Get more models*. */
  models: {
    /** The chip, named with the model chosen: "Model: Kokoro 82M"; and what it says with none. */
    chip: (model: string) => `Model: ${model}`,
    choose: STUDIO_PICKER.choose,
    sheet: "Voice models",
    here: MODEL_SHEET.local,
    tag: STUDIO_PICKER.localTag,
    clones: "Clones voices",
    builtIn: "Built-in voices",
    oneVoice: "One voice",
    voices: (n: number) => `${n} voices`,
    languages: (n: number) => `${n} languages`,
    delete: (name: string) => `Delete ${name}`,
    confirmDelete: (name: string) =>
      `Delete ${name}? The files the app downloaded or copied for it are removed. Clips made with it stay.`,
  },
  /** A clip's card (design 6.5): its progress while it is spoken, what it says once stopped,
   *  and its actions. Why a clip failed and its notes are the backend's words. */
  clip: {
    /** "Speaking 3 of 12…": the piece being spoken, of all the text's pieces. */
    speaking: (n: number, of: number) => `Speaking ${n} of ${of}…`,
    /** Before the first piece, while the voice engine starts. */
    starting: "Getting the voice ready…",
    /** Made while an older clip is still being made (one clip at a time, first in first out). */
    waiting: "Waiting for the clip before it…",
    /** Beside it, how long the clip has been spoken for: "0:42 so far". */
    soFar: STUDIO_CARD.soFar,
    progress: STUDIO_CARD.progress,
    cancel: STUDIO_CARD.cancel,
    /** A clip stopped with Cancel: what was made is kept as a shorter clip. */
    stopped: (done: number, total: number) => `Stopped at ${done} of ${total}`,
    saveAs: STUDIO_VIEWER.saveAs,
    copyText: "Copy text",
    copied: STUDIO_VIEWER.copied,
    noCopy: "The text could not be copied.",
    /** Puts the clip's text, voice and model back in the composer; never starts it. */
    makeAgain: "Make again",
    delete: "Delete",
    /** The row keeps its file in the Voice folder, so a clip made before the folder was changed
     *  keeps its file in the earlier one (Task RW1), until the start-up sweep of that folder
     *  removes it, which runs only when the app starts (Tasks RW3 and RW4). */
    confirmDelete:
      "Delete this clip? Its sound file is removed from the Voice folder. A clip made in an earlier Voice folder keeps its sound file in that folder until the app starts with that Voice folder again. A copy you saved elsewhere stays.",
    /** Said over the clips after a delete whose sound file was not removed (Task RW1); gone when
     *  the Voice folder changes or Voice is left (Task RW3). */
    soundNotFound:
      "The clip was deleted. Its sound file was not in the Voice folder: it stays in the earlier Voice folder it was made in until the app starts with that Voice folder again.",
    soundNotRemoved: "The clip was deleted, but its sound file could not be removed from the Voice folder.",
    details: STUDIO_CARD.details,
    /** On a failed clip the backend gave no reason for: it still says so, and what to do. */
    failed: "This clip could not be made.",
    failedNext: "Try making it again.",
    /** The save dialog: the file type's name, and the file's name when the text gives none. */
    fileType: "WAV audio",
    fileName: "Voice clip",
    /** After *Make again*, when the model or the voice could not be put back: for the voice,
     *  what is chosen in its place, or that one must be picked (a model with none of its own). */
    modelGone: "The model it was made with is no longer on this computer, so the model chosen was left as it is.",
    voiceGone: "The voice it was made with was not found, so the model's default voice is chosen.",
    voiceGonePick: "The voice it was made with was not found. Pick another voice.",
    /** Joins the voice and the model on a card. */
    joiner: " · ",
  },
  /** A clip's player. */
  player: {
    name: "Player",
    play: "Play",
    pause: "Pause",
    /** While the clip's sound is read, after Play is first pressed. */
    loading: "Getting the clip…",
    /** The seek bar, and where it stands, read out: "0:03 of 0:42". */
    position: "Position",
    at: (now: string, total: string) => `${now} of ${total}`,
    /** The time beside the seek bar: "0:03 / 0:42". */
    shown: (now: string, total: string) => `${now} / ${total}`,
    /** The speed menu's button, named with the speed: "Speed: 1.25×". */
    speed: (speed: string) => `Speed: ${speed}`,
    times: (speed: number) => `${speed}×`,
    cantPlay: "This clip could not be played.",
    tryAgain: GET_MODELS.retry,
  },
  /** *Make a voice* (Task W3, design 6.4 with the rulings measured on the real engine): its three
   *  steps and the line that names them, what each step says and why Next or Save is off, and
   *  what it says once the voice is made. The consent statement and its warning are the
   *  backend's words (`voice_consent`), never typed here; so are why a file could not be read
   *  and why the voice was refused. */
  make: {
    title: "Make a voice",
    subtitle: "From your own recordings, on this computer: nothing is sent.",
    steps: { add: "Add audio", choose: "Choose the clip", confirm: "Name and confirm" },
    /** The step line, read out. */
    stepsLabel: "Steps",
    back: "Back",
    next: "Next",
    cancel: "Cancel",
    save: "Save",
    // 1. Add audio: the kinds of file the app reads (M4A and Opus are off in this version), the
    // limits (a file's size, 500 MiB as the backend checks it, said in the decimal MB the app
    // shows sizes in; and the length of all the files together), and what makes the best voice.
    drop: "Drop audio files here",
    choose: "Choose files",
    /** The file dialog's name for the kinds it offers. */
    fileType: "Audio",
    kinds: "MP3, WAV, FLAC or OGG (Vorbis), up to 524 MB a file and 30 minutes in all.",
    advice: "1 to 2 minutes of clear speech by one person, with no music, makes the best voice.",
    files: "Files",
    /** On a file while it is read, and why Next waits meanwhile. */
    reading: "Reading…",
    readingAll: "Reading the files…",
    /** A dropped file of a kind the app does not read: listed with why, and never sent. */
    notAudio: "This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).",
    /** A dropped Opus file (phone and chat voice notes): Opus sound is not read. The backend
     *  says the same of one it is given (`errors::FILE_OPUS`). */
    notOpus: "Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).",
    remove: "Remove",
    /** Under the files: how much speech they hold. "31 seconds of speech found." */
    speechFound: (seconds: number) => {
      const whole = Math.max(0, Math.floor(seconds));
      if (whole < 60) return `${whole === 1 ? "1 second" : `${whole} seconds`} of speech found.`;
      const minutes = Math.round(whole / 60);
      return `About ${minutes === 1 ? "1 minute" : `${minutes} minutes`} of speech found.`;
    },
    /** Why Next is off; and between 5 and 10 seconds of speech, a quiet hint (Next is on). */
    noFiles: "Add an audio file first.",
    tooLittleSpeech: "The files need at least 5 seconds of speech in all.",
    /** Short: the advice above already says how much is best. */
    moreSpeech: "More speech makes a better voice.",
    tryAgain: GET_MODELS.retry,
    // 2. Choose the clip: the waveforms, their parts, and the total against the limit.
    chooseIntro:
      "The clearest speech is picked for you. Drag a part's ends or its middle to change it, or drag across a waveform to add a part.",
    /** Read out with each part and each of its ends: the keyboard's way. */
    keys: "Arrow keys move it by a tenth of a second. Delete removes it.",
    part: (n: number) => `Part ${n}`,
    partStart: (n: number) => `Start of part ${n}`,
    partEnd: (n: number) => `End of part ${n}`,
    removePart: (n: number) => `Remove part ${n}`,
    /** Where a part is in its file, read out: "0:03.2 to 0:12.6". */
    span: (from: string, to: string) => `${from} to ${to}`,
    addPart: "Add a part",
    /** Beside *Add a part* while it is off: the parts are at the backend's limit, or no free
     *  stretch of a second is left in the file. */
    partsFull: "At most 15 parts.",
    noRoom: "No free second left for another part.",
    /** What the reference keeps of the parts, against the limit: "9.4 of 15 seconds picked".
     *  The backend measures it (Task RW3): the quiet at the reference's two ends is cut. */
    picked: (seconds: string) => `${seconds} of 15 seconds picked`,
    tooLong: "Pick at most 15 seconds of speech.",
    tooShort: "Pick at least 5 seconds of speech. Quiet at the start and end is not counted.",
    /** Beside Next while the parts as they are now are measured. */
    measuring: "Measuring the parts…",
    play: "Play the reference",
    // 3. Name and confirm.
    name: "Name",
    /** Under the name, always: its rules. As the person types, the rule it breaks is said
     *  beside Save. */
    nameRules: 'Used in "Name:" lines. 1 to 40 characters, no colon.',
    nameTaken: (name: string) => `You already have a voice called ${name}.`,
    nameColon: "A name can't have a colon in it.",
    /** Asked when the dialog is closed with parts picked or a name typed. */
    confirmClose: "Close without making the voice? The parts you picked and the name are not kept.",
    nameLong: (n: number) => `At most 40 characters. This has ${n}.`,
    /** Why Save is off: no name; the statement not shown (it could not be read); no tick. */
    needName: "Name the voice first.",
    language: "Language",
    notSet: "Not set",
    consentLoading: "Getting the statement…",
    needConsent: "The statement has to be shown first.",
    needTick: "Tick the box to confirm.",
    saving: "Making the voice…",
    // After Save: the voice is made; a sample is spoken with a model that clones, or the two
    // suggested ones are offered when none is installed.
    made: (name: string) => `${name} is ready.`,
    madeNote: "It is saved on this computer with your other voices.",
    /** The sentence the sample speaks. */
    sampleText: "Hello. This is my new voice, made from my own recording.",
    speaking: (model: string) => `Speaking a sample with ${model}…`,
    playSample: "Play the sample",
    sampleFailed: "The voice was made, but the sample could not be spoken.",
    needCloner: "To hear it, get a model that clones voices.",
    useIt: "Use this voice",
    done: "Done",
    /** Beside "Nothing made yet." with a model that clones and no voice of the person's. */
    offer: "This model can copy a voice from a recording of your own.",
  },
  /** The person's voices (Task W3): in Voice from the voice picker's *Manage voices*, and in
   *  Settings later. Each with *Play* (its reference), *Rename* and *Delete*. */
  voices: {
    title: "Your voices",
    none: "No voices yet.",
    noneHint: "Make one from a recording of your own.",
    play: "Play",
    rename: "Rename",
    /** The name's box while it is renamed, read out. */
    newName: (name: string) => `New name for ${name}`,
    save: "Save",
    cancel: "Cancel",
    delete: "Delete",
    confirmDelete: (name: string) =>
      `Delete ${name}? Its recording is removed from this computer. Clips made with it stay, marked "voice deleted".`,
  },
  /** Get models' search (Task W5, design 6.3), as Studio's: it asks only on Search or Enter. Why
   *  it could not ask (Hugging Face limiting requests, or not reached) is the backend's words. */
  search: {
    label: "Search Hugging Face for voice models",
    // Short enough not to be cut at 720 wide (0.3.0 VP2); the field's name says where it searches.
    placeholder: "Search voice models",
    search: GET_MODELS.search,
    sends: GET_MODELS.searchSends,
    results: GET_MODELS.results,
    searching: GET_MODELS.searching,
    /** A search that found nothing, shown and said (Task WW4: with the words searched for, so a
     *  search asked again is said again). */
    none: (query: string) => `No voice models found for “${query}”.`,
    /** Said to a screen reader as a search's results come (Task WW3, R3-24), with the words
     *  searched for (Task WW4). */
    found: (n: number, query: string) => (n === 1 ? `1 voice model found for “${query}”.` : `${n} voice models found for “${query}”.`),
    tryAgain: GET_MODELS.retry,
  },
  /** The verdict on a voice model, read from its two files' headers (design 6.3): "Works in
   *  Voice" with what it does, joined by `joiner`; a family the engine lists but this app has not
   *  run; one that cannot run, with its reason; and a result whose files are not read yet. */
  verdict: {
    works: "Works in Voice",
    joiner: " · ",
    clones: "Clones voices",
    builtIn: "Built-in voices",
    oneVoice: "One voice",
    untried: "Should work in Voice · not tried yet",
    untriedTip:
      "The voice engine lists this kind of model, but this app has not run one yet. If it fails, the engine's own words are shown.",
    cantRun: "Can't run in Voice",
    notChecked: "Not checked yet",
    notCheckedTip: "Its files have not been read yet. Open it to read them.",
    reasons: {
      noSpeechPart: "It has no speech part.",
      newerEngine: "It needs a newer version of the app. Check for updates.",
      songs: "It makes songs, not speech.",
      liveOnly: "It works only in live conversation.",
      noBackbone: "It has no model file to go with its speech part.",
      notRead: "Its files could not be read.",
    } satisfies Record<CantRunReason, string>,
  },
  /** A Hugging Face result's licence, as the repository names it. */
  result: {
    licence: (id: string) => `Licence: ${id}`,
    noLicence: "No licence named",
    /** A gated repository's card while whether a token is saved is not known yet (0.3.0 VP2). */
    gated: "Gated",
  },
  /** A model's page (Task W5): its pairs of files (a model file and its speech part), each with
   *  its size and fit here, and a warning for one that may not fit (a warning, never a refusal). */
  detail: {
    files: "Files",
    filesNote: "A model file and its speech part, downloaded together.",
    model: "Model file",
    speech: "Speech part",
    fit: {
      comfortable: LOCAL_FIT_WORDS.fits,
      tight: "Fits, but only just",
      tooBig: LOCAL_FIT_WORDS.notHere,
      unknown: "Fit not known",
    } satisfies Record<VoicePair["fit"], string>,
    tooBig: "This model may not fit this computer. It may fail or be very slow.",
    noPairs: "This repository has no model file and speech part to download together.",
    /** Under a gated repository's gate line, on the page of one that was not read (0.3.0 VP2). */
    gatedBody: "Its files are shown once Hugging Face lets this app read them.",
    /** Download's reason in the foot while a page read before is refused for want of a token:
     *  the line over the page says the whole sentence (Task VB). */
    needsToken: "Needs a Hugging Face token first.",
    tryAgain: GET_MODELS.retry,
  },
  /** *Add a model file* (Task W5): a voice model's two files from disk, picked together or one
   *  found beside the other, with the same verdict; outside the models folder, copied or used
   *  where they are. */
  add: {
    title: IMPORT.title,
    /** The file chooser's filter. */
    fileType: "Voice model",
    tooMany: "Choose one or two files: the model file and its speech part.",
    reading: "Reading the files…",
    found: "What was found",
    notFound: "Not found",
    mode: IMPORT.mode,
    copy: "Copy into the models folder",
    inPlace: IMPORT.inPlace,
    add: IMPORT.add,
    adding: "Adding…",
    copying: IMPORT.copying,
    done: IMPORT.done,
    finish: IMPORT.finish,
    cancel: IMPORT.cancel,
    chooseOther: "Choose other files",
    useIt: STUDIO_DOWNLOADS.useIt,
  },
  /** A sound's own button (the reference, a voice, the sample): Stop while it plays, and why it
   *  could not be played. */
  sound: {
    stop: "Stop",
    cantPlay: "The sound could not be played.",
  },
  /** On the banner when what Voice has saved could not be read: reads it again. */
  tryAgain: GET_MODELS.retry,
} as const;

/** Read aloud in chat (Task W4, design 6.6): the speaker button after Copy on a reply, in its
 *  three states; what a reply is read as; and why it could not be read. */
export const READ_ALOUD = {
  read: "Read aloud",
  /** While the engine starts and the first sentence is made. */
  starting: VOICE.clip.starting,
  stop: "Stop reading",
  /** Under the reply while it waits for a clip being made in Voice with another voice model to
   *  have all its pieces (Task RW1). */
  behindClip: "Waiting for the clip being made in Voice to finish.",
  /** Shown in Voice, opened by the button while no voice model is installed. */
  noModel: "Get a voice model to read replies aloud.",
  openVoice: "Open Voice",
  nothing: "This reply has no words to read aloud.",
  cantPlay: VOICE.sound.cantPlay,
  tryAgain: GET_MODELS.retry,
  /** Read in place of a block that makes no sense spoken (design 6.6: "plain text"). */
  codeBlock: "Code block.",
  table: "Table.",
  /** Read in place of a bare address with no site's name in it, such as "http://127.0.0.1:8080/x"
   *  (Task WW1); one with a name is read as that name ("example.com"). */
  link: "link",
} as const;

/** The first-run screen (ARCHITECTURE.md 6.3), which stands in for the whole app until it ends. */
export const FIRST_RUN = {
  /** Under a voice model file picked to chat with (Task WW1): Voice can't be reached from this
   *  screen, so its button ends first run and opens Voice at Get models. Task WW4: named for
   *  what it does, apart from the page's own "Skip for now" under it. */
  openVoice: "Open Voice instead",
  /** The banner's second line there (Task WW4), in place of the backend's "Get it in Voice.",
   *  which the button says: the chat waits. */
  chatLater: "You can set up the chat later in Settings.",
  /** A row's lead and details lines are `firstRunLead` and `firstRunDetails`, below. */
  /** Shown on a row only while another row is tested, so the contrast is true. */
  untestedRow: "not yet tested on real hardware",
  /** Said once under the list when no suggestion that fits has been tested. */
  untestedAll:
    "No suggestion has passed the tool-calling test on real hardware yet, so none is preselected automatically. Choose one above to download it.",
  /** The caption under the selected row's quote. */
  publisherQuote: "From the model's publisher",
  /** [0.5.0 B18.3] File import button, technical Details fold on the chosen row, and one-line
   *  closing note under the buttons. */
  fileButton: "Use a model file from this computer",
  details: "Details",
  afterLine:
    "Next: chat in Chat, make pictures in Studio, make speech in Voice. Models are always under the Models button.",
} as const;

/** A first-run row's lead: what the model is good for, then its download size
 *  ("Good for coding, using tools and long documents · 12.0 GB download"). At most three phrases. */
export function firstRunLead(goodAt: readonly string[], totalBytes: number): string {
  const words = goodAtWords(goodAt).slice(0, 3);
  const first = words.length ? `Good for ${joinWords(words)}` : "A chat model";
  return `${first} · ${formatBytes(totalBytes)} download`;
}

/** A first-run row's details line (0.5.0 B18.3): licence in words and whether it fits
 *  (quantization moved into the chosen row's Details fold). */
export function firstRunDetails(s: {
  quant?: string;
  license: string;
  fits: boolean;
  memoryNeeded: number;
  installed: boolean;
}): string {
  const parts = [
    licenseWords(s.license),
    s.fits ? "fits this computer" : `needs about ${formatBytes(s.memoryNeeded)} of memory`,
  ];
  if (s.installed) parts.push("already downloaded");
  return parts.join(" · ");
}

/** Settings → Voice (0.3.0 Task W4, design 6.7): the page after Studio. Opening it reads what
 *  is saved; each control sends its own change. Why a change was refused is the backend's words,
 *  said beside the control. */
export const VOICE_SETTINGS = {
  /** The default voice model and voice: what reading aloud speaks with, and Voice starts on. */
  defaults: "Model and voice",
  defaultsHelp: "Reading aloud in a chat speaks with these, and Voice starts with them.",
  model: "Default voice model",
  pickModel: VOICE.models.choose,
  noModel: "No voice model yet.",
  getModels: VOICE.getModels.title,
  voice: "Default voice",
  pickVoice: VOICE.picker.pick,
  oneVoice: VOICE.picker.oneVoice,
  noVoicesYet: VOICE.picker.noVoicesYet,
  notCloning: VOICE.composer.notCloning,
  pickVoiceFirst: VOICE.composer.pickVoice,
  reading: "Reading aloud",
  readAloud: "Read replies aloud",
  readAloudHelp: "Reads each new reply in the open chat aloud as it is written.",
  speed: "Read-aloud speed",
  speedHelp: "How fast replies play. The voice is made the same either way.",
  times: VOICE.player.times,
  engine: "Voice engine",
  keepLoaded: "Keep voice ready",
  keepLoadedHelp: "For a while after you last used Voice: it speaks sooner, but holds memory.",
  /** "1 minute", "5 minutes", "1 hour"; 0 keeps it loaded until the app quits. */
  minutes: (n: number) => (n === 0 ? "Until the app quits" : n === 60 ? "1 hour" : n === 1 ? "1 minute" : `${n} minutes`),
  runOn: "Where voice runs",
  runOnChoice: { auto: "Automatic", processor: "Processor only" },
  runOnHelp: {
    auto: "On the graphics card when it fits beside the chat model, else on the processor.",
    processor: "Slower, and leaves the graphics card to the chat model and Studio.",
  },
  folder: "Folder",
  folderIntro: "Clips and voices are kept in",
  /** The folder while none is chosen (`<home>/harnessUI/voice`). */
  defaultFolder: `${APP_NAME}/voice in your home folder`,
  changeFolder: STUDIO_SETTINGS.changeFolder,
  useDefault: "Use the default folder",
  /** Said once the folder is changed: what was made before keeps its files in the old folder
   *  (Task FW2), and deleting one there leaves its file (Task RW1) until the start-up sweep of
   *  that folder, which runs only when the app starts (Task RW4). */
  folderChanged:
    "New clips and voices go to the new folder. Those made before keep their files in the old one: they work again only when you change the folder back, and deleting one leaves its file there until the app starts with that Voice folder again.",
  yours: VOICE.voices.title,
  /** "No voices yet.", "1 voice", "2 voices". */
  count: (n: number) => (n === 0 ? VOICE.voices.none : n === 1 ? "1 voice" : `${n} voices`),
  manage: VOICE.picker.manage,
  make: VOICE.picker.make,
  // [0.5.0 A8.2] *How long a pause ends my turn*: how long Talk waits in quiet before it sends what
  // was said. A section of its own, named as the panel is (`TALK.panel`).
  talk: "Talk",
  talkPause: "How long a pause ends my turn",
  talkPauseHint: "Short sends sooner; Long waits for you to think.",
  talkPauseShort: "Short",
  talkPauseNormal: "Normal",
  talkPauseLong: "Long",
  // [0.7.0 CN3] *Read aloud on*: read chat replies on this computer or a paired one.
  readOn: "Read aloud on",
  readOnHelp: "Speak chat replies on this computer, or on a paired computer that has a voice model.",
  thisComputer: "This computer",
  microphone: "Microphone",
  microphoneHelp:
    "Used for Talk and Dictate. Automatic picks a real microphone and skips system-audio loopback sources.",
  microphoneAuto: "Automatic (physical microphone)",
  microphoneSystemAudio: "System audio",
  microphoneDisconnected: "Disconnected",
} as const;

/** Speaking instead of typing (0.4.0, roadmap B2): the microphone button in the chat box and in
 *  Voice, the hold-to-talk keys, *Turn into text* on an audio file attached in the chat, and the
 *  speech model's card in Voice → Get models. The backend's own errors keep their words
 *  (src-tauri/src/dictate/errors.rs); these are the webview's. */
export const DICTATE = {
  button: {
    speak: "Speak instead of typing",
    stop: "Stop and turn into text",
    working: "Turning your speech into text",
    /** [0.5.0 B4.1] Word drawn beside the mic in a wide box, and the accessible names in each
     *  phase so voice control ("Click Dictate") and screen readers match what is on screen. */
    word: "Dictate",
    name: "Dictate: speak instead of typing",
    nameStop: "Dictate: stop and turn into text",
    nameWorking: "Dictate: turning your speech into text",
  },
  /** The button's tooltip: the keys to hold. */
  shortcut: (mac: boolean) => `Hold ${mac ? "⌘ Shift Space" : "Ctrl Shift Space"} to speak`,
  /** The keyboard shortcut sheet's row. */
  shortcutRow: "Hold to speak instead of typing",
  /** Under the box while it records: "Listening... 0:07". */
  listening: (time: string) => `Listening... ${time}`,
  listeningHint: "Click again, or let go of the keys, to finish. Esc throws it away.",
  turning: "Turning your speech into text...",
  /** After the words land in the box. */
  checkIt: "Typed from your voice. Check it before you send.",
  limit: "Stopped at 5 minutes. Turning what you said into text.",
  needModel: (size: string) =>
    `To speak instead of typing, the app needs its speech model (${size}, free, one time). Voices in Voice let the app talk; this lets it hear you. After that it works with no internet, and your voice stays on this computer.`,
  /** The button beside `needModel`: downloads the speech model here. */
  getModel: "Get the speech model",
  /** `needModel` while no speech model is offered (the catalog has none this build can use). */
  noOffer: "Speaking instead of typing needs a speech model, and none is offered right now. Update the app and try again.",
  downloading: "The speech model is downloading. Try again once it is done.",
  /** The line while *Get the speech model* downloads it; the percent when it is known. */
  gettingModel: (percent: number | null) =>
    percent === null ? "Getting the speech model..." : `Getting the speech model... ${percent}%`,
  /** The line while the downloaded files are checked (instead of 100%). */
  checkingModel: "Checking the speech model...",
  /** The line while its download is paused; `resume` beside it goes on with it. */
  modelPaused: (percent: number | null) =>
    percent === null ? "The speech model's download is paused." : `The speech model's download is paused at ${percent}%.`,
  resume: "Resume",
  /** The line when its download failed (`why`: the error's message and next step); `tryAgain`
   *  beside it asks for it again. */
  getModelFailed: (why: string) => (why === "" ? "The speech model didn't download." : `The speech model didn't download. ${why}`),
  tryAgain: "Try again",
  /** The line once the speech model is on this computer. */
  ready: "The speech model is ready. Press the mic to speak.",
  denied: (mac: boolean) =>
    mac
      ? "harnessUI can't use the microphone. Allow it in System Settings > Privacy & Security > Microphone, then try again."
      : "harnessUI can't use the microphone. Allow it in Settings > Privacy & security > Microphone, then try again.",
  noMicrophone: "No microphone found. Plug one in and try again.",
  micBusy: "Another app is using the microphone. Close it there and try again.",
  micFailed: "The microphone didn't start. Try again.",
  dismiss: "Dismiss",
  /** An audio file attached in the chat box. */
  file: {
    /** The Attach button's tooltip, now that it takes audio too. */
    attachTitle: "Attach images, PDFs, text files or audio",
    turnIntoText: "Turn into text",
    working: "Turning into text...",
    remove: (name: string) => `Remove ${name}`,
    tooBig: (name: string) => `${name} is larger than 32 MB.`,
    tooMany: (max: number) => `${max} audio files at most. The rest were not added.`,
  },
  /** The speech model's card in Voice → Get models. */
  card: {
    title: "Speak instead of typing",
    intro: "Lets you speak instead of typing, in the chat and in Voice. Free, and it works with no internet once it is downloaded.",
    from: VOICE.card.from,
    download: VOICE.card.download,
    installed: VOICE.card.installed,
    remove: "Remove",
    removeQuestion: "Remove the speech model? Speaking instead of typing stops working until you download it again.",
  },
} as const;


/** [0.4.1] Talk mode: the talk panel's one line (store/talk.ts), what Talk needs before it
 *  starts, and why it paused. The microphone's errors keep `DICTATE`'s words. */
export const TALK = {
  /** What it is doing, one at a time. */
  checking: "Getting ready...",
  listening: "Listening",
  hearing: "Hearing you",
  turning: DICTATE.turning,
  thinking: "Thinking...",
  speaking: "Speaking",
  waiting: "Waiting for you to answer on screen",
  /** [0.5.0 A8.1] Shown in place of the line for 2.5 s when Talk dropped words it heard as likely
   *  made up (store/talk.ts). Shown on screen, never spoken. */
  notCaught: "I didn't catch that",
  /** [0.5.0 A8.3] Shown once under the panel's line the first time Talk starts on this computer. */
  headphonesTip: "Headphones work best. With speakers, speak up to interrupt.",
  /** [0.5.0 B5] Heading shown when Talk is paused; the pause sentences below no longer repeat it. */
  pausedTitle: "Paused",
  paused: "Tap the circle to talk again.",
  /** After 60 seconds with nothing said: the microphone is let go. */
  pausedIdle: "Tap the circle to talk again.",
  /** What Talk needs before it starts (the panel lists each, with its size). */
  needs: "Talk needs a few things first.",
  needSpeech: (size: string | null) =>
    size === null ? "The speech model, to hear you." : `The speech model, to hear you (${size}).`,
  needVoice: (size: string | null) =>
    size === null ? "A voice model, to answer aloud." : `A voice model, to answer aloud (${size}).`,
  needChat: "A chat model for this chat.",
  /** No speech model is offered for this build. */
  noSpeechOffer: DICTATE.noOffer,
  /** No voice model is suggested to download. */
  noVoiceOffer: "Get a voice model in Voice.",
  /** Why it paused. `why` is the engine's or the app's own words. [0.5.0 B5] */
  heardFailed: (why: string) => `Your speech could not be turned into text. ${why}`.trim(),
  /** Turning the speech into text did not answer in time (60 s). [0.5.0 B5] */
  turningTimeout: "Turning your speech into text took too long. Tap the circle to try again.",
  sendFailed: (why: string) => `The message was not sent. ${why}`.trim(),
  replyFailed: (why: string) => `The reply stopped. ${why}`.trim(),
  voiceFailed: (why: string) => `The reply could not be read aloud. ${why}`.trim(),
  /** A reply was still being written (one Talk did not send) when Talk had words to send. [0.5.0 B5] */
  busy: "A reply is still being written. Wait for it, then tap the circle.",
  /** After a pause line, when the words heard were not sent and were put in the chat box, which
   *  shows them once Talk ends (re-review N-2). */
  wordsKept: "Your words are in the chat box.",
  /** The microphone's own failures, in `DICTATE`'s words. [0.5.0 B5] */
  micFailed: (why: string) => why,
  /** The chat box's Talk button: its name and tooltip (T5), and its wide-box word (B4.1). */
  button: "Talk with the model",
  word: "Talk",
  /** The talk panel: its name for a screen reader, End, and the hint under it: Esc, and what a
   *  tap on the circle does now (interrupts the reply, or starts again). */
  panel: "Talk",
  end: "End",
  hint: "Esc to end",
  hintInterrupt: "Esc to end · Tap the circle to interrupt the reply",
  hintAgain: "Esc to end · Tap the circle to talk again",
  /** The circle's name while a tap interrupts the reply, and while a tap starts again. */
  interrupt: "Interrupt",
  again: "Talk again",
  /** A need's button: the speech model and the voice model download in place; the chat model is
   *  chosen in the model picker; with no voice model to suggest, Voice's Get models opens. */
  download: "Download",
  chooseModel: MODEL_PICKER.choose,
  /** [0.5.0 B5] Fix buttons on the paused Talk panel. */
  loadModel: "Load model",
  tryAgain: "Try again",
  /** The chat's model is chosen but not loaded (unloaded, another model loaded): load it, as the
   *  header's Load does. Its load failed: choose another, or load it again. */
  load: "Load",
  chooseOrLoad: "Choose or load a model",
  openVoice: "Open Voice",
  /** [0.5.0 A10] Under the Talk panel's line while the chat is in Full access: Talk sends what it
   *  hears without a check, and nothing asks before a command runs. */
  fullAccessWarning: "Full access is on: what Talk hears can run commands without asking.",
  /** [0.5.0 A10] Under the Talk panel's line while the chat is in Allow all. */
  allowAllWarning: "Allow all is on: what Talk hears can change files and run most commands without asking.",
  /** [0.5.0 A10] The button beside either warning: puts this chat back in Ask first. */
  askFirstHere: "Ask first for this chat",
  /** [0.6.0 D7.3] Screen-reader label for the partial live words shown under the circle. */
  liveWordsLabel: "Words heard so far",
} as const;

/** [0.7.0 D8] Voice folder ownership, Quickest for Talk, and Diagnostics Talk timings. */
export const VOICE_D8 = {
  quickestForTalk: "Quickest for Talk",
  folderWarningTitle: (appName: string) => `This Voice folder belongs to another copy of ${appName}`,
  folderWarningBody:
    "To keep that copy's clips and voices safe, nothing in this folder is cleaned up here. Take the folder over only if that copy is gone, or pick another folder.",
  useFolderHere: "Use this folder here",
  pickAnotherFolder: "Pick another folder",
  confirmTakeOver:
    "Make this the Voice folder of this copy? The other copy will then see this warning instead.",
  talkTimingsNone: "Talk has not been used since the app started.",
  talkTimingsLine: (heard: string, reply: string, spoken: string) =>
    `Last Talk turn: heard in ${heard}, reply started after ${reply}, first spoken word after ${spoken}.`,
} as const;

/** [0.7.0 C11] Voice polish: multi-speaker name tip, Save as clip, Hear a sample, live play. */
export const VOICE_POLISH = {
  namesTip: 'Tip: start lines with "Name:" to switch between your saved voices in one clip.',
  dismissTip: "Got it",
  saveAsClip: "Save as clip",
  savedAsClip: "Making a clip in Voice.",
  openVoice: "Open Voice",
  clipTooLong: "This reply is longer than 20,000 characters, which is the limit for one clip.",
  hearSample: "Hear a sample",
  stopSample: "Stop",
  sampleSentence: "Here is a quick sample of how this voice sounds.",
  playWhileMaking: "Play so far",
  stopPlaying: "Stop",
} as const;

/** [0.7.0 C12] Transcribe a recording view and unsaved-transcript quit dialog. */
export const TRANSCRIBE_WORDS = {
  button: "Transcribe",
  title: "Transcribe a recording",
  subtitle: "Turns a recording up to 3 hours (2 GB) into text or subtitles on this computer. Nothing is written to disk until you save.",
  chooseFile: "Choose a recording",
  /** While a file is held over the window. */
  dropHere: "Drop the recording to transcribe it",
  dropHint: "Drop an MP3, WAV, FLAC or OGG recording here, or choose a file.",
  cancel: "Stop",
  clear: "Start over",
  confirmDiscard: "This transcript has not been saved. Discard it?",
  saveText: "Save as text",
  saveSrt: "Save subtitles (.srt)",
  saveVtt: "Save subtitles (.vtt)",
  summariseInChat: "Summarise this in a chat",
  summarisePrompt: (text: string) => `Please summarise this transcript:\n\n${text}`,
  saved: "Transcript saved.",
  unsavedNote: "Not saved yet.",
  partial: "Part of this recording could not be read. The transcript holds what could be.",
  progress: (doneSeconds: number) => `Transcribed ${Math.floor(doneSeconds / 60)}m ${Math.floor(doneSeconds % 60)}s so far…`,
  nothingHeard: { message: "No words were found in this recording.", nextStep: "Choose a recording with someone speaking in it." },
  quitTitle: "Leave without saving this transcript?",
  quitBody: "Your transcript has not been saved yet. If you quit now, it will be lost.",
  quitKeep: "Stay and save",
  quitAnyway: "Quit anyway",
} as const;

/** [0.7.0 C21] Long documents read aloud / Audiobooks. */
export const AUDIOBOOK_WORDS = {
  button: "Read a document",
  title: "Read a document",
  subtitle: "Open an EPUB, PDF, text or Markdown file to read chapters aloud into WAV files in the background.",
  openDocument: "Open a document",
  dropHint: "Drop an EPUB, PDF, TXT or Markdown file here, or choose one.",
  chapters: "Chapters",
  pronunciations: "Say it this way",
  pronunciationFrom: "Written as",
  pronunciationTo: "Say as",
  addRule: "Add word",
  copyRulesFrom: "Copy from another document",
  start: "Start reading",
  pause: "Pause",
  resume: "Resume",
  exportChapters: "Export chapters",
  exported: (count: number) => `Exported ${count} ${count === 1 ? "chapter" : "chapters"}.`,
  deleteBook: "Delete",
  confirmDelete: "Delete this document and its generated chapter audio files?",
  noBooks: "No documents opened yet.",
  pickModel: "Choose a voice model",
  voice: "Voice",
} as const;

