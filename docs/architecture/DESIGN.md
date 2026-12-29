# The look: Living Light

One idea carries the whole app. The logo is two panes of glass, one in front of the other. A light stands to the upper left of them and falls through onto the wall behind the work. **What is in the shade is cool, what is in the light is warm, and only the model makes light.** By day it is the sun, by night a lamp.

Where things live:

| What | Where |
|---|---|
| Colour, shadow and length tokens, type sizes, buttons, chat text | `src/styles.css` |
| The room, the light, lit and cut surfaces | `src/styles/light.css` |
| Everything that moves | `src/styles/motion.css`, `src/lib/motion.ts` |
| Drawings, icon tiles, meters, waveforms | `src/styles/graphics.css` |
| The components of the kit | `src/components/light/` |
| The light's own shapes (sun, sky, grain; both themes) | `src/styles/light/*.svg` |

## Tokens

Every colour comes from a token. The dark ones stand twice in `styles.css` (picked, and by the system); `styles.test.ts` fails if the two differ.

| Token (Tailwind name) | Use |
|---|---|
| `--bg`, `--bg-subtle`, `--bg-muted`, `--surface` (`bg-bg`, `bg-bg-subtle`, `bg-bg-muted`, `bg-surface`) | page, quiet panel, hover and chips, what stands in front |
| `--side`, `--side-near`, `--wall` | the shaded wall beside the window, the wall itself: used through `.side-wall`, `.stage` |
| `--fg`, `--fg-muted` | words. In `.stage` the grey words are `--muted-in-light` by themselves, so they read over the lamp |
| `--accent` (`text-accent`, `border-accent`) | chosen, or can be followed. Petrol by day, sky by night |
| `--lamp` (`bg-lamp`) | light only: the sill, the open row, the caret, a question that waits. Never words, never a button |
| `--lit-ink` (`text-lit-ink`) | the lamp's colour where it is a thin mark that must be seen (3:1). Never small words |
| `--action-hi`, `--action-lo`, `--action-fg` | the main action, through `.btn-primary`. Petrol by day, sky by night, as the accent: amber says what the model does and is never something to press |
| `--row-lit`, `--lit-edge` | ground and edge of what lies in the lamp's light, through `.row-lit` and `.slab-lit` |
| `--chip`, `--chip-hover` | a soft pill on a card, through `.chip` |
| `--pop`, `--pop-lit`, `--pop-edge` | what floats over everything. Inside `.shadow-pop`, `--surface` and its edge are these by themselves |
| `--dim` | what lies between the app and a dialog. Neutral, and the room's light goes down with it |
| `--lit-from`, `--lit-to`, `--groove` | how far something has come, and the cut it runs in |
| `--wave` | sound that was not played yet |
| `--success`, `--warning`, `--danger`, `--danger-fg` | how something went. 4.5:1 on every ground, the sidebar included |
| `--focus` | the ring of whatever has the keyboard |
| `--pane-*` | the panes of the drawings |
| `--awake`, `--by-chat`, `--by-chat-spoken`, `--by-work`, `--by-narrow` | how much light reaches the wall: the model ready, behind a chat, behind it while words come, behind Studio and Voice, on a narrow wall. A brighter one is measured with the smallest grey words first |
| `--shadow-soft`, `--shadow-sm`, `--shadow-md`, `--shadow-float` (`shadow-soft` and so on) | how far something stands off the wall. The light is upper left, so shadows fall lower right |
| `--t-press` 90, `--t-quick` 140, `--t-base` 200, `--t-slow` 280 ms | lengths, the same as `MOTION` in `lib/motion.ts` |
| `--ease-out`, `--ease-in-out`, `--ease-spring`, `--ease-light` | arrives, goes from place to place, small marks, light on the wall |

Sizes of words: `text-hero` (one a screen), `text-view-title`, `text-title` (a dialog, an empty place), `text-section`, `text-body`, `text-meta`. In rem, 0.75rem or more, never in pixels: people set the text from 90 to 150 %. Lucide's icons grow with it (`styles.css`), so their `size` is what they have at 100 %.

## Surfaces

Choose by what the thing is, not by how it should look.

