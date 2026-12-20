# Cockpit panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redraw the main screen as a cockpit: a central display gathering the state, a style wing and a performance wing beside it, a transport block and an even fader bank under them; FILL A–D (R73) and an AUTO FILL switch off by default; lamps only on keys with a state; the selected main lit while stopped; black keys coloured whole.

**Architecture:** One model rule (R73, `Request::FillTo`) and two control actions (`FillTo`, `AutoFill`) in `fk-model`, executed by the conductor. Everything else is `fk-app` drawing: a `display` module replacing `readout` (taking the part tiles from `parts`), a `wings` module for the two button wings and the transport block, the fader bank in `parts`, and the layout in `app`.

**Tech Stack:** Rust, egui 0.38 painter, egui-phosphor 0.15, egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-20-cockpit-panel-design.md`

## Global Constraints

- English in code and docs; UI strings in every locale file (en-US and es-ES written, the others translated).
- No brand or product names anywhere.
- `Transport::request` stays allocation-free; no `unwrap`/`expect`/`panic` outside tests; prefer `get` over indexing.
- Every control keeps its accessible name; new keys get names of their own.
- The panel fits 1280 × 800 at scale 1 with no empty band under the keyboard.
- Layout sizes are drawing constants.

## Review Focus

- FILL X pressed while a fill already plays: it retargets, no second fill — test in Task 1.
- FILL X on a style with no fills at all: it switches like a plain variation press — test in Task 1.
- FILL X while an ending is pending: the ending survives — test in Task 1.
- The window at 1280 × 800 with the live staff on: every key still on screen, nothing overlaps the keyboard — test in Task 5.
- A song in front: the display and the fader bank show the song (no style section keys), the STYLE key brings the style back — test in Task 6.

---

### Task 1: R73 — fill to a variation, AUTO FILL, default off

**Files:**
- Modify: `crates/fk-model/src/transport.rs` (`Request::FillTo(Variation)`; `change_variation` gains a `force_fill: bool`)
- Modify: `crates/fk-model/src/control.rs` (`ControlAction::FillTo(Variation)`, `ControlAction::AutoFill`; `request()` maps `FillTo(v)` → `Request::FillTo(v)`, `AutoFill` → `None`)
- Modify: `crates/fk-model/src/config.rs` (`fill_on_change` default `false`, doc comment "Default off")
- Modify: `crates/fk-engine/src/conductor.rs` (`ControlAction::AutoFill` toggles `config.arranger.fill_on_change` through `set_config`, as `Harmony` does)
- Modify: `crates/fk-app/src/ui/format.rs` (action names `action-fill-to` with `$v`, `action-auto-fill`; add both to the learnable list)
- Modify: every `crates/fk-app/locales/*/main.ftl`
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §3.4 (R16 default note, new R73 line)
- Test: `crates/fk-model/tests/it/transport.rs`, `crates/fk-model/tests/it/control.rs` (or the file holding `request` mapping tests), `crates/fk-engine/tests/it/` (the file with the `Harmony` toggle test)

**Interfaces:**
- Produces: `Request::FillTo(Variation)`; `ControlAction::FillTo(Variation)`; `ControlAction::AutoFill`; `ArrangerConfig::default().fill_on_change == false`.

- [ ] **Step 1: Write the failing tests** (in `transport.rs` tests, config `cfg()` has `fill_on_change: false`)
  - `r73_fill_to_plays_the_targets_fill_then_its_main`: running Main A, `FillTo(B)` at 0.0 → `Action::Start(Fill{B,B})` or the fill switch the R16 tests expect with fills on (mirror the existing R16 fill test's assertion form); at the next `bar_line(false)` → `BarLine::Switch(Main(B))`; `selected_variation() == B`.
  - `r73_fill_to_the_playing_variation_plays_its_fill`: running Main B, `FillTo(B)` → fill `Fill{B,B}`, then Main B.
  - `r73_fill_to_while_stopped_only_selects`: stopped, `FillTo(C)` → `Action::None`, `selected_variation() == C`, `current() == None`.
  - `r73_fill_to_retargets_a_playing_fill`: running A, `FillTo(B)` then `FillTo(C)` → no second fill action; at the bar line → `Switch(Main(C))`.
  - `r73_fill_to_without_fills_switches_at_the_bar`: style `only(&[Main(A), Main(B)])`, running A, `FillTo(B)` → `Action::None`, bar line → `Switch(Main(B))`.
  - `r73_fill_to_keeps_a_pending_ending`: running A, `Ending(A)`, `FillTo(B)` → bar line → `Switch(Ending(A))`.
  - `r16_variation_press_has_no_fill_by_default`: `ArrangerConfig::default()`, running A, `Variation(B)` → bar line → `Switch(Main(B))` with no fill.
  - In control tests: `ControlAction::FillTo(B).request(&s) == Some(Request::FillTo(B))`; `ControlAction::AutoFill.request(&s) == None`.
  - In engine tests: `act(rig, ControlAction::AutoFill)` flips `snapshot().config.arranger.fill_on_change` from false to true.
- [ ] **Step 2: Run** `cargo test -p fk-model --test it transport::r73` and the others — expected: compile errors / FAIL.
- [ ] **Step 3: Implement.** `change_variation(v, bar_fraction, cfg, force_fill)`; `Request::Variation` passes `false`, `FillTo` passes `true`; the fill branch condition becomes `(force_fill || cfg.fill_on_change)`. Conductor and format arms; ftl strings: en-US `action-fill-to = Fill { $v }`, `action-auto-fill = Auto fill`; es-ES `action-fill-to = Fill { $v }`, `action-auto-fill = Fill automático`.
- [ ] **Step 4: Run** `cargo test -p fk-model --test it` and `cargo test -p fk-engine --test it` — PASS (fix existing tests that relied on the old default by giving them `fill_on_change: true` explicitly).
- [ ] **Step 5: Commit** `feat(model): fill to a variation (R73) and auto fill off by default`.

### Task 2: Lamps only where there is a state; FILL A–D; selected main

**Files:**
- Modify: `crates/fk-app/src/ui/key.rs` (`Look::Selected` → `theme::LIT.gamma_multiply(0.4)`, steady)
- Modify: `crates/fk-app/src/ui/sections.rs` (FILL A–D keys sending `Request::FillTo(v)`; AUTO FILL switch sending `ControlAction::AutoFill`, `Look::On` when `config.arranger.fill_on_change`; MAIN X `Look::Selected` when stopped and `transport.variation == X.index()`; PRESET keys become `action`)
- Modify: `crates/fk-app/src/ui/registrations.rs` (slot lamp `Look::Lit` on `recalled` slot of the shown bank; arrows and + become `action`; FREEZE gets a lamp: `Look::On` when any group frozen)
- Modify: `crates/fk-app/src/ui/setlists.rs` (arrows become `action`)
- Modify: locales (`section-fill-to = Fill { $v }`, `section-selected = { $name }, selected` / es `{ $name }, seleccionada`, `section-group-fill = FILL`, `transport-auto-fill = Auto fill`)
- Test: `crates/fk-app/tests/it/ui_key.rs`, `crates/fk-app/tests/it/ui_main.rs`

**Interfaces:**
- Produces: `Look::Selected`; accessible names "Fill A"…"Fill D", "Main B, selected", "Auto fill".

- [ ] **Step 1: Failing tests**
  - `ui_key::selected_is_a_steady_dim_green`: `lamp_color(Look::Selected, any beat) == Some(theme::LIT.gamma_multiply(0.4))` for phases 0.0 and 0.6.
  - `ui_main::fill_keys_ask_for_a_fill_to_their_variation`: click "Fill B" → sent `Command::Transport(Request::FillTo(Variation::B))`.
  - `ui_main::a_main_chosen_while_stopped_is_shown`: fake snapshot stopped with `transport.variation = 1` → a node named "Main B, selected" exists.
  - `ui_main::auto_fill_toggles_the_setting`: click "Auto fill" → sent `Command::Control(ControlAction::AutoFill)`.
  - `ui_registrations::the_recalled_slot_is_lit`: `recalled = Some((bank name, 1))` → slot 2's name carries the playing state (`registration-slot-current`, "Registration { $n }: { $name }, current").
- [ ] **Step 2: Run** `cargo test -p fk-app --test it ui_` — FAIL.
- [ ] **Step 3: Implement** as listed; update the existing test that clicked "Fill" (`ui_main.rs:162-184`) to the new keys.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(app): fill keys per variation, auto fill and lamps only on stateful keys`.

### Task 3: Black keys coloured whole

**Files:**
- Modify: `crates/fk-app/src/ui/keyboard.rs`
- Test: `crates/fk-app/tests/it/ui_play.rs` (or the keyboard geometry test file)

**Interfaces:**
- Produces: `pub fn black_key_shades(body: Color32) -> BlackShades` with fields `top`, `sheen`, `slope` (slope = `body` darkened ~35 %, never `EBONY` unless `body` is `EBONY`).

- [ ] **Step 1: Failing test** `a_lit_black_key_has_no_black_front`: `black_key_shades(theme::ACCENT).slope` is neither `EBONY` nor `CASE` and its hue channel ratio follows ACCENT (`r > b`).
- [ ] **Step 2: Run** — FAIL (no function).
- [ ] **Step 3: Implement.** Paint the body with `slope`, the top face gradient from `top` to `sheen`, and the tilt's front gap with `slope` instead of `CASE`; the chord tint and held colour go through the same function.
- [ ] **Step 4: Run** — PASS; take `scripts/site/screenshots.sh --out /tmp/…` and look at a held black key.
- [ ] **Step 5: Commit** `fix(app): a held or tinted black key is coloured whole`.

### Task 4: The central display

**Files:**
- Create: `crates/fk-app/src/ui/display.rs` (moves the field painters from `readout.rs`: `digits`, `glass`, `beat_lights`, `section_cells`, `meter_beats`, `chord_size`, `elide`; adds the bezel, top bar, tiles, bottom bar)
- Delete: `crates/fk-app/src/ui/readout.rs` (its pure functions keep their tests, renamed to `display::…`)
- Modify: `crates/fk-app/src/ui/parts.rs` (the part display, `step_sound`, `effect_key`, `arp_key` become `pub(crate)` pieces the tile uses; the FX/ARP keys draw as chips inside the tile)
- Modify: `crates/fk-app/src/ui.rs` (module list), locales (`display-registration = Reg { $n } · { $name }`, `display-bank = Bank`, `display-setlist = Setlist`)
- Test: `crates/fk-app/tests/it/ui_readout.rs` → rename to `ui_display.rs` (update `main.rs`), `ui_strips.rs`

**Interfaces:**
- Consumes: `PartsState` (picker, fx, tone) from `parts`.
- Produces: `pub(crate) fn display::show(ui: &mut Ui, rect: Rect, f: &Frame<'_>, parts: &mut PartsState)`; `pub fn display::chord_size(wide: f32, room: f32, base: f32) -> f32` (base from the display's height: `(rect.height() * 0.26).clamp(54.0, 96.0)`).

- [ ] **Step 1: Failing tests** in `ui_display.rs`: every name `ui_readout.rs` checked still found; `the_tiles_name_their_sounds` ("Right 1: Grand Piano", "Previous sound for Right 1", "Next sound for Right 1", FX and ARP names as `ui_strips.rs` has them); `the_top_bar_names_the_recalled_registration` (`recalled = Some(("Friday gig", 1))` with slot 2 named "Ballad" → a label "Reg 2 · Ballad"); `chord_size_follows_the_display` (`chord_size(100.0, 200.0, 84.0) == 84.0`, `chord_size(400.0, 200.0, 84.0) == 42.0`, floor 20).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** the display per the spec's layout: top bar 28 pt, bottom bar 28 pt, left area (chord, bar·beat, tempo/transpose, section) and right area of three tiles 300 pt wide (`TILES_W`); a song in front shows song title, song bar/beat/tempo and the lyric lines (`lyrics::lines` made `pub(crate)`) in place of the section line.
- [ ] **Step 4: Run** `cargo test -p fk-app --test it` — PASS.
- [ ] **Step 5: Commit** `feat(app): the central display`.

### Task 5: Wings, transport block, fader bank and the cockpit layout

**Files:**
- Create: `crates/fk-app/src/ui/wings.rs` (`style_wing`, `performance_wing`, `transport_block`)
- Modify: `crates/fk-app/src/ui/sections.rs` (split into the wing's section grid: INTRO+ENDING row, MAIN row, FILL row, BREAK + AUTO FILL row, PRESET row; the switches and START/STOP move to `transport_block`; the pads to the performance wing)
- Modify: `crates/fk-app/src/ui/registrations.rs`, `setlists.rs` (draw into the performance wing: slots 4 × 2 with number over short name; setlist arrows and SETLISTS… in the wing; the entry text lives in the display's bottom bar)
- Modify: `crates/fk-app/src/ui/parts.rs` (`fader_bank(ui, f, state, rect)`: columns `COLUMN_W = 44.0`, gap 8, group gap 16 with a divider; strip display cell under each fader; ON for Right 2/Left, M and S 20 wide with 4 between; one fader length for all; the old strips and `mixer` removed)
- Modify: `crates/fk-app/src/ui/app.rs` (main body: top block = remaining height after control strip `CONTROL_H = 200.0`, keyboard and status; wings `WING_W = 292.0`; staffs between control strip and keyboard shorten the faders to a floor of 60 first)
- Modify: locales for any caption added (`wing-style`, none if the captions exist)
- Test: `crates/fk-app/tests/it/ui_main.rs`, `ui_mixer.rs`, `ui_registrations.rs`, `ui_setlists.rs`, `ui_shell.rs`

**Interfaces:**
- Consumes: `display::show` (Task 4), `Look::Selected` and the FILL keys (Task 2).
- Produces: `wings::style_wing(ui, f)`, `wings::performance_wing(ui, f, regs: &mut RegistrationBar, sets: &mut SetlistPanel) -> Option<display::Ask>` (the REC/MIC/edit/settings/about keys return `display::Ask`), `wings::transport_block(ui, f)`, `parts::fader_bank(ui, f, state, rect)`.

- [ ] **Step 1: Failing tests** in `ui_main.rs`: `the_cockpit_fits_1280_by_800` (harness at 1280 × 800: the rects of "Start/Stop", "Panic", "Fill D", "Registration 8…", "Volume of Main", the keyboard board are all inside the window, none intersects the board except the board itself); `the_panel_leaves_no_band_under_the_keyboard` (board bottom + handle within 50 pt of the status bar's top); `the_faders_are_even` (every node with role Slider named "Volume of …" in the bank has the same height and the horizontal gaps between neighbours in one group are equal within 1 pt); `the_live_staff_keeps_everything_on_screen` (same as the first with `score.show_live = true`).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** the layout and move the pieces; keep every accessible name.
- [ ] **Step 4: Run** `cargo test -p fk-app --test it` — PASS; screenshots to a scratch folder and compare with the mock-up.
- [ ] **Step 5: Commit** `feat(app): the cockpit layout`.

### Task 6: Song in front

**Files:**
- Modify: `crates/fk-app/src/ui/song.rs` (`song::wing(ui, f)` in the style wing's place: transport keys, position, seek, tempo ratio, score toggle, STYLE; `song::channels` drawn by the fader bank's middle group with `COLUMN_W` narrowing to 34 when more than eight channels have notes)
- Modify: `crates/fk-app/src/ui/app.rs`, `parts.rs`
- Test: `crates/fk-app/tests/it/ui_song.rs`, `ui_lyrics.rs`, `ui_score.rs`

- [ ] **Step 1: Failing tests**: `ui_song` existing names found in the cockpit; `a_song_in_front_shows_its_channels_in_the_bank` (16 channels with notes → 16 "Song channel n volume" sliders inside the window); `the_style_key_brings_the_style_back` (click "Style" → `Command::ShowStyle`); lyrics test: the current line's text is inside the display's rect.
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p fk-app --test it` — PASS.
- [ ] **Step 5: Commit** `feat(app): the song in the cockpit`.

### Task 7: Documentation and the screenshot scene

**Files:**
- Modify: `docs/user/getting-started.md` (the main screen description, FILL A–D, AUTO FILL), `docs/user/settings.md` (fill on change now off by default, also on the panel), `docs/user/songs.md`, `docs/user/registrations.md`, `docs/user/setlists.md` where they place things on the screen
- Modify: `docs/technical/architecture.md` (modules `display`, `wings`; `readout` gone)
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §6.2 (the main screen's layout now the cockpit, pointing to the design)
- Modify: `crates/fk-app/tests/it/screenshots.rs` (scene clicks by the new names)
- Modify: `README.md` if it describes the main screen
- Modify: the other locale files (translated strings for every new key)

- [ ] **Step 1:** `python3 scripts/site/guide.py changed`, update the English pages.
- [ ] **Step 2:** `scripts/site/screenshots.sh --out /tmp/claude-…/shots` — all scenes pass; look at main-screen.png.
- [ ] **Step 3:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` — green.
- [ ] **Step 4: Commit** `docs: the cockpit panel in the guide, the spec and the architecture`.
