import { BookOpen, Cpu, Download, FileAudio, PanelLeft } from "lucide-react";
import { AUDIOBOOK_WORDS, STUDIO_BAR, TRANSCRIBE_WORDS, VOICE, VOICE_NAV } from "../../lib/words";
import { processorNote, useVoice, type VoiceFullView } from "../../store/voice";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

// Voice's top bar (0.3.0 Task W1, design 6.1), drawn as Studio's is (studio/TopBar.tsx): the
// button that shows or hides the chat list, the title, and *Get models*, which reads as pressed
// while that view is open (pressed again, it goes back). The voice picker and the model chip
// join it with the composer (Task W2). Under the bar, one line says why Voice runs on the
// processor, while it does although this computer has a graphics card (design 6.2).

const TOP_VIEW_BUTTON = `ml-1 flex h-8 shrink-0 items-center gap-1.5 rounded-lg border border-border bg-surface px-2.5 text-sm font-medium whitespace-nowrap shadow-soft hover:border-border-strong hover:bg-bg-muted aria-pressed:border-accent/40 aria-pressed:bg-accent/10 aria-pressed:text-accent aria-pressed:shadow-none ${FOCUS_RING}`;

/** The title and full-view buttons (*Transcribe*, *Read a document*, *Get models*). */
export function TopBar() {
  return (
    <header className="glass @container z-10 flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-border px-3 py-2">
      {/* At the window's smallest the chat list leaves Voice's column little room. */}
      <Tip content={STUDIO_BAR.chatList} side="bottom">
        <button
          type="button"
          aria-label={STUDIO_BAR.chatList}
          onClick={() => window.dispatchEvent(new Event("app:toggle-sidebar"))}
          className={`rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
        >
          <PanelLeft size={16} aria-hidden />
        </button>
      </Tip>
      <h1 className="mr-1 text-title">{VOICE_NAV.name}</h1>
      <div className="ml-auto flex min-w-0 flex-wrap items-center gap-1">
        <ViewToggle view="transcribe" label={TRANSCRIBE_WORDS.button} icon={<FileAudio size={15} aria-hidden className="text-accent" />} attr="data-voice-transcribe-button" />
        <ViewToggle view="books" label={AUDIOBOOK_WORDS.button} icon={<BookOpen size={15} aria-hidden className="text-accent" />} attr="data-voice-books-button" />
        <GetModels />
      </div>
    </header>
  );
}

function ViewToggle(props: { view: Exclude<VoiceFullView, null>; label: string; icon: React.ReactNode; attr: string }) {
  const showFullView = useVoice((s) => s.showFullView);
  const open = useVoice((s) => s.fullView === props.view);
  return (
    <button
      type="button"
      {...{ [props.attr]: "" }}
      aria-pressed={open}
      onClick={() => showFullView(open ? null : props.view)}
      className={TOP_VIEW_BUTTON}
    >
      {props.icon}
      {props.label}
    </button>
  );
}

/** *Get models*: the view to find and download voice models; pressed while it is open, and
 *  pressed again it goes back to the clips. */
function GetModels() {
  const showGetModels = useVoice((s) => s.showGetModels);
  const open = useVoice((s) => s.getModelsOpen);
  return (
    <button
      type="button"
      data-voice-get-models-button
      aria-pressed={open}
      onClick={() => showGetModels(!open)}
      className={TOP_VIEW_BUTTON}
    >
      <Download size={15} aria-hidden className="text-accent" />
      {VOICE.getModels.title}
    </button>
  );
}

/** Under the top bar: why Voice runs on the processor, in one line, while the engine does. */
export function ProcessorNote() {
  const note = useVoice((s) => processorNote(s.engine));
  if (note === null) return null;
  return (
    <p
      role="status"
      data-processor-note
      className="flex items-start gap-2 border-b border-border bg-surface/60 px-4 py-1.5 text-sm text-fg-muted"
    >
      <Cpu size={15} aria-hidden className="mt-0.5 shrink-0" />
      <span className="min-w-0">{note}</span>
    </p>
  );
}
