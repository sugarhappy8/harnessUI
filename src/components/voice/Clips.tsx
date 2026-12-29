import { useEffect, useMemo, useRef, useState } from "react";
import { VOICE } from "../../lib/words";
import { useStudio } from "../../store/studio";
import { forgotten, useVoice } from "../../store/voice";
import { ListMotion } from "../light/ListMotion";
import { CARD_BUTTON } from "../studio/styles";
import { ClipCard } from "./ClipCard";
import { NothingMade } from "./EmptyStates";

// Voice's clips (0.3.0 Task W2, design 6.1): each clip a card (ClipCard.tsx), newest first, as
// the backend pages them; before any is made, "Nothing made yet." in the middle of the page, as
// Studio's empty states sit. The backend pages clips 30 at a time: while an older page exists,
// *Show older* under the cards reads it and adds its clips below (also when every clip shown
// was deleted: the page never says nothing was made while older clips exist). A page that
// cannot be read is said on the section's banner, and the button stays to be pressed again.
// A clip cancelled before any piece was made has no card: the backend forgot it (`forgotten`).
// A delete that left the clip's sound file is said over the cards, since its card is gone: a
// clip made in an earlier Voice folder keeps its file there (Task RW1). The line goes when the
// page closes (Voice left for the chat or Studio, or Get models opened) and when the Voice
// folder changes (the store), since it spoke of a delete in the folder before (Task RW3).

/** The clips, newest first, with *Show older* while there are older ones. */
export function Clips() {
  const held = useVoice((s) => s.clips);
  const clips = useMemo(() => held.filter((c) => !forgotten(c)), [held]);
  const more = useVoice((s) => s.next !== null);
  const deletedSound = useVoice((s) => s.deletedSound);
  // Voice stays mounted while the chat or Studio is shown: leaving it closes this page too.
  const shown = useStudio((s) => s.view === "voice");
  useEffect(() => {
    if (!shown) useVoice.getState().forgetDeletedSound();
  }, [shown]);
  useEffect(() => () => useVoice.getState().forgetDeletedSound(), []);
  // The older page on its way: the button waits, so each page is read once however fast it is
  // pressed (the ref: two presses before the button is drawn again).
  const [reading, setReading] = useState(false);
  const asked = useRef(false);

  const showOlder = () => {
    if (asked.current) return;
    asked.current = true;
    const voice = useVoice.getState();
    setReading(true);
    voice
      .loadMoreClips()
      .catch(voice.fail)
      .finally(() => {
        asked.current = false;
        setReading(false);
      });
  };
  const none = clips.length === 0 && !more;
  const list = useRef<HTMLElement>(null);

  return (
    <section
      ref={list}
      aria-label={VOICE.clips.title}
      data-voice-clips
      // With no clip, the card sits in the middle of the page, narrower, as Studio's does.
      className={none ? "mx-auto my-auto w-full max-w-2xl" : "relative flex flex-col gap-3"}
    >
      {deletedSound !== null && (
        <p role="status" data-clip-deleted={deletedSound} className="text-xs text-fg-muted">
          {deletedSound === "notFound" ? VOICE.clip.soundNotFound : VOICE.clip.soundNotRemoved}
        </p>
      )}
      <ListMotion list={list} items={clips.map((c) => c.id)} />
      {none ? <NothingMade /> : clips.map((clip) => <ClipCard key={clip.id} clip={clip} />)}
      {more && (
        <button type="button" className={`${CARD_BUTTON} self-center`} disabled={reading} onClick={showOlder}>
          {VOICE.clips.showOlder}
        </button>
      )}
    </section>
  );
}
