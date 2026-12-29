import { useRef } from "react";
import { BookOpen, Cpu, Download, FileAudio, PanelLeft } from "lucide-react";
import { useWide } from "../../lib/useWide";
import { AUDIOBOOK_WORDS, STUDIO_BAR, TRANSCRIBE_WORDS, VOICE, VOICE_NAV } from "../../lib/words";
import { processorNote, useVoice, type VoiceFullView } from "../../store/voice";
import { FOCUS_RING, SECTION_BAR } from "../ui/styles";
import { Tip } from "../ui/Tip";

// Voice's top bar (0.3.0 Task W1, design 6.1), drawn as Studio's is (studio/TopBar.tsx): the
// button that shows or hides the chat list, the title, and *Get models*, which reads as pressed
// while that view is open (pressed again, it goes back). The voice picker and the model chip
// join it with the composer (Task W2). Under the bar, one line says why Voice runs on the
// processor, while it does although this computer has a graphics card (design 6.2).

const TOP_VIEW_BUTTON = `ml-1 flex h-8 shrink-0 items-center gap-1.5 raised rounded-lg px-2.5 text-sm font-medium whitespace-nowrap ${FOCUS_RING}`;

/** Under this width the three buttons are their icons alone, with their names in a tip, so the bar
 *  is one row at every width and text size. */
const NAMED_REM = 36;

/** The title and full-view buttons (*Transcribe*, *Read a document*, *Get models*). */
export function TopBar() {
  const bar = useRef<HTMLElement>(null);
  const named = useWide(bar, NAMED_REM, true);
  return (
    <header ref={bar} className={`${SECTION_BAR} gap-2`}>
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
      <h1 className="mr-1 text-view-title">{VOICE_NAV.name}</h1>
      <div className="ml-auto flex shrink-0 items-center gap-1">
        <ViewToggle named={named} view="transcribe" label={TRANSCRIBE_WORDS.button} icon={<FileAudio size={15} aria-hidden className="text-accent" />} attr="data-voice-transcribe-button" />
        <ViewToggle named={named} view="books" label={AUDIOBOOK_WORDS.button} icon={<BookOpen size={15} aria-hidden className="text-accent" />} attr="data-voice-books-button" />
        <GetModels named={named} />
      </div>
    </header>
  );
}

function ViewToggle(props: { view: Exclude<VoiceFullView, null>; label: string; icon: React.ReactNode; named: boolean; attr: string }) {
  const showFullView = useVoice((s) => s.showFullView);
  const open = useVoice((s) => s.fullView === props.view);
  return (
    <Tip content={props.named ? undefined : props.label}>
      <button
        type="button"
        {...{ [props.attr]: "" }}
        aria-pressed={open}
        onClick={() => showFullView(open ? null : props.view)}
        className={TOP_VIEW_BUTTON}
      >
        {props.icon}
        <span className={props.named ? undefined : "sr-only"}>{props.label}</span>
      </button>
    </Tip>
  );
}

/** *Get models*: the view to find and download voice models; pressed while it is open, and
 *  pressed again it goes back to the clips. */
function GetModels(props: { named: boolean }) {
  const showGetModels = useVoice((s) => s.showGetModels);
  const open = useVoice((s) => s.getModelsOpen);
  return (
    <Tip content={props.named ? undefined : VOICE.getModels.title}>
      <button
        type="button"
        data-voice-get-models-button
        aria-pressed={open}
        onClick={() => showGetModels(!open)}
        className={TOP_VIEW_BUTTON}
      >
        <Download size={15} aria-hidden className="text-accent" />
        <span className={props.named ? undefined : "sr-only"}>{VOICE.getModels.title}</span>
      </button>
    </Tip>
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
