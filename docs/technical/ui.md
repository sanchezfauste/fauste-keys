# The application and its interface

`fk-app` builds the `fauste-keys` binary. `main` parses the command
line, resolves the data folder (`FAUSTE_KEYS_HOME` or the platform's),
loads the configuration (its log limits come first), starts the rotating
log (`limits.log_file_mb`, `limits.log_files`) and the panic hook (a
crash report per panic in `logs/`, at most `limits.max_crash_reports` a
run), then calls `start_app`, which logs the configuration's warnings
and starts the session with the real devices: `CpalDevice`,
`MidirSystem`, `RfdDialogs` and `CpalAudioList`. Closing the window calls
`Session::shutdown`.

**The session** (`Session::start_loaded`) builds the render, puts it on
the audio device through `AudioOut` (the virtual clock keeps time while
there is no device), spawns the loader and the conductor, wires the
`InputHub` to the render's input queue and the conductor's control
channel, and starts the **services thread**. That thread does what may
block, so neither the interface nor the conductor waits: every round it
rescans the MIDI ports (`Ports`), applies changed switch settings and
input-port choices, and saves the configuration when the snapshot's
`config_revision` moved; between rounds it runs the file dialogs
(`ServiceRequest::{OpenStyle, AddSources, AddLibraryFolder}`, on a
dialog thread of its own) and sends their answers to the conductor,
sends the library a `Rescan` when `library.folders` differs from
the folders it last sent (so the first round scans at start), toggles a
favourite (`ServiceRequest::ToggleFavourite`: published in the session's
`favourites` and saved to `favourites.json`), lists the audio hosts and
devices (`ServiceRequest::ListAudioDevices` → `Command::SetAudioDevices`,
through the `AudioList` the session was given), saves `soundmap.json`
when the snapshot's `sound_map_revision` moved, and saves to
`registrations/` each bank, and to `setlists/` each setlist, whose
`revision` moved (each failure logged once per revision, the others
still saved), and saves `mixes.json` when `mixes_revision` moved (the
faders rested, or the app is quitting with one still moving) and
`panel.json` when `panel_revision` did (R74). A failing save is
retried each round and logged once per revision. `Session::shutdown` sends `Command::Shutdown` (the
conductor ends after the round that publishes everything sent before
it), then the services thread saves once more and ends, then the
`fk-library` thread is told to stop (a scan ends at its next step) and
joined. The session starts the library thread on `library.sqlite`
(`library`, a `LibraryHandle`), loads the favourites, and sends the
banks from `registrations/` (`load_banks`) as `SetBanks`, the part
mixes from `mixes.json` (`load_mixes`) as `SetMixes`, the panel from
`panel.json` (`load_panel`) as `RestorePanel`, and the
setlists from `setlists/` (`load_setlists`) as `SetSetlists`. The loader's
threads are not waited for: a library still loading cannot hold up
quitting.

**The interface** talks to a `Controller` (`SessionController` in the
app, a recording fake in tests): the snapshot, the telemetry, `send`
for conductor commands, `request` for the services thread, and the
library (`library_view`, `library` for its requests, `favourites`). It never
blocks. `Shell` draws each frame of `AppUi` inside `catch_unwind`; a
panic shows a recovery banner and leaves the audio alone. Each frame
reads the snapshot once (`Frame`) and draws the **cockpit**
(`AppUi::cockpit`, the cockpit panel design): the top block takes the
height the others leave; under it the transport block and the fader
bank, the staves when shown, and the 88-key
on-screen keyboard at the bottom (`keyboard::view_height`). The top
block is three columns; the wings (`wings::wing_width`), the transport
block, the bank's columns, the display's read-out (`read_out_scale`) and
its tiles grow with their room.

`app::zoom_for` fits the interface to the window: `apply_interface` sets
egui's zoom each frame from the window's size at zoom 1, `ui.scale` and
what is shown (`Shown`), in steps of 0.05. A window larger than 1360 × 850
draws everything larger, the stage view from 1120 × 700; with the staves
shown a window under 800 points high draws everything smaller, down to
three quarters. `ui.scale` multiplies it, but the two never leave less than
`MIN_WINDOW` points. eframe saves the window's size in zoomed points and
opens the next window before the zoom is set, so `Shell::save` writes the
size at zoom 1 over it (`with_window_size`).

**The staves** (`ui/score.rs`) are never cut. A view says the height it can
use (`Want`: one line at the usual staff space at least; two lines at the
largest at most) from the reach of its notes over and under the staff
(`Reach`). The cockpit gives them what is to spare, and to reach the least
takes from the faders, then the top block, then the keyboard. The view then
picks the staff space that shows whole lines (`fit_lines`, 4 to 11 points).
The song's score and the live staff together sit side by side. A bar's
symbols are spaced by time but never closer than each needs
(`Columns::spaced`).

The **style wing** (`ui/wings.rs`,
`style_wing`): the style and song keys that open the library, then the
section keys (`ui/sections.rs::grid`: INTRO and ENDING 1–3, MAIN A–D
with `Look::Selected` on the variation chosen while stopped, FILL A–D
sending `Request::FillTo`, BREAK, AUTO FILL sending
`ControlAction::AutoFill`, PRESET 1–4), or, with a song in front, the
song's keys (`song::wing`). The **display** (`ui/display.rs::show`): a
bezel and glass; a top line with the style and its meter, the
registration last recalled (`snap.recalled`) and the MIDI and audio
dots; on the left the chord from telemetry (`chord_size` fits it), the
chord loop's line (`format::loop_line`; beside the caption on a short
display), bar
and beat with `beat_lights` for the style's `time_signature` (beside
it, or under it on a narrow display, `light_row`), tempo,
transpose, and the section now and next with `section_cells` (or the
song's lyrics); on the right a tile per keyboard part (its family icon,
sound and place in the family from `picker::position`, ◀ ▶ through
`picker::step`, OCT −/+, FX or the plugin's View, ARP; a click opens the
picker or the organ); a bottom line with the setlist entry and the bank.
Digits sit in fixed cells, so no field moves. The **performance wing**
(`performance_wing`): REC, MIC with its level, the editor, settings and
About (it returns an `Ask` the app acts on); the registrations
(`ui/registrations.rs::wing`: the bank name, a two-line key per slot
with the recalled one lit, bank arrows, `+` for `AddBank`, STORE lit in
store mode, a FREEZE switch whose menu edits `registration.freeze`; in
store mode a slot opens a name window, prefilled with the style's name,
with a tick for the chord loop, whose Store sends `StoreRegistration` and whose Cancel leaves store
mode); the pads; the setlist keys (`ui/setlists.rs::wing`: ◀ ▶ and
**Setlists…**, a window to choose or add a setlist, rename it, edit
entry notes, move or remove entries and add the registration last
recalled; each change sends one edit naming the setlist's file; a text
field is sent when it loses focus, when the window closes, or before a
button pressed in the same frame). The stage view closes the windows it
does not draw when it opens, sending what was typed. The **transport
block** (`transport_block`): ACMP, SYNC START (blinking while it
waits), SYNC STOP, HARMONY, START/STOP, TEMPO −/TAP/+, TRANSPOSE −/+ and
the chord loop's keys (`sections::loop_keys`: REC CHORDS, CHORD LOOP,
SECTION; the first two greyed out with a song in front, in a preview and in
the style editor) on a fixed grid. The **fader bank** (`ui/parts.rs::fader_bank`): columns
of one width (`COLUMN_W`, 34 for song channels past eight, the middle
group's columns narrowing to share its room down to a fader's 28; song
channels that still do not fit are paged with ◀ ▶ in their header,
`PartsState::song_first`), each with a
strip display of its name and value under the fader: Right 1, Right 2
and Left (ON/OFF under the last two), the eight style parts with M and
S (`ToggleMute`, `ToggleSolo`) or the song's channels, and the
keyboard, style and master volumes with `format::db`. The panels the
parts open (FX, organ, arpeggiator) are drawn by `parts::panels`. Every
value set by sliding, in the panels, the settings, the song position and
the style editor, uses the same fader (`fader::Ranged`: any range and step,
with its number to type); clippy refuses egui's own `Slider`. Panel
keys (`ui/key.rs`) light only where they show a state
(`widgets::button`; a key that only acts is `widgets::action` or
`icon_action`); a key given a width shrinks its text to fit. The
keyboard: held keys from
`Telemetry::keys`, the chord zone tinted (not while the chord loop plays), a held or tinted black key
coloured whole, the split point dragged with one `SetZones` on release;
and the status bar
(the Computer keyboard and Live staff switches, voices, load, latency,
xruns, substitutions, notices, Panic). The sound
picker groups every source's presets by General MIDI family, drum kits
(`sound.drum_bank_msbs`) apart. Computer-keyboard shortcuts come from
`controls.shortcuts` and are ignored while a text field has the
keyboard, the library browser, the registration name window or the
setlist window is open. While `ui.stage_mode` is on, the main view is
the **stage screen** (`ui/stage.rs`) instead: the window goes full screen
(`ViewportCommand::Fullscreen`, sent when the setting changes), the
current song large (the entry's note, else its registration's name), the
next usable entry, Start/Stop, Main A–D, Fill and Break at 96 × 72 px,
chord, tempo and bar, the chord loop's line (not with a song in front),
the setlist with the current entry marked, and
Leave stage mode; the cockpit and the status bar are hidden.
Shortcuts keep working (F11 leaves, Escape stays Panic). The **library browser**
(`ui/library.rs`, a modal window) opens from the style button or when
the snapshot's `open_library` grows. It sends a `Search` with a new
`seq` whenever the text, the folder, the favourites filter or the
library's count or scanning state changes, and shows `view.results` only
once `results_seq` answers the last `seq` (the rows before stay until
then). It takes its keys before the search field: ↑/↓ select and leave
the field, Enter loads (`OpenStyleAt` with a matched song's tempo, else
`OpenStyle`), Space previews outside the field (`Preview`), Ctrl+D
toggles a favourite (`ServiceRequest::ToggleFavourite`), Escape closes
and stops a preview. Buttons carry accessible names with their state ("Main B,
next"), which the tests query.

**The style editor** (`ui/editor.rs`) has the header and the sections on
top and, from 1000 points of width, two sides that scroll on their own:
the recording options, the parts, the style to copy from and the chosen part's sound on the left;
its note grid (`ui/grid.rs`) and transposition rules (`ui/rules.rs`) on the
right. The grid shows as many keys as the height left by the rest of its
side, measured in the last frame, and never fewer than 25; at zoom 1 the
section fills its width, with at least 24 points a quarter note. A narrower
window stacks the two sides with a 25-key grid. While a part is recorded
the grid and the rules are drawn disabled.

**The settings** (`ui/settings/`, spec §6.3) replace the main screen's
central area when the gear button is pressed: one module per tab (Audio,
MIDI, Controls, Arranger, Sound, Library, Interface), each a function of the frame and a
`SettingsState`. A tab is made of titled cards (`ui/cards.rs`): `cards::show`
lays them out in up to three columns of at least 420 points, dealing them
in turn so that a card never changes column when another grows; `settings::row`
puts a caption and its control in a card, both wrapping. The bindings of
Controls run down columns of at least 500 points. A change is a `SetConfig` built by `edit_config` from the
snapshot's copy (faders and drag values send once per gesture), or the
tab's own command: `RestartAudio` after a host or device change (the
`AudioOut` drops its stream, hands the choice to `Device::configure`,
forgets a refused rate and reopens), the **Controls** tab's
`SetBindings`, `SetShortcuts`, `Learn` and `ConfirmLearn` (one row per
bindable action with its control and key, each learned, removed or reset
to its default; a key is learned in the UI from the next key press
without Ctrl, Alt or Command, Escape cancelling; a learned or reset
control or key that another action has opens a Move / Keep window, as
does the conductor's `learn_offer` (Move works the lists out again from the snapshot of that frame; keys are compared and saved as egui spells them, so `ArrowUp` and `Up` are one key); a learning still waiting is
cancelled when the tab or the settings close; while a control or key is
being learned or a Move / Keep window is open, Escape cancels or answers
Keep instead of leaving the settings),
`SetZones`, `AddSource`/`RemoveSource`, the library folders
(`RemoveLibraryFolder`, `ServiceRequest::AddLibraryFolder`, and a
`LibraryRequest::Rescan` sent straight to the library), and `SetMapEntry`, which the
sound picker sends for a substituted style sound (the entry with that
MSB, LSB and program is replaced, keeping the adjustments of the most
specific rule that matched it, `SoundMap::closest`, even a broader one, and every part
is resolved again). The language and scale apply at once: `AppUi`
rebuilds its strings and sets the zoom when the configuration changes.

Every string is a Fluent message (`locales/<tag>/main.ftl`, en-US the
source and the fallback); load failures arrive typed (`LoadError`) and
are worded by `notice_text` in the interface language.