| Class | It is |
|---|---|
| `.stage` with `<RoomLight room="chat" />` first in it | a section: the wall the light falls on |
| `SECTION_BAR` (`ui/styles.ts`) | the header of a section: `.glass`, `.sill` and one height, 3.25rem, in all three. One row at every width and text size: names give way to icons with a tip, then the search box shrinks. What comes and goes in it never changes that |
| `.sill` | the line under it, the ledge the light comes in over: how the model is, below |
| `.slab` | a card, in front of the wall, its upper left edge lit. It has its own edge: a border utility on it does nothing |
| `.slab-lit` | a card the light rests on, the lamp at its side: a model in memory, a question that waits. One or two on a screen |
| `.raised` | a button or tile that is not the main action. `aria-pressed` gives it the accent |
| `.chip` | a soft pill on a card |
| `.tint` | a word marked off from its line on any ground: code in a sentence, a count, a state |
| `.niche`, `.groove`, `.track` | cut into the wall: whatever is typed into (a field, a search box, a text area), a row of tabs, what a bar runs in |
| `.side-wall` | a list beside the work, in the shade |
| `.row-lit` | the open row of a list, the lamp at its side |
| `.choice`, `.choice-lit` | a card that is one of several answers, and the chosen one |
| `.dialog-bar` | the title bar of a dialog that has a close button, its title in `text-title`. A short question without one has no bar |
| `.voice-orb` | the round button of Talk and Hands free: its light by `data-tone` |
| `.said` | what the person wrote |
| `.facts` | small facts about one thing in one line, a dot between two, none left hanging where it wraps |
| `fade-ends`, `fade-foot` | on what scrolls: its cut ends go into the shade. The content has as much room there (`pb-7`), so its last line is never in it for good. Not in a box lower than 28rem |
| `.btn-primary` | the main action. One a view, two at the most. In a list of cards only the recommended one, the rest `.raised` |

Whatever has the keyboard shows it. Components take `FOCUS_RING` or `FIELD_FOCUS` (`ui/styles.ts`); those draw with a shadow, which a surface's own shadow would hide, so the surfaces themselves have an outline (`:focus-visible` in `light.css`; a search box has it round the whole `.niche`). A new surface with a shadow goes into that list: `styles.test.ts` fails until it does.

## The light

`data-light` on the app's root is one word from `useLight()`, and the wall, the sill and the mark follow. Nothing else changes the light, and all of it is said in words too. In the chat it is about the open chat's own model, in Studio and Voice about what is made there.

| `data-light` | When | The wall | The sill |
|---|---|---|---|
| `asleep` | the model is not in memory | low, cool, faint | dark |
| `waking` | it is loading | warmth comes up with the real share | as long as the share |
| `awake` | ready | daylight, or the lamp | whole, faint |
| `thinking` | a reply asked for, no words yet | cool and clear | whole, the accent |
| `speaking` | words are coming | full and warm | whole, bright |
| `asking` | it waits for an answer | warm, half as strong | half |
| `making` | a picture, a clip, a voice | warm | as long as the share |
| `failed` | it did not load | nearly dark | short and red |

`useShare(light)` is that share, 0 to 1, given as `--loaded` with `data-share`; `null` while nobody can say, and only then a glint goes along the sill. The two temperatures never mix at half strength (amber over blue is olive): the old one goes in 240 ms, then the new one comes.

## Motion

1. Only `transform` and `opacity` move. A one-off opening may move a grid row or a clip.
2. An idle screen has **no** running animation, and a model that waits for an answer is idle. The graphics card belongs to the model. While it writes, one thing moves: the caret.
3. What keeps moving does so because something is happening, and says what. It stops while the window is not seen (`data-window-hidden`).
4. What the person did has happened by the time it is drawn. Nothing waits for a movement, nothing takes the keyboard or the pointer meanwhile.
5. Entrances and one-off marks (a tick, a star, a ring) take 120 to 280 ms and play once for each thing: `lib/motion.ts` marks what has come with `data-entered`, and a section that is hidden and shown again keeps still. Lists do not come in one row after another.
6. Text that is being written is never moved, faded or measured for effect.
7. With less motion asked for, everything is at its place at once and says the same.
8. Menus and dialogs of Radix move as they open and never as they close (a closing one would keep the page blocked).

