# Console panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redraw the main screen as a channel console: a fixed-field read-out strip, hardware keys with a light window, channel strips with sound stepping and faders, a style mixer with mute and solo, and a performance row.

**Architecture:** One new model rule (R72, style-part solo) flows through the transport, the render and the snapshot. Everything else is `fk-app` drawing: a key painter in `widgets`, a `readout` module replacing `header`, the channel strips and mixer in `parts`, the stepping function in `picker`, and the layout in `app`.

**Tech Stack:** Rust, egui 0.38 painter, egui-phosphor 0.15 (regular + fill), egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-17-console-panel-design.md`

## Global Constraints

- English everywhere in code and docs; UI strings in every locale file (en-US and es-ES written, others translated).
- No brand or product names anywhere.
- The render never allocates, locks, logs or panics; `silenced()` is a pure bit operation.
- No `unwrap`/`expect`/`panic` outside tests; prefer `get` over indexing.
- Every control keeps its accessible name; new ones get names of their own.
- The panel fits 1280 × 800 at scale 1.

## Review Focus

- A style with a 3/4 or 6/8 meter: the beat lights count 3 or 6, a beat past the count lights the last light — test in Task 4.
- A style with no intro 3 or no ending 3: the section cells leave them out — test in Task 4.
- Stepping when the part's sound is not among the presets (General MIDI default, plugin, organ) and at the list's ends — tests in Task 5.
- Solo plus mute on the same part: the part stays silent; un-soloing the last soloed part brings every unmuted part back — tests in Task 1.
- A recalled registration with soloed parts on the panel: solos cleared — test in Task 1.

---

### Task 1: R72 — style-part solo in the transport

**Files:**
- Modify: `crates/fk-model/src/transport.rs` (field `solos: u8`, `Request::ToggleSolo(u8)`, `solos()`, `silenced()`, `SetMutes` clears solos)
- Test: `crates/fk-model/tests/it/transport.rs` (or the file holding the R26 mute tests)
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §3.4 (R72 line)

**Interfaces:**
- Produces: `Request::ToggleSolo(u8)`; `Transport::solos(&self) -> u8`; `Transport::silenced(&self) -> u8` = `mutes | if solos != 0 { !solos } else { 0 }`.

- [ ] Step 1: tests `r72_solo_silences_the_other_parts` (toggle solo on part 2 → `silenced() == !0b100`), `r72_muted_soloed_part_stays_silent` (mute 2 + solo 2 → bit 2 set), `r72_last_solo_off_restores` (solo then unsolo → `silenced() == mutes()`), `r72_set_mutes_clears_solos`, `r72_toggle_solo_out_of_range_ignored` (part 8).
- [ ] Step 2: run `cargo test -p fk-model --test it r72` — fails to compile.
- [ ] Step 3: implement.
- [ ] Step 4: tests pass.
- [ ] Step 5: commit `feat(model): solo for style parts (R72)`.

### Task 2: Solo and the meter through the engine

**Files:**
- Modify: `crates/fk-engine/src/render.rs` (the `Feel` and the release on a transport request use `silenced()`)
- Modify: `crates/fk-engine/src/snapshot.rs` (`TransportView.solos`, bits 24–31; `StyleInfo.time_signature: (u8, u8)`)
- Modify: `crates/fk-engine/src/conductor.rs`, `conductor/editing.rs` (fill `time_signature` from the style)
- Modify: tests and screenshot scene building `StyleInfo` literals.
- Test: `crates/fk-engine/tests/it/` transport/render file for solo; `TransportView` round trip.

**Interfaces:**
- Consumes: Task 1.
- Produces: `TransportView { solos: u8, .. }`, `StyleInfo { time_signature: (u8, u8), .. }`.

- [ ] Step 1: tests `transport_view_round_trips_solos` (bits/from_bits) and an offline-render test `solo_silences_other_style_parts` (a soloed part's notes still sound, the others' notes stop) mirroring the existing mute test.
- [ ] Step 2: run, see them fail.
- [ ] Step 3: implement; `rt-safety-reviewer` on the render diff.
- [ ] Step 4: `cargo test -p fk-engine` passes.
- [ ] Step 5: commit `feat(engine): style-part solo and the style's meter in the snapshot`.

