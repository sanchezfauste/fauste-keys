# Console panel — Design

Date: 2026-12-17. Extends the main design spec §3.4 and §6.1–§6.2, and
the part mixer design (the channel strip).

## Intent

The main screen should read like the panel of a premium instrument, not
like a form of flat buttons. Two problems drive it:

- **What is playing is hard to see.** The chord and the bar are small
  labels among buttons, and the numbers that change while playing
  (tempo, bar and beat, transpose) are proportional text in a flowing
  row: when a digit changes, everything after it moves. It looks
  unfinished.
- **The panel has no hierarchy.** Every control is the same flat button;
  nothing looks like hardware, and the stop icon is an outline.

The maintainer chose, among several mock-ups (a chassis with a central
colour display, a studio strip, a display-first workstation, and a
channel console), the **channel console**: no central screen; a
**read-out strip** across the top shows the chord large, the bar and
beat with beat lights, the tempo, the sections and the transpose; every
keyboard part is a **channel strip** with its own small display, sound
stepping arrows and a fader; the style parts sit beside it as a mixer
with mute and solo. Buttons are **hardware keys with a light window**
(a lit bar inside the top of the cap) in the state's colour.

## Goals

- A **read-out** across the top, in a recessed glass panel, of fixed
  fields that never move: chord (large), bar · beat with one light per
  beat of the bar, tempo (−, +, Tap beside it), section (current →
  next, and the style's sections as a row of small cells lit by state),
  transpose (−, +). Digits are drawn in fixed cells (tabular figures),
  so a changing number moves nothing.
- **Keys**: every panel button is drawn as a key: a bevelled cap lit
  from above, a drop shadow, and — for keys that have a state — a light
  window across the top of the cap, dark when off, lit in the state's
  colour (green playing, amber next and blinking with the beat, accent
  for a switch that is on, red for Start/Stop while running, blue for
  solo, red for mute). Action keys (steppers, arrows, Tap, Reset, Panic)
  have no window.
- **Filled transport icons**: play and stop are drawn from the filled
  icon set (Start/Stop shows both, the pads' stop is a filled square).
- **Channel strips** for Right 1, Right 2 and Left: a small display
  (the sound's family icon in its colour, the sound's name, its family
  and position "Strings · 3 / 12"), a click on it opens the sound
  picker (the organ panel for an organ part, as today); ◀ ▶ step to the
  previous or next sound and it plays at once; FX (or the plugin window
  key for a plugin part) and ARP (not on Left); the octave with − and +;
  ON in the strip's header (Right 2 and Left, as today); a vertical
  fader for the part's volume.
- **The mixer**: the eight style parts, each with its name, a fader,
  and M (mute) and S (solo) keys under it; then the keyboard, style
  and master volumes as faders with their level in dB; and Reset
  beside each band, as today.
- **Solo for style parts**: a style part can be soloed; while any part
  is soloed, only soloed parts sound (mutes still apply to them).
- **The performance lines**: the registration bank with its arrows,
  slots 1–8, Store and Freeze on one line and the setlist line under it
  (one row does not fit eight slots at 1280 points); the four pads and
  their stop close the transport row at its right end.
- The **computer keyboard** and **live staff** switches move into the
  status bar's left end; the edit, settings and about icons, REC and MIC
  move to the right end of the read-out row. The app-name label goes
  (the window title carries it).

## Non-goals

- A central display with pages (sound lists, mixer pages): the sound
  picker stays a window.
- Solo stored in registrations, bound to MIDI controls or computer keys
  (it can come later; mutes stay what registrations store).
- Mute or solo for keyboard parts: their ON switch is their mute, and a
  soloed hand part has no use while playing live.
- Changing the stage view's layout (it inherits the new keys) or the
  settings, library, editor windows (they inherit the keys and faders).
- Images: everything is painted with egui's painter, as the keyboard
  and the pitch wheel are.

## Anti-goals

- A number that moves its neighbours when it changes.
- A lit state that only colour tells apart from another: every state
  keeps its accessible name ("Main B, playing", "Bass, soloed").
- A panel that no longer fits 1280 × 800 at scale 1.

## Approaches considered

1. **Chassis with a central colour display** — the most "instrument";
   rejected by the maintainer: it wastes room around the display.
2. **Studio strip** — a wide read-out over a flat plugin panel; its
   lit-cap buttons were liked, the rest less.
3. **Display first** — a large touch display with pages; the biggest
   change, and the sound lists would live inside it.
4. **Channel console (chosen).** No central display; the read-out strip
   carries what must be read at a glance, and each part is a channel
   with its own display. Dense, direct for rehearsing (step through the
   trumpets while playing), and every function of today keeps a place.

Key lighting: an LED above the key, a backlit translucent cap, or a
**light window inside the cap** — the maintainer chose the window.

## Design

### Layout (1280 × 800, scale 1)

```
┌ [Style ▾] ┐┌ CHORD │ BAR·BEAT │ TEMPO   │ SECTION            │ TRANSP ┐ [REC][MIC][✎][⚙][i]
│ [Song ▾]  ││ Cmaj7 │ 9 · 2    │ 76 BPM  │ Main B → C         │ +0     │       ● MIDI ● Audio
└───────────┘│ /E    │ ▮▮▯▯     │ [−][+][Tap] I1 I2 A B C D E1 │ [−][+] │
             └───────────────────────────────────────────────────────────┘
INTRO 1 2 3  MAIN A B C D  FILL BREAK  ENDING 1 2 3  PRESET 1 2 3 4
[ACMP][SYNC START][SYNC STOP][HARMONY] [▶■ START/STOP]                   PAD 1 2 3 4 [■]
REG [◀] Friday gig [▶] [+] 1 2 3 4 5 6 7 8 [STORE][FREEZE]
SETLIST Friday [◀] 2 · Key of C [▶] [Setlists…]
┌ RIGHT 1          ┐┌ RIGHT 2      [ON]┐┌ LEFT         [ON]┐┌ STYLE PARTS [Reset] Rh1 … Ph2 │ VOLUME [Reset] KBD STYLE MAIN ┐
│ ▣ Grand Piano  ┃ ││ ▣ Strings      ┃ ││ ▣ Fingered Bass┃ ││  ┃   ┃   ┃    ┃   ┃   ┃   ┃   ┃  │  ┃    ┃    ┃  │
│ Piano · 1/8    ┃ ││ Strings · 3/12 ┃ ││ Bass · 2/6     ┃ ││  M S M S ...                    │ dB   dB   dB  │
│ [◀][▶][FX][ARP]┃ ││ [◀][▶][FX][ARP]┃ ││ [◀][▶][FX]     ┃ │└─────────────────────────────────┴───────────────┘
│ Oct [−] 0 [+]  ┃ ││ Oct [−] +1 [+] ┃ ││ Oct [−] −1 [+] ┃ │
└──────────────────┘└──────────────────┘└──────────────────┘
(pitch wheel) (on-screen keyboard)
[Computer keyboard][Live staff]  Voices · CPU · Latency · Xruns                                   [PANIC]
```

With a song in front, the section row is the song transport (as today)
and the read-out shows the song's bar, beat and tempo; the section field
shows the song's name.

### Keys (`widgets`)

- `button(…, look, …)` paints a **key with a light window**; the window
  follows `Look` (Plain: dark; Lit: green; Pending and Waiting: amber or
  accent blinking with the beat, as today; On: accent; Beat: the
  Start/Stop flash, accent on the first beat; plus two new looks,
  `Muted` (red) and `Solo` (blue)). A disabled key draws its text
  dimmed.
- `action(…)` paints a key with no window (steppers, arrows, Tap,
  Reset, Panic and the sound display's neighbours).
- Both keep the accessible name and role of today's buttons; hover and
  press darken or sink the cap by a point.

### Read-out (`readout`, new module, replaces `header`)

Fixed-width fields in a glass panel (dark fill, an inner shadow, a faint
diagonal reflection, a hair frame). Numbers are painted digit by digit
in cells as wide as the widest digit. The beat lights count the style's
beats per bar (its time signature's numerator, shown up to 12; a beat
past the count lights the last); the first beat's light is brighter.
The section cells list the style's sections in order (intros, mains,
fills and break left out, endings); the current one is green, the next
amber, a missing one is left out. The style's time signature comes to
the snapshot's `StyleInfo` (`time_signature`).

### Channel strips and sound stepping (`parts`)

- The strip's display shows the family icon (one Phosphor icon per
  General MIDI family and the drum kits, in a colour per family), the
  sound's name (or the plugin or organ name as today), and — when the
  part's sound is one of the sources' presets — its family and its
  position in it.
- ◀ ▶ step through **all** presets in the picker's order (families in
  order, then by bank, program and name), so passing the last trumpet
  goes on to the next family. With no preset chosen (the General MIDI
  default, a plugin, an organ), ▶ picks the first preset of the list
  and ◀ the last. Stepping sends the same commands as picking in the
  picker (it drops a plugin or an organ on the part).