Code that moves something calls `move()`; it does nothing where nothing should move:

```ts
import { EASE, MOTION, move } from "../../lib/motion";
move(el, [{ opacity: 0 }, { opacity: 1 }], { ms: MOTION.quick, ease: EASE.out, name: "note" });
```

## The kit

### A list whose rows come, go and change places

The rows carry `data-item`, the list is `relative`. `still` while the whole list changes (a search), `limit` for very long ones. What goes fades as a copy without words or keyboard: it stands before the last row, so `first:` and `last:` rules keep to the real rows, and it keeps the `data-` words that colour it.

```tsx
<ul ref={list} className="relative">
  {files.map((f) => <li key={f.id} data-item={f.id}>…</li>)}
</ul>
<ListMotion list={list} items={files.map((f) => f.id)} still={searching} />
```

### The light on what is chosen

First in a `relative isolate` box; the choices have no ground of their own. It finds the chosen one by `aria-selected`, `aria-pressed`, `aria-current` or `data-state`. `lit-slab` for tabs, `lit-row` for a list of pages, `lit-chip` for chips.

```tsx
<div ref={box} role="tablist" className="niche relative isolate flex gap-0.5 rounded-lg p-0.5">
  <MovingLight within={box} watch={tab} className="lit-slab" />
  {tabs.map((t) => <button role="tab" aria-selected={t === tab} …>{t}</button>)}
</div>
```

`ui/ChipGroup` and `KindTabs` have it built in.

### Opening and closing

`<Reveal open={open}>…</Reveal>`: not on the page while closed. The button outside says `aria-expanded`. A plain `<details>` brings in what it holds by itself.

### Numbers and short words that change

`<Changing value={count} />`. Words are right at once; quick changes in a row move once. Not for counters that run (tokens a second).

### How far something has come

```tsx
<Progress value={done / total} label="Downloading Qwen3 8B" />          // named: read out
<Progress value={null} label={words} />                                  // nobody can say how far
<Progress value={0.4} state="paused" />                                  // beside words that say it
```

The bar shows what is really there and never runs ahead. Its sheen moves only while the value keeps coming.

### How something went

`<DoneMark draw={useJustHappened(done)} />`, `<FailedMark draw={…} />`: drawn once when it happens in front of the person, simply there otherwise. `<WorkingRing />` is the lamp's ring round a button that can stop the work (it comes on and stands still), `<SoundBars />` is for sound being made: with `level` the bars stand as high as the sound is, with `ink` they take the colour of the words. A thing that failed is led by `<IconTile icon={CircleAlert} tone="danger" size="sm" />`, on the same card as before. All are pictures: words or an accessible name say the same.

### Copied

```tsx
const [copied, flash] = useCopied();
<button onClick={() => void copy(text).then(() => flash(id))}>
  <CopyMark copied={copied === id} /> {copied === id ? WORDS.copied : WORDS.copy}
</button>
```

Every Copy button has these two, so all of them say it for as long.

### How well a model fits

`<FitGauge verdict="yellow" />` (`FitBadge.tsx`): three bars, three, two or one of them lit. A word stands beside it, always. There is no other mark for a fit.

### Loading

`<Skeleton className="h-4 w-40" />`, `<SkeletonLines lines={3} />`: the shape of what comes, unseen for the first 150 ms. Only while something is on its way: once a read has failed, the shape goes and stays away, also after its message was dismissed. `rests` is for what may never answer: its sheen stops after some ten seconds.

### Files held over the window

```tsx
const over = useFilesOver(place, busy);
<div ref={place} className="relative">… <DropVeil over={over} label={WORDS.dropHere} /></div>
```

### By class alone