### Task 3: Hardware keys

**Files:**
- Modify: `crates/fk-app/src/ui/widgets.rs` (`button` paints a key with a light window; `action` paints a key without; `Look::Muted`, `Look::Solo`; `lamp_color(ui, look) -> Option<Color32>`)
- Modify: `crates/fk-app/src/ui/fonts.rs` (register the fill variant as family `phosphor-fill`; `fonts::icon_fill(size) -> FontId`)
- Modify: `crates/fk-app/src/ui/theme.rs` (key colours: cap top/bottom, lamp off, `SOLO` blue, `MUTED` red)
- Test: `crates/fk-app/tests/it/ui_main.rs` (existing tests find every button by name)

**Interfaces:**
- Produces: `widgets::button(ui, text, name, enabled, look, min) -> Response` (unchanged signature), `widgets::action(ui, text, name, enabled, min) -> Response`, `widgets::icon_key(ui, icons: &[&str], text, name, enabled, look, min)` for keys mixing filled icons and text.

- [ ] Step 1: test `lamp_follows_look` (pure: `lamp_color` for Plain is `None`, Lit is `theme::LIT`, Muted is `theme::MUTED`, Solo is `theme::SOLO`).
- [ ] Step 2–4: implement the painter: drop shadow, cap gradient (two rects or a mesh), top highlight line, bottom dark line, window slot inset 8 points from the sides and 5 from the top, 3 points tall, lit with the colour and a soft glow; hover lightens the cap, press shifts it 1 point down; disabled dims the text.
- [ ] Step 5: commit `feat(app): panel buttons drawn as keys with a light window`.

### Task 4: The read-out

**Files:**
- Create: `crates/fk-app/src/ui/readout.rs` (replaces `header.rs`; `header.rs` removed and its helpers moved)
- Modify: `crates/fk-app/src/ui/format.rs` (`db(gain: f32) -> String`), `crates/fk-app/src/ui.rs` (module list)
- Test: `crates/fk-app/tests/it/ui_main.rs`, unit tests in `readout.rs`

**Interfaces:**
- Produces: `readout::show(ui, f) -> Option<FileKind>` (same contract as `header::show`); pure helpers `readout::beat_lights(beats: u8, beat: u32) -> (usize, Option<usize>)` (light count, lit index), `readout::section_cells(sections: &[Section]) -> Vec<Section>` (intros, mains, endings in order).
- Digits: `paint_digits(painter, pos, text, font, color) -> f32` lays each ASCII digit in a cell as wide as the font's widest digit.

- [ ] Step 1: tests `beat_lights_count_the_meter` (3/4 → 3 lights; beat 4 in 3 → last lit; 0 → none lit; numerator 0 or > 12 clamps to 1..=12), `section_cells_leave_out_missing_and_fills`, `db_shows_minus_infinity_at_zero` (`db(0.0) == "−∞"`, `db(1.0) == "0.0"`, `db(0.5) == "−6.0"`), and the kittest `readout_shows_chord_bar_tempo` (the chord, the bar and the tempo labels are found by their accessible names).
- [ ] Step 2: run, fail.
- [ ] Step 3: implement: glass panel, fields of fixed width (chord 200, bar 120, tempo 128, section rest, transpose 96 points), steppers inside the fields, style and song keys at the left, REC, MIC, edit, settings, about and the MIDI/Audio dots at the right; with a song in front the bar, beat and tempo come from the song telemetry and the section field shows the song's name.
- [ ] Step 4: `cargo test -p fk-app --test it ui_main` passes.
- [ ] Step 5: commit `feat(app): the read-out strip`.