- A pure function `step(groups, current, forward) -> Option<&Entry>` in
  `picker` does the stepping; its tests cover the ends, the family
  boundary and the missing current sound.

### Solo (model, engine, snapshot)

- `Transport` gets `solos: u8` and `Request::ToggleSolo(part)`; a new
  rule **R72**: a style part sounds when it is not muted and either no
  part is soloed or it is soloed. `Transport::silenced()` returns the
  parts that do not sound (mutes plus, while any solo is on, the parts
  not soloed); the render uses it wherever it used `mutes()`, so a
  solo change silences and restores parts exactly as a mute change does.
- `TransportView` carries `solos` (packed into the telemetry bits next
  to `mutes`).
- Setting the mutes (`Request::SetMutes`, what a registration recall
  sends) clears the solos: a registration does not store them, so a
  recalled panel always sounds as stored. Loading a style keeps them,
  as it keeps the mutes.

### Volumes in dB

The group and master volume faders show their gain in dB under the
fader (`−∞` at zero, one decimal otherwise), in fixed digit cells.

## Constraints

- The UI thread never blocks: everything drawn is in the snapshot or the
  telemetry; stepping a sound only sends commands.
- No hard-coded limits a user would change; layout sizes are drawing
  constants.
- Strings are Fluent messages in every locale (en-US and es-ES written,
  the others translated).
- The render stays allocation-free: `silenced()` is a pure bit
  operation.
- Existing accessible names stay, so the interface tests keep finding
  every control; new controls get names of their own.

## Left to the builder

- Exact sizes, colours and spacing within the mock-up's look; the
  family icon and colour table.
- How the read-out shrinks when the window is narrower than 1280 points
  (fields keep their widths; the section cells drop first).