| Class | For |
|---|---|
| `enter`, `enter-fade` | one card or notice that appears. Once for each: `data-entered` marks it, so a section that is shown again does not bring everything in again |
| `ring-once` | on the mark of something that waits for the person: one ring goes out from it as it comes |
| `chat-live` | on a reply that is being written: the caret stands right after its last word |
| `developing` with `<i />` in it, then `exposed` | a picture being made at its final size, the light climbing with `--done`; the finished one comes out of the light |
| `toast-in` | a notice that floats over a corner |
| `swap-in` | an icon that takes another's place in a button (give it a `key`) |
| `pop-on` | a tick, a dot, a star that comes on |
| `only-press` | a button that turns from `.btn-primary` into a quiet one and back |
| `lift` | a card or tile that opens something |

Buttons press by themselves (`styles.css`). `useSectionArrival(stage, order)` brings in a section from its side, `useSideMove(row, stage, open, askedRef)` slides the chat list in and out when the person asked for it (`askedRef.current = sideWidth(row)` just before), `useGlide(ref, key)` carries one box from page to page, `runGlint(el)` answers a sent message, `switchTheme(choice)` has the other theme there at once under the old one's shade, which goes and takes no press.

## Drawings and icons

There is one kind of drawing: the two panes, which become what the place is for. Never add a second style, a stock picture or an emoji.

```tsx
<EmptyPanel scene="search" title={WORDS.none} actions={<button …>{WORDS.clear}</button>}>
  {WORDS.tryOther}
</EmptyPanel>
```

`<Scene name size still />` is the drawing alone. Names: `welcome`, `chat`, `search`, `pictures`, `video`, `voice`, `downloads`, `computers`, `schedule`, `library`, `tools`, `compare`, `documents`, `steps`, and two where no light comes through, `error` and `offline`. Large (`lg`) where the page is empty, `md` in a panel, `sm` beside words. A new one is an entry in `DRAWINGS`: two or three strokes of 3 on the near pane, one or two on the far one.

Icons are lucide's. In buttons and rows they stay bare. One that leads a card or a notice stands in `<IconTile icon={HardDrive} tone="accent" />`: `plain` for a thing, `accent` for an offer, `lamp` for the model, `success`, `warning`, `danger` for how it went. No stars, wands or sparkles for the model's work: use the thing it makes.

`<Meter value={0.4} model={0.3} />` is a quiet reading beside its figure, the model's part of it lit; `value={null}` is a reading nobody has. `.meter-wide` is one over a whole card, for what fills a disk. `ClipWave` with `useClipPeaks` draws a clip's sound: worked out once in the browser, only for clips on screen of up to three minutes; without it the plain bar stays.

## Settings pages

A page is `settings/SettingsPage.tsx`: its icon (`settings/icons.ts`), title and one line, then sections with an `h3` in `text-section`, a groove between two. Cards only for things (a server, a model), not round a section.

| Part | For |
|---|---|
| `Fold` (`SettingsPage.tsx`) | what few people change: a `<details>` with the turning chevron, closed |
| `StatusPill` (`parts.tsx`) | how one thing is, beside its name |
| `PageNotice` (`parts.tsx`) | a notice or a question on the page. An error is an `ErrorBanner` |
| `MAIN_BUTTON`, `LINE_BUTTON`, `DANGER_BUTTON` (`styles.ts`) | the page's one filled button, a quiet one on a line (Add… too, its icon in the accent), the one that deletes |

## Do and do not

- Do let the wall be empty. Do not fill it with cards: a rule or a gap is often enough.
- Do put warmth only where there is light. Do not use amber as a decoration, or for a warning (`--warning` is its own colour).
- Do take a surface class. Do not write a shadow, a gradient or a hex colour in a component.
- Do keep a place for what comes and goes beside the work (a reply's figures, the usage line, a state in the header). Do not let it move what is being read.
- Do say it in words too. A colour, a mark or a movement alone says nothing to many people.
- Do measure words over the light in both themes, also while the model speaks: that is when it is brightest.
- Do not animate width, height, top, left, filter, box-shadow or a background's place.
- Do not blur what moves, and do not lay more than one blur over another.

Tests: `styles.test.ts` (contrast, both dark blocks, sizes), `components/light/light.test.tsx` (the kit), `lib/motion.test.ts`. jsdom moves nothing; `components/light/testing.ts` has a stand-in for tests of movements.