### Task 5: Channel strips and sound stepping

**Files:**
- Modify: `crates/fk-app/src/ui/picker.rs` (`step`, `family_icon(Family) -> (&'static str, Color32)`, `position(groups, current) -> Option<(Family, usize, usize)>`, `Picker::choose` logic shared as `choose_for_part(f, part, entry)`)
- Modify: `crates/fk-app/src/ui/parts.rs` (strips)
- Test: `crates/fk-app/tests/it/ui_main.rs` or a new `ui_strips.rs`; unit tests for `step`

**Interfaces:**
- Produces: `picker::step<'a>(groups: &[(Family, Vec<&'a Entry>)], current: Option<&SoundChoice>, forward: bool) -> Option<&'a Entry>`.

- [ ] Step 1: tests `step_goes_to_the_next_preset`, `step_crosses_the_family_boundary`, `step_stops_at_the_ends` (no wrap: last + forward → `None`), `step_from_unknown_takes_first_or_last`, and kittest `strip_arrow_sends_the_next_sound` (click "Next sound for Right 1" → `SetKeyboardSound` with the next preset).
- [ ] Step 2: run, fail.
- [ ] Step 3: implement the strip (header with name and ON, display, ◀ ▶ FX/plugin ARP, octave −/+ via `Command::SetOctave`, vertical fader 120 points).
- [ ] Step 4: pass.
- [ ] Step 5: commit `feat(app): keyboard parts as channel strips that step through sounds`.

### Task 6: Mixer with mute, solo and dB

**Files:**
- Modify: `crates/fk-app/src/ui/parts.rs` (style mixer: name, fader 120, M and S keys; group faders vertical with `format::db`)
- Test: `crates/fk-app/tests/it/ui_mixer.rs`

- [ ] Step 1: tests `solo_key_sends_toggle_solo` (click "Solo Bass" → `Command::Transport(Request::ToggleSolo(2))`), `mute_key_keeps_its_name` (the existing mute test finds "Bass" / "Bass, muted"), `soloed_part_is_named_soloed`.
- [ ] Step 2–4: implement and pass.
- [ ] Step 5: commit `feat(app): the style mixer with mute and solo keys`.

### Task 7: Layout, performance row and status bar

**Files:**
- Modify: `crates/fk-app/src/ui/app.rs` (order: read-out, sections/transport, strips + mixer, performance row, keyboard; top bar only outside the main view; computer keyboard and live staff switches into the bottom panel)
- Modify: `crates/fk-app/src/ui/sections.rs` (pads move out to the performance row; Start/Stop uses `icon_key` with filled play and stop)
- Modify: `crates/fk-app/src/ui/registrations.rs`, `setlists.rs` (one row)
- Modify: `crates/fk-app/src/ui/song.rs` (filled stop)
- Test: whole `fk-app` suite; screenshot scene compiles.

- [ ] Step 1: run the whole suite after the move; fix names that moved.
- [ ] Step 2: take a local screenshot set (`scripts/site/screenshots.sh --out /tmp/shots`) and check the 1280 × 800 fit.
- [ ] Step 3: commit `feat(app): the console layout`.

### Task 8: Strings and documentation

**Files:**
- Modify: `crates/fk-app/locales/*/main.ftl` (new keys: solo names, next/previous sound, octave, family position, section field)
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §6.1–6.2, `docs/user/getting-started.md` (main screen), `docs/user/sounds.md` (stepping), `README.md` if it describes the screen.
- [ ] Step 1: `cargo test -p fk-app --test it i18n` (keys match across locales).
- [ ] Step 2: commit `docs: the console panel`.

### Task 9: Verification, review, pull request

- [ ] fmt, clippy, whole suite; `rt-safety-reviewer`, `docs-sync-checker`; a fresh code review; PR; CI; merge.
