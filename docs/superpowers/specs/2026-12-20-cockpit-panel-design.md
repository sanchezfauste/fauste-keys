# Cockpit panel — Design

Date: 2026-12-20. Supersedes the layout of the console panel design
(2026-12-17) for the main screen; its keys, read-out digits, solo rule
(R72) and sound stepping stay. Extends the main design spec §3.4 and
§6.1–§6.2.

## Intent

The console panel shipped, and using it showed four problems:

- **Wasted room.** The window's height is not used: the on-screen
  keyboard's height follows its width (a white key five and a half
  times as long as it is wide), so the band under it stays empty; the
  channel strips have air under their controls; their faders stand
  apart from them, and the mixer's M and S keys touch each other.
- **The state is scattered.** The chord, the bar and the tempo are in
  the read-out strip, the sounds in three separate strips, the
  registration and the setlist in two lines of their own. The
  maintainer finds the keyboard's state easier to read when it is
  gathered in **one central display**, as on a high-end arranger.
- **Every key has a lamp**, even the ones with no state (FX, Store,
  Setlists, a preset, an empty slot), so the lamps say less.
- **Section behaviour.** A main variation chosen while stopped is not
  shown; changing variation always plays a fill (`fill_on_change`, on by
  default), while a player expects a variation key to switch straight at
  the bar line and **FILL A–D** keys to play a fill into a variation.

Two visual faults come with it: a held black key (and a black key in
the chord zone) is coloured only on its top face, its front bevel and
the gap of its tilt stay black; the faders are of uneven lengths and
spacing.

The maintainer chose, between a display with button wings (**E ·
Cockpit**) and a full-width display over rows of keys (F · Wide
display), the **cockpit**.

## Goals

- A **central display** (glass, framed in a bezel) that gathers the
  state: the style and its meter, the registration last recalled, the
  MIDI and audio lamps (top bar); the chord, large; bar · beat with the
  beat lights; tempo; transpose; the section line (current → next) and
  the section cells; the three keyboard parts as **tiles** (family icon
  in its colour, sound name, family · position · octave, FX and ARP
  state chips, ◀ ▶ to step the sound; a click on the tile opens the
  picker or the organ panel, as the strip's display does today); the
  setlist and its entry and the bank (bottom bar); the setlist's ◀ ▶
  are in the performance wing only, so no two keys share a name.
- **Left wing — the style:** the style and song keys; INTRO 1–3 and
  ENDING 1–3; MAIN A–D; **FILL A–D**; BREAK and **AUTO FILL**; the
  style's PRESET 1–4.
- **Right wing — performance:** REC, MIC, editor, settings, about; the
  registration slots 1–8 (two rows of four, number and short name),
  bank ◀ ▶ +, STORE, FREEZE; PAD 1–4 and their stop; the setlist ◀ ▶
  and SETLISTS….
- **Control strip under them:** a transport block (ACMP, SYNC START,
  SYNC STOP, HARMONY; a large START/STOP; TEMPO − TAP +; TRANSPOSE − +;
  REC CHORDS, CHORD LOOP, SECTION)
  and a **fader bank** across the rest of the width: Right 1, Right 2,
  Left | the eight style parts | KBD, STYLE, MAIN. Every fader has the
  same length, the same column width and gap, and a small **strip
  display** under it with its name and value; under that, the part's
  ON key (Right 2, Left), M and S (style parts) with room between them.
- **The panel takes the height the keyboard leaves**: the display and
  the wings grow to fill it; nothing is left empty under the keyboard.
- **Lamps only on keys with a state** (see Keys).
- **FILL A–D** (rule R73) and **AUTO FILL** (the `fill_on_change`
  switch, off by default).
- **The selected main shows while stopped** (a dim green lamp).
- **Black keys coloured whole**: the held colour and the chord-zone
  tint cover the top face, the front bevel and the tilt's gap.

## Non-goals

- A touch-paged display (sound lists, mixer pages inside it): the sound
  picker, the effect and arpeggiator panels stay windows.
- Changing the stage view, the settings, the library or the editor
  windows (they keep inheriting the keys and faders).
- New engine features beyond FILL A–D and the AUTO FILL switch.
- Images: everything stays painted with egui's painter.

## Anti-goals

- A panel that does not fit 1280 × 800 at scale 1, or leaves a band
  of empty room at that size.
- A number that moves its neighbours when it changes (the read-out's
  digit cells stay).
- A state that only colour tells apart: every key keeps an accessible
  name that says its state ("Main B, selected", "Fill B, playing").
- A variation key that plays a fill the player did not ask for, with
  AUTO FILL off.

## Approaches considered

1. **E · Cockpit (chosen).** The classic arranger layout: the display in
   the centre, the style keys on its left, the performance keys on its
   right, a full-width fader bank under them. The largest display, the
   faders far apart, every function in a fixed place.
2. **F · Wide display.** A lower display across the whole width, the
   sections in one row under it, switches, registrations and a narrower
   fader bank below. Reads in one line, but the faders crowd and the
   display is short.
3. **Keep the channel console and fix its spacing.** Least work, but it
   keeps the state scattered, which is what the maintainer wants gone.

The earlier chassis mock-up (A2) was rejected for wasting room around
its display; the cockpit's display and wings are sized to the window
and grow with it.

## Design

### Layout (1280 × 800, scale 1)

```
┌ LEFT WING (292) ┐┌──────────── DISPLAY (bezel + glass) ────────────┐┌ RIGHT WING (292) ┐
│[♫ Pop Ballad ▾][Song ▾]│ ♫ Pop Ballad 4/4      Reg 2 · Ballad ● MIDI ● Audio │[REC][MIC][✎][⚙][i]│
│INTRO 1 2 3 ENDING 1 2 3│ CHORD                      │ R1 [■] Grand Piano  ◀ ▶ │REGISTRATION  Bank │
│MAIN  A  B  C  D        │ Cmaj7/E                    │    Piano·1/8·Oct 0 FX ARP│ 1 2 3 4 / 5 6 7 8 │
│FILL  A  B  C  D        │ 9 · 2 ▮▮▯▯                 │ R2 [■] Strings      ◀ ▶ │[◀][▶][+][STORE][FREEZE]│
│[BREAK] [AUTO FILL]     │ TEMPO 76 BPM  TRANSPOSE +0 │ L  [■] Fingered Bass◀ ▶ │PAD 1 2 3 4 [■]    │
│PRESET 1 2 3 4          │ SECTION Main B → C  I1 I2 A B C D E1 E2 │SETLIST [◀][▶][SETLISTS…]│
│                        │ Setlist Friday · 2 · Key of C       Bank Friday gig │                   │
└────────────────────────┘└──────────────────────────────────────────────────┘└───────────────────┘
┌ TRANSPORT ─────────────┐┌ FADER BANK ────────────────────────────────────────────────────────┐
│[ACMP][SYNC ST][SYNC SP][HARMONY]│ KEYBOARD   │ STYLE PARTS            [RESET] │ VOLUME [RESET]│
│[ ▶■ START/STOP ] TEMPO [−][TAP][+]│ ┃  ┃  ┃   │ ┃  ┃  ┃  ┃  ┃  ┃  ┃  ┃          │ ┃   ┃    ┃   │
│                  TRANSP [−][+]  │ R1 R2 L    │ Rh1 Rh2 Bass Ch1 Ch2 Pad Ph1 Ph2 │ KBD STYLE MAIN│
│                                 │    ON ON   │ M S …                           │ dB  dB   dB   │
└─────────────────────────────────┘└────────────────────────────────────────────────────────────┘
(pitch wheel) (on-screen keyboard, full width)
[Computer keyboard][Live staff]  Voices · CPU · Latency · Xruns                         [PANIC]
```

- Heights: the control strip is about 200 points; the keyboard keeps
  the height its width gives it (`board_height`) plus its handle; the
  status bar stays. **The top block (wings and display) takes all the
  height left**, with a floor of the wings' content; the display and
  the wings stretch to it, the display's chord and tiles grow with it.
- When the live staff or the song's score is shown, it sits between
  the control strip and the keyboard; the fader bank's faders shorten
  first (to a floor), then the top block (down to what its wings need
  with their keys at 32 points), then the keyboard (to its floor), and
  last the staves are drawn smaller; they are never cut. The song's score
  and the live staff together sit side by side. At 1280 × 800 a grand staff does not fit with
  every floor met, so the keyboard gives way to it.
- A larger window (from 1360 × 850 points; the stage view from
  1120 × 700) draws everything larger, so a full screen is filled rather
  than left empty; the user's scale multiplies that. What is still to
  spare goes to the wings, the fader columns and the display's read-out.
  With the staves shown, a window under 800 points high draws everything
  smaller.
- Narrower than 1280 points (the window is resizable, scale may be
  above 1): the wings keep their width, the display shrinks; the
  section cells drop first, then the tiles' FX/ARP chips.

### The display (`display`, new module; replaces `readout`)

- Painted as today's read-out glass, inside a bezel (a dark rounded
  frame with a highlight).
- **Top bar**: the style name and its meter ("4/4"); with a song in
  front, the song's title; at the right the registration last recalled
  (`recalled`), then the MIDI and audio lamps (the dots of today).
- **Left area**: CHORD caption and the chord (the current shrinking
  rule, at a larger base size that follows the display's height); bar ·
  beat in digit cells with the beat lights; TEMPO and TRANSPOSE in
  digit cells; SECTION with the line "Main B → C" and the cells; with
  a song in front, the song's bar, beat and tempo, and its lyrics (the
  current and next line) in place of the section line.
- **Right area: three tiles** (Right 1, Right 2, Left), each the full
  width of the area and a third of its height: a part bar in the
  family's colour, the part's short name, the family icon on its colour,
  the sound's name, "Family · n / count · Oct ±n", chips FX (lit when
  an insert is set, "PLUG" for a plugin part, lit while its window is
  open) and ARP (lit when on; not on Left), and ◀ ▶. A part that is off
  (Right 2, Left) draws its tile dimmed. Clicks: the tile → the picker
  (organ panel for an organ part, as today); ◀ ▶ → step the sound; FX
  → the effect panel (the plugin window for a plugin part); ARP → the
  arpeggiator panel.
- **Bottom bar**: SETLIST, its name, ◀, the entry, ▶; at the right the
  bank's name.
- Accessible names: every field keeps its name of today; the tiles
  keep the strip display's names ("Right 1: Grand Piano", the position
  label, "Previous sound for Right 1"…).

### Keys and lamps

A **lamp** (the light window) only on keys that show a state:

| Lamp | Keys |
|---|---|
| Section state | INTRO, MAIN, FILL, BREAK, ENDING (green playing, amber next, dim green: MAIN selected while stopped) |
| Switch | ACMP, SYNC START, SYNC STOP, HARMONY, AUTO FILL, ON (Right 2, Left), FREEZE (on when any group is frozen), STORE (on in store mode), COMPUTER KEYBOARD, LIVE STAFF, REC, MIC |
| Running | START/STOP, the song's play |
| Part | M (red), S (blue) |
| Registration slot | green on the slot last recalled in this bank |
| Pad | green playing, amber waiting |

**No lamp** (an action key): the style and song keys, PRESET 1–4, the
◀ ▶ + steppers, TAP, − +, SETLISTS…, RESET, the pads' stop, PANIC, the
editor, settings and about keys.

A new look, `Look::Selected`, draws the lamp in a dim green (the
playing green at about 40 %) without blinking.

### Sections: FILL A–D and AUTO FILL

- **R73** **Fill to a variation** (`Request::FillTo(v)`, the FILL A–D
  keys): while running a main, it plays the fill toward `v` — the fill
  chosen as R20 chooses it for target `v`, placed as R20 places it —
  and then Main `v`; `v` becomes the selected variation. The same as a
  variation change of R16 with `fill_on_change` on, whatever that
  setting is. When the style has no fill at all, it changes variation
  as R16 does with no fill. While stopped, during an intro or an
  ending, it only selects `v` (as a variation press does). While a fill
  plays or waits, it retargets that fill to `v` (no second fill). A
  pending ending survives it.
- `fill_on_change`'s default becomes **off**: a MAIN key switches at
  the next bar line with no fill. A configuration that stored `true`
  keeps it.
- `ControlAction::FillTo(Variation)` (bindable, learnable, a computer
  key; no default key) and `ControlAction::AutoFill` (toggles
  `arranger.fill_on_change`, as `Harmony` toggles harmony; no default
  key). `ControlAction::Fill` (fill toward the variation being played)
  stays, with its F5 key, for pedals.
- The FILL A–D keys: FILL X is enabled when the style has Main X and
  at least one fill (as MAIN X is enabled when it has Main X); it is
  green while the section playing is X's own fill (`Fill In XX`), amber
  while that fill waits for the bar line (the fill R20 picks for a
  target without its own fill lights the key of its letter). BREAK as
  today.
- MAIN X while stopped shows `Look::Selected` when X is the selected
  variation (`TransportView::variation`), named "Main X, selected".

### Fader bank (`parts` and `fader`)

- One column per fader, all of one width (44 points) and one gap
  (8 points between columns, 16 and a divider between groups): the
  fader, the strip display (a small glass cell: short name, value — the
  volume 0–127 for parts, dB for the group and master volumes — in
  digit cells), and under it the column's keys: ON for Right 2 and Left
  (Right 1 has none), M and S for a style part (each 20 points wide
  with 4 points between them).
- The fader length is the bank's height less its header, the strip
  display and the keys, the same for every column.
- RESET for the style parts' and for the volumes' groups in their
  headers, as today. Double-click on a style part's fader gives it back
  to the style, as today.
- With a song in front, the style parts' group becomes the song's
  channels that have notes (M and S per channel, as today's song
  strip), columns narrowing (to 34 points) when more than eight do; the
  song's mix reset in that group's header.

### Song front

- Left wing: the song transport (stop, bar back, play/pause, bar
  forward), "Bar n / N", the seek bar, the song's tempo ratio − % +,
  the score toggle, the STYLE key (back to the style), in place of the
  section keys.
- The display shows the song (title, bar, beat, tempo, lyrics); the
  fader bank shows its channels; the song's score shows over the
  keyboard (as the live staff).

### Black keys

- A black key's colour (held, chord-zone tint) applies to its whole
  body: the top face, the front slope (a darker shade of the same
  colour, never black) and, while it tilts, the gap at its front is the
  slope's shade rather than the case colour.

## Constraints

- The UI thread never blocks; everything drawn comes from the snapshot
  and the telemetry.
- Layout sizes are drawing constants, not configuration.
- Strings are Fluent messages in every locale; existing accessible
  names stay, so the interface tests keep finding every control; new
  keys get names of their own.
- `Transport::request` stays allocation-free (R73 is a pure state
  change).

## Left to the builder

- Exact sizes, colours and spacing within the mock-up's look
  (`.superpowers/brainstorm/…/display-v3.html`, option E).
- How the top block's extra height is shared between the chord and the
  tiles.
